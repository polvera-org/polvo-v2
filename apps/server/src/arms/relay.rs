use std::time::Duration;

use axum::body::Bytes;
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt, Interest};
use tokio::net::UnixStream;
use tokio::net::unix::ReadHalf;
use tokio::time::{sleep, timeout};

use super::{GOODBYE_WAIT, PING_EVERY};

/// The most bytes in one message, so that each side holds only so much of a stream.
pub(crate) const MAX_CHUNK: usize = 32 * 1024;
/// How often a write that waits looks whether its caller is still there.
const CALLER_CHECK: Duration = Duration::from_millis(100);

/// Whose the other end of the local socket is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Local {
    /// Who asked. Once they are gone, nobody waits for what is still on its way.
    Caller,
    /// Sandcrab's server. The last it wrote must still arrive.
    Server,
}

/// Joins a WebSocket and a local socket until one of them ends, and then ends both. The bytes pass
/// unread. Each side reads on only when it has written, so a slow reader makes the other end wait.
///
/// `data` gives the bytes of a message, and nothing for one that is not of the stream. An empty
/// message carries nothing: it keeps a proxy from ending a quiet stream, and shows a dead one.
pub(super) async fn relay<W, M, E>(
    web: W,
    mut socket: UnixStream,
    local: Local,
    data: impl Fn(M) -> Option<Bytes>,
) where
    W: Stream<Item = Result<M, E>> + Sink<M>,
    M: From<Vec<u8>>,
{
    let (mut to_web, mut from_web) = web.split();
    let (mut from_socket, mut to_socket) = socket.split();
    let outward = async {
        let mut chunk = vec![0; MAX_CHUNK];
        loop {
            let read = match timeout(PING_EVERY, from_socket.read(&mut chunk)).await {
                Ok(Ok(0) | Err(_)) => return,
                Ok(Ok(read)) => read,
                Err(_) => 0,
            };
            tokio::select! {
                sent = to_web.send(chunk[..read].to_vec().into()) => if sent.is_err() { return },
                () = caller_gone(&from_socket), if local == Local::Caller => return,
            }
        }
    };
    let inward = async {
        // A server that takes no more can still have something to say, so what comes for it is
        // read and dropped until it closes.
        let mut takes = true;
        while let Some(Ok(message)) = from_web.next().await {
            if takes && let Some(bytes) = data(message) {
                takes = to_socket.write_all(&bytes).await.is_ok();
            }
        }
    };
    tokio::select! {
        () = outward => {}
        () = inward => return,
    }
    let _ = timeout(GOODBYE_WAIT, async {
        if to_web.close().await.is_ok() {
            // Ended at once, the connection could be reset before the other side has read it all.
            while let Some(Ok(_)) = from_web.next().await {}
        }
    })
    .await;
}

async fn caller_gone(socket: &ReadHalf<'_>) {
    while let Ok(ready) = socket.ready(Interest::READABLE).await {
        if ready.is_read_closed() {
            return;
        }
        sleep(CALLER_CHECK).await;
    }
}
