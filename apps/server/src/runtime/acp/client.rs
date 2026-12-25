use std::future::Future;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use sandcrab_agent::engine::TurnOutcome;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, watch};
use tokio::time::{sleep, timeout};
use tracing::warn;

use super::protocol::{
    RpcMessage, answer, initialize_params, notification, request, session_cancel_params,
    session_params, session_prompt_params, session_set_mode_params, session_set_model_params,
    session_steering_params,
};
use super::updates::{Updates, report_usage};
use crate::runtime::crab::cancelled;
use crate::runtime::steers::{OpenSteers, Steers};
use crate::runtime::turn_output::TurnOutput;
use crate::runtime::{RuntimeEvent, Steered};
use crate::types::RunId;

/// A longer line is skipped.
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
/// How long the agent may take to stop by itself after a cancel.
const CANCEL_LIMIT: Duration = Duration::from_secs(5);
const MAX_STDERR_CHARS: usize = 1000;

pub struct AcpTurn<'a> {
    pub cwd: &'a str,
    pub system_prompt: &'a str,
    /// What the agent reads: in the session with this id, or in a new one, which does not remember
    /// the earlier messages.
    pub text: &'a (dyn Fn(Option<&str>) -> String + Sync),
    pub resume_session: Option<&'a str>,
    pub model: &'a str,
    pub mcp_servers: &'a Value,
    pub run_id: &'a RunId,
    /// Where a text for this turn arrives while the agent works.
    pub steers: &'a Steers,
}

/// Runs one turn and reports what the agent does while it works.
pub async fn run_stdio_turn(
    stdin: impl AsyncWrite + Unpin,
    stdout: impl AsyncRead + Unpin,
    turn: &AcpTurn<'_>,
    cancel: &mut watch::Receiver<bool>,
    output: &mut TurnOutput<'_>,
) -> Result<TurnOutcome> {
    let mut agent = Connection {
        stdin,
        stdout: BufReader::new(stdout),
        line: Vec::new(),
        skip_line: false,
        last_id: 0,
    };
    let (session_id, prompt_id) = tokio::select! {
        biased;
        () = cancelled(cancel) => return Ok(TurnOutcome::Interrupted),
        started = start_prompt(&mut agent, turn) => started?,
    };
    let mut updates = Updates::default();
    let mut steers = turn.steers.open(turn.run_id);
    let mut limit = cancel.clone();
    // This covers every step: an agent that stops reading also blocks our writes.
    let give_up = async {
        cancelled(&mut limit).await;
        sleep(CANCEL_LIMIT).await;
    };
    let result = tokio::select! {
        biased;
        () = give_up => Ok(None),
        result = follow_prompt(&mut agent, &session_id, prompt_id, cancel, &mut steers, &mut updates, output) => result.map(Some),
    };
    output.finish_message().await;
    if !matches!(result, Ok(Some(_))) {
        updates.report_replies(output).await;
    }
    let result = result?;
    output
        .send(RuntimeEvent::NativeSessionUpdated {
            native_session_id: session_id,
        })
        .await;
    let Some(result) = result else {
        return Ok(TurnOutcome::Interrupted);
    };
    report_usage(&result, turn.model, output).await;
    Ok(match result["stopReason"].as_str() {
        Some("cancelled") => TurnOutcome::Interrupted,
        Some("refusal") => TurnOutcome::Refused,
        Some("max_turn_requests") => TurnOutcome::MaxTurns,
        _ => TurnOutcome::Done,
    })
}

/// Opens the session and sends the text. Returns the ids of the session and of the request.
async fn start_prompt<W: AsyncWrite + Unpin, R: AsyncRead + Unpin>(
    agent: &mut Connection<W, R>,
    turn: &AcpTurn<'_>,
) -> Result<(String, u64)> {
    let init = agent.call("initialize", initialize_params()).await?;
    if init["protocolVersion"] != 1 {
        bail!(
            "ACP protocol version {} is not supported",
            init["protocolVersion"]
        );
    }
    let (session_id, text) = open_session(agent, turn).await?;
    // Only Claude Code has this mode. Requests for permission are allowed in every mode.
    let mode = session_set_mode_params(&session_id, "bypassPermissions");
    if let Err(error) = agent.call("session/set_mode", mode).await {
        warn!(%error, "the agent stays in its default mode");
    }
    let model = session_set_model_params(&session_id, turn.model);
    if let Err(error) = agent.call("session/set_config_option", model).await {
        warn!(%error, model = turn.model, "the agent stays on its default model");
    }
    let prompt_id = agent
        .start_call("session/prompt", session_prompt_params(&session_id, &text))
        .await?;
    Ok((session_id, prompt_id))
}

