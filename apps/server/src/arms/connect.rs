use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use reqwest::{StatusCode, header};
use tokio::time::{Instant, MissedTickBehavior, interval, timeout_at};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::join::{SavedHub, hub_client, refusal};
use super::{PING_EVERY, SILENCE};

/// Connects to the hub and stays connected. It returns only with the reason why that ended.
pub(super) async fn stay_connected(saved: &SavedHub) -> Result<()> {
    let hub = &saved.hub;
    let key = generate_key();
    let response = hub_client(hub)?
        .get(format!("{hub}/api/v1/arms/connect"))
        .bearer_auth(&saved.token)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, &key)
        .send()
        .await
        .with_context(|| format!("could not reach the hub at {hub}"))?;
    let accepted = response.headers().get(header::SEC_WEBSOCKET_ACCEPT);
    if response.status() != StatusCode::SWITCHING_PROTOCOLS
        || accepted.is_none_or(|accept| accept != derive_accept_key(key.as_bytes()).as_str())
    {
        return Err(refusal(hub, response).await);
    }
    let connection = response.upgrade().await?;
    let mut socket = WebSocketStream::from_raw_socket(connection, Role::Client, None).await;
    println!("Connected to the hub at {hub}");

    let mut pings = interval(PING_EVERY);
    pings.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            // A failed ping is no news: the read below ends too, and may still have the hub's reason.
            _ = pings.tick() => { let _ = socket.send(Message::Ping(Default::default())).await; }
            message = timeout_at(heard + SILENCE, socket.next()) => match message {
                Ok(Some(Ok(Message::Close(Some(frame))))) if !frame.reason.is_empty() => {
                    bail!("{}", frame.reason);
                }
                Ok(Some(Ok(_))) => heard = Instant::now(),
                Ok(_) => bail!("The connection to the hub at {hub} ended."),
                Err(_) => bail!(
                    "The hub at {hub} has not answered for {} seconds.",
                    SILENCE.as_secs()
                ),
            }
        }
    }
}
