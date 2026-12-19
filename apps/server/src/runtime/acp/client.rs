use anyhow::{Result, bail};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::protocol::{
    encode_notification, encode_request, initialize_params, parse_frame, session_new_params,
    session_prompt_params, text_from_update,
};

#[derive(Debug)]
pub struct AcpTurnResult {
    pub session_id: String,
    pub text: String,
    pub stop_reason: String,
}

pub async fn run_stdio_turn<W, R>(
    stdin: &mut W,
    stdout: R,
    cwd: &str,
    system_prompt: &str,
    user_text: &str,
    resume_session: Option<&str>,
) -> Result<AcpTurnResult>
where
    W: AsyncWriteExt + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    let mut reader = BufReader::new(stdout);
    write_frame(
        stdin,
        &encode_request(1, "initialize", initialize_params())?,
    )
    .await?;
    let init = read_response(&mut reader, 1).await?;
    let version = init
        .get("protocolVersion")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if version != 1 {
        bail!("ACP protocol version {version} is not supported");
    }

    let session_id = if let Some(existing) = resume_session.filter(|s| !s.is_empty()) {
        existing.to_string()
    } else {
        write_frame(
            stdin,
            &encode_request(2, "session/new", session_new_params(cwd, system_prompt))?,
        )
        .await?;
        let created = read_response(&mut reader, 2).await?;
        created
            .get("sessionId")
            .or_else(|| created.get("session_id"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("ACP session/new did not return a session id"))?
            .to_string()
    };

    write_frame(
        stdin,
        &encode_request(
            3,
            "session/prompt",
            session_prompt_params(&session_id, user_text),
        )?,
    )
    .await?;
    let (text, stop_reason) = read_prompt_result(&mut reader, 3).await?;
    Ok(AcpTurnResult {
        session_id,
        text,
        stop_reason,
    })
}

#[allow(dead_code)]
pub async fn cancel_session<W: AsyncWriteExt + Unpin>(
    stdin: &mut W,
    session_id: &str,
) -> Result<()> {
    write_frame(
        stdin,
        &encode_notification(
            "session/cancel",
            serde_json::json!({ "sessionId": session_id }),
        )?,
    )
    .await
}

async fn write_frame<W: AsyncWriteExt + Unpin>(stdin: &mut W, frame: &[u8]) -> Result<()> {
    stdin.write_all(frame).await?;
    stdin.flush().await?;
    Ok(())
}

async fn read_response<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    expect_id: u64,
) -> Result<Value> {
    loop {
        let Some(msg) = read_message(reader).await? else {
            bail!("ACP process closed before responding to request {expect_id}");
        };
        if msg.method.is_some() {
            continue;
        }
        if id_matches(&msg.id, expect_id) {
            if let Some(err) = msg.error {
                bail!("ACP request {expect_id} failed: {err}");
            }
            return Ok(msg.result.unwrap_or(Value::Null));
        }
    }
}

async fn read_prompt_result<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    expect_id: u64,
) -> Result<(String, String)> {
    let mut text = String::new();
    loop {
        let Some(msg) = read_message(reader).await? else {
            bail!("ACP process closed during session/prompt");
        };
        if msg.method.as_deref() == Some("session/update") {
            if let Some(delta) = text_from_update(&msg.params) {
                text.push_str(&delta);
            }
            continue;
        }
        if msg.method.is_some() {
            continue;
        }
        if id_matches(&msg.id, expect_id) {
            if let Some(err) = msg.error {
                bail!("ACP session/prompt failed: {err}");
            }
            let result = msg.result.unwrap_or(Value::Null);
            let stop = result
                .get("stopReason")
                .or_else(|| result.get("stop_reason"))
                .and_then(|v| v.as_str())
                .unwrap_or("end_turn")
                .to_string();
            return Ok((text, stop));
        }
    }
}

async fn read_message<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> Result<Option<super::protocol::RpcMessage>> {
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || serde_json::from_str::<Value>(trimmed).is_err() {
            continue;
        }
        return Ok(Some(parse_frame(trimmed)?));
    }
}

fn id_matches(id: &Option<Value>, expect: u64) -> bool {
    match id {
        Some(Value::Number(n)) => n.as_u64() == Some(expect),
        Some(Value::String(s)) => s == &expect.to_string(),
        _ => false,
    }
}
