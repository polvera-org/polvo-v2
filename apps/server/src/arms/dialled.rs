use std::path::PathBuf;

use anyhow::{Context, Result};
use futures_util::{SinkExt, StreamExt};
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;

use super::STREAM_HEADER;
use super::connect::{Dial, Ended};
use super::relay::{Local, MAX_CHUNK, relay};
use super::streams::{OPEN_WAIT, StreamId};

/// The socket of this arm's Sandcrab, or the sentence that says why there is none.
pub(super) type SandcrabSocket = Result<PathBuf, String>;

/// Opens a stream that the hub asked for, at the hub that this arm joined, and joins it to this
/// arm's own Sandcrab. The hub chooses neither.
pub(super) async fn carry(
    dial: &Dial<'_>,
    stream: StreamId,
    sandcrab: &SandcrabSocket,
) -> Result<(), Ended> {
    let id = stream.to_string();
    let named = [(STREAM_HEADER, id.as_str())];
    let mut web = dial.open("/api/v1/arms/stream", &named, MAX_CHUNK).await?;
    let answers = match sandcrab {
        Ok(path) => UnixStream::connect(path)
            .await
            .map(|_| path)
            .context("Sandcrab has stopped. Start the arm again.")
            .map_err(|why| why.to_string()),
        Err(why) => Err(why.clone()),
    };
    let path = match answers {
        Ok(path) => path,
        Err(why) => {
            web.send(Message::text(why)).await?;
            web.close(None).await?;
            return Ok(());
        }
    };
    web.send(Message::binary(Vec::new())).await?;
    let data = |message| match message {
        Message::Binary(bytes) => Some(bytes),
        _ => None,
    };
    // Sandcrab ends a connection that says nothing for 2 seconds, and the hub's first bytes take a
    // round trip. So it gets a connection only once they are here. The hub gives the arm as long to
    // open the stream, which takes more than one round trip: no link that manages that fails here.
    let first = timeout(OPEN_WAIT, async {
        while let Some(Ok(message)) = web.next().await {
            if let Some(bytes) = data(message).filter(|bytes| !bytes.is_empty()) {
                return Some(bytes);
            }
        }
        None
    });
    if let Ok(Some(first)) = first.await {
        let mut socket = UnixStream::connect(path)
            .await
            .context("Sandcrab stopped")?;
        socket.write_all(&first).await.context("Sandcrab stopped")?;
        relay(web, socket, Local::Server, data).await;
    }
    Ok(())
}