async fn open_session<W: AsyncWrite + Unpin, R: AsyncRead + Unpin>(
    agent: &mut Connection<W, R>,
    turn: &AcpTurn<'_>,
) -> Result<(String, String)> {
    let params = session_params(turn.cwd, turn.system_prompt, turn.mcp_servers);
    if let Some(id) = turn.resume_session.filter(|id| !id.trim().is_empty()) {
        let mut load = params.clone();
        load["sessionId"] = json!(id);
        match agent.call("session/load", load).await {
            Ok(_) => return Ok((id.to_string(), (turn.text)(Some(id)))),
            Err(error) => warn!(%error, "the agent lost its session and gets the history instead"),
        }
    }
    let created = agent.call("session/new", params).await?;
    let id = created["sessionId"]
        .as_str()
        .context("ACP session/new did not return a session id")?;
    Ok((id.to_string(), (turn.text)(None)))
}

/// A text that the agent was asked to take into its turn.
struct Offered {
    request: u64,
    /// The id that Claude Code gave the text.
    command: Option<String>,
    reply: oneshot::Sender<Steered>,
}

impl Offered {
    /// What a message of the agent says about the text, once that is certain.
    fn outcome(&mut self, message: &RpcMessage) -> Option<Steered> {
        if message.method.is_none() && message.id == Some(json!(self.request)) {
            // `injected` only says that it waits in Claude Code. A stop can still drop it there.
            let waits = message.error.is_none() && message.result["outcome"] == "injected";
            return (!waits).then_some(Steered::NotTaken);
        }
        let event = &message.params["message"];
        if event["type"] != "command_lifecycle" {
            return None;
        }
        let command = event["command_uuid"].as_str()?;
        let state = event["state"].as_str()?;
        // The prompt was queued before the agent did anything, so the first one now is this text. That
        // is a guess: the adapter does not say which command it made of our text. If Claude Code
        // queued one of its own in the milliseconds between, a stop could lose this text.
        if state == "queued" && self.command.is_none() {
            self.command = Some(command.to_string());
        }
        if self.command.as_deref() != Some(command) {
            return None;
        }
        match state {
            // From here it is in the session, just before the request to the model that has it.
            "started" | "completed" => Some(Steered::Taken),
            "cancelled" | "discarded" | "refused" => Some(Steered::NotTaken),
            _ => None,
        }
    }
}

/// Reports updates until the agent answers the prompt. Passes a cancel on, and before one each text
/// for the turn: Claude Code would work on a text that comes after a cancel. The end of the turn
/// drops the reply of a text whose fate is not known.
async fn follow_prompt<W: AsyncWrite + Unpin, R: AsyncRead + Unpin>(
    agent: &mut Connection<W, R>,
    session_id: &str,
    prompt_id: u64,
    cancel: &mut watch::Receiver<bool>,
    steers: &mut OpenSteers,
    updates: &mut Updates,
    output: &mut TurnOutput<'_>,
) -> Result<Value> {
    let mut cancel_sent = false;
    let mut offered: Option<Offered> = None;
    loop {
        let message = tokio::select! {
            biased;
            () = cancelled(cancel), if !cancel_sent => {
                let params = session_cancel_params(session_id);
                agent.write(&notification("session/cancel", params)).await?;
                cancel_sent = true;
                continue;
            }
            Some(steer) = steers.next(), if !cancel_sent && offered.is_none() => {
                let params = session_steering_params(session_id, &steer.text);
                let request = agent.start_call("_session/steering", params).await?;
                offered = Some(Offered { request, command: None, reply: steer.reply });
                continue;
            }
            message = agent.read() => message?,
        };
        if let Some(outcome) = offered.as_mut().and_then(|text| text.outcome(&message))
            && let Some(text) = offered.take()
        {
            let _ = text.reply.send(outcome);
        }
        match message.method.as_deref() {
            Some("session/update") => updates.report(&message.params["update"], output).await,
            Some("_claude/sdkMessage") => updates.count_reply(&message.params["message"]["event"]),
            _ => {
                if let Some(result) = agent.settle(message, prompt_id).await? {
                    return Ok(result);
                }
            }
        }
    }
}

