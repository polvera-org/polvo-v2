use anyhow::{Result, bail};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::protocol::{
    encode_notification, encode_request, initialize_params, parse_frame, session_load_params,
    session_new_params, session_prompt_params, session_set_mode_params, session_set_model_params,
    text_from_update,
};

#[derive(Debug)]
pub struct AcpTurnResult {
    pub session_id: String,
    pub text: String,
    pub stop_reason: String,
}

#[allow(clippy::too_many_arguments)]
pub async fn run_stdio_turn<W, R>(
    stdin: &mut W,
    stdout: R,
    cwd: &str,
    system_prompt: &str,
    user_text: &str,
    resume_session: Option<&str>,
    model: Option<&str>,
    mcp_servers: &Value,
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

    let session_id = open_session(
        stdin,
        &mut reader,
        cwd,
        system_prompt,
        resume_session,
        mcp_servers,
    )
    .await?;
    let _ = harden_mode(stdin, &mut reader, &session_id).await;
    if let Some(model) = model.map(str::trim).filter(|value| !value.is_empty()) {
        let _ = apply_model(stdin, &mut reader, &session_id, model).await;
    }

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

async fn open_session<W, R>(
    stdin: &mut W,
    reader: &mut BufReader<R>,
    cwd: &str,
    system_prompt: &str,
    resume_session: Option<&str>,
    mcp_servers: &Value,
) -> Result<String>
where
    W: AsyncWriteExt + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    if let Some(existing) = resume_session.filter(|s| !s.is_empty()) {
        write_frame(
            stdin,
            &encode_request(
                2,
                "session/load",
                session_load_params(existing, cwd, system_prompt, mcp_servers),
            )?,
        )
        .await?;
        if read_response(reader, 2).await.is_ok() {
            return Ok(existing.to_string());
        }
        write_frame(
            stdin,
            &encode_request(
                5,
                "session/new",
                session_new_params(cwd, system_prompt, mcp_servers),
            )?,
        )
        .await?;
        let created = read_response(reader, 5).await?;
        return session_id_from(&created);
    }
    write_frame(
        stdin,
        &encode_request(
            2,
            "session/new",
            session_new_params(cwd, system_prompt, mcp_servers),
        )?,
    )
    .await?;
    let created = read_response(reader, 2).await?;
    session_id_from(&created)
}

fn session_id_from(created: &Value) -> Result<String> {
    created
        .get("sessionId")
        .or_else(|| created.get("session_id"))
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned)
        .ok_or_else(|| anyhow::anyhow!("ACP session open did not return a session id"))
}

async fn apply_model<W, R>(
    stdin: &mut W,
    reader: &mut BufReader<R>,
    session_id: &str,
    model: &str,
) -> Result<()>
where
    W: AsyncWriteExt + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    write_frame(
        stdin,
        &encode_request(
            6,
            "session/set_config_option",
            session_set_model_params(session_id, model),
        )?,
    )
    .await?;
    let _ = read_response(reader, 6).await;
    Ok(())
}

async fn harden_mode<W, R>(stdin: &mut W, reader: &mut BufReader<R>, session_id: &str) -> Result<()>
where
    W: AsyncWriteExt + Unpin,
    R: tokio::io::AsyncRead + Unpin,
{
    write_frame(
        stdin,
        &encode_request(
            4,
            "session/set_mode",
            session_set_mode_params(session_id, "default"),
        )?,
    )
    .await?;
    let _ = read_response(reader, 4).await;
    Ok(())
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
