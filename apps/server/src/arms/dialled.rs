use std::path::PathBuf;

use anyhow::{Context, Result};
use futures_util::SinkExt;
use tokio::net::UnixStream;
use tokio_tungstenite::tungstenite::Message;

use super::STREAM_HEADER;
use super::connect::{Dial, Ended};
use super::relay::{Local, MAX_CHUNK, relay};
use super::streams::StreamId;

/// The socket of this arm's Sandcrab, or the sentence that says why there is none.
pub(super) type SandcrabSocket = Result<PathBuf, String>;

/// Opens a stream that the hub asked for, at the hub that this arm joined, and joins it to this
/// arm's own Sandcrab. The hub chooses neither.
pub(super) async fn carry(
    dial: &Dial<'_>,
    stream: StreamId,
    sandcrab: &SandcrabSocket,
) -> Result<(), Ended> {
    let named = (STREAM_HEADER, stream.to_string());
    let mut web = dial.open("/api/v1/arms/stream", named, MAX_CHUNK).await?;
    let socket = match sandcrab {
        Ok(path) => UnixStream::connect(path)
            .await
            .context("Sandcrab has stopped. Start the arm again.")
            .map_err(|why| why.to_string()),
        Err(why) => Err(why.clone()),
    };
    match socket {
        Ok(socket) => {
            web.send(Message::binary(Vec::new())).await?;
            let data = |message| match message {
                Message::Binary(bytes) => Some(bytes),
                _ => None,
            };
            relay(web, socket, Local::Server, data).await;
        }
        Err(why) => {
            web.send(Message::text(why)).await?;
            web.close(None).await?;
        }
    }
    Ok(())
}