struct Connection<W, R> {
    stdin: W,
    stdout: BufReader<R>,
    /// The part of the current line that has arrived.
    line: Vec<u8>,
    /// The current line is too long.
    skip_line: bool,
    last_id: u64,
}

impl<W: AsyncWrite + Unpin, R: AsyncRead + Unpin> Connection<W, R> {
    /// Sends a request and waits for its result. Updates that arrive first are dropped:
    /// `session/load` repeats the old messages that way.
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.start_call(method, params).await?;
        loop {
            let message = self.read().await?;
            if let Some(result) = self.settle(message, id).await? {
                return Ok(result);
            }
        }
    }

    async fn start_call(&mut self, method: &str, params: Value) -> Result<u64> {
        self.last_id += 1;
        self.write(&request(self.last_id, method, params)).await?;
        Ok(self.last_id)
    }

    /// Answers a request of the agent, or returns the result of our request `id`.
    async fn settle(&mut self, message: RpcMessage, id: u64) -> Result<Option<Value>> {
        match (message.method, message.id) {
            (Some(method), Some(request_id)) => {
                let answer = answer(&request_id, &method, &message.params);
                self.write(&answer).await?;
                Ok(None)
            }
            (None, Some(answered)) if answered == id => match message.error {
                Some(error) => {
                    let text = error["message"].as_str().unwrap_or("The agent failed");
                    // Beside this word, Claude Code sends all its limits as data.
                    let data = error["data"].get("errorKind").unwrap_or(&error["data"]);
                    match data {
                        Value::Null => bail!("{text}"),
                        data => bail!("{text} {data}"),
                    }
                }
                None => Ok(Some(message.result)),
            },
            _ => Ok(None),
        }
    }

    async fn write(&mut self, message: &Value) -> Result<()> {
        let mut line = serde_json::to_vec(message)?;
        line.push(b'\n');
        let written = async {
            self.stdin.write_all(&line).await?;
            self.stdin.flush().await
        };
        written.await.context("the ACP process closed its input")
    }

    /// The next message. Lines that are not one are skipped. A dropped call loses nothing.
    async fn read(&mut self) -> Result<RpcMessage> {
        loop {
            let chunk = self.stdout.fill_buf().await?;
            if chunk.is_empty() {
                bail!("the ACP process closed before it answered");
            }
            let end = chunk.iter().position(|byte| *byte == b'\n');
            let used = end.map_or(chunk.len(), |end| end + 1);
            self.skip_line |= self.line.len() + used > MAX_LINE_BYTES;
            if !self.skip_line {
                self.line.extend_from_slice(&chunk[..used]);
            }
            self.stdout.consume(used);
            if end.is_none() {
                continue;
            }
            let line = std::mem::take(&mut self.line);
            if std::mem::take(&mut self.skip_line) {
                warn!("skipped a line of the agent that is too long");
                continue;
            }
            match serde_json::from_slice(&line) {
                Ok(message) => return Ok(message),
                Err(error) => warn!(%error, "skipped a line of the agent that is not a message"),
            }
        }
    }
}

/// Adds the end of `stderr` to an error. `stderr` resolves when the process has ended.
pub async fn explain_exit(
    result: Result<TurnOutcome>,
    stderr: impl Future<Output = String>,
) -> Result<TurnOutcome> {
    let Err(error) = result else { return result };
    let Ok(stderr) = timeout(Duration::from_secs(1), stderr).await else {
        return Err(error);
    };
    let stderr = stderr.trim();
    if stderr.is_empty() {
        return Err(error);
    }
    let skipped = stderr.chars().count().saturating_sub(MAX_STDERR_CHARS);
    let end: String = stderr.chars().skip(skipped).collect();
    Err(anyhow!("{error:#}. Its error output ends with: {end}"))
}
