use std::collections::HashMap;
use std::fmt;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use axum::extract::ws::{Message, WebSocket};
use sandcrab_sdk::protocol::api::ApiError;
use sandcrab_sdk::server_client::{ServerClient, ServerClientError};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch};
use tokio::time::timeout;
use uuid::Uuid;

use super::MAX_STREAMS;
use super::connected::ConnectedArms;
use super::join::printable;
use super::relay::{Local, relay};
use crate::types::{Arm, ArmId, ArmState};

/// How long an arm has to open a stream that the hub asked for.
pub(super) const OPEN_WAIT: Duration = Duration::from_secs(10);
/// How long a call to the Sandcrab of an arm may take. An agent's tool has 170 seconds.
pub(super) const CALL_WAIT: Duration = Duration::from_secs(150);

/// A stream that the hub asked an arm for. It works once, for that arm's token only.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct StreamId(Uuid);

impl fmt::Display for StreamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for StreamId {
    type Err = uuid::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse().map(Self)
    }
}

/// The streams of one connection of an arm. They end when this is dropped.
pub(super) struct Streams {
    asks: mpsc::Sender<StreamId>,
    /// Each until the arm opens it. Nobody waits any more for one whose sender is closed.
    waiting: HashMap<StreamId, oneshot::Sender<WebSocket>>,
    free: Arc<Semaphore>,
    connected: watch::Sender<()>,
}

impl Streams {
    pub fn new() -> (Self, mpsc::Receiver<StreamId>) {
        let (asks, asked) = mpsc::channel(MAX_STREAMS);
        let streams = Self {
            asks,
            waiting: HashMap::new(),
            free: Arc::new(Semaphore::new(MAX_STREAMS)),
            connected: watch::Sender::new(()),
        };
        (streams, asked)
    }

    /// Nothing when the arm has as many streams as it may have.
    fn ask(&mut self) -> Option<Asked> {
        let place = self.free.clone().try_acquire_owned().ok()?;
        let id = StreamId(Uuid::new_v4());
        self.asks.try_send(id).ok()?;
        let (sender, opened) = oneshot::channel();
        self.waiting.retain(|_, waiting| !waiting.is_closed());
        self.waiting.insert(id, sender);
        Some(Asked {
            opened,
            connected: self.connected.subscribe(),
            place,
        })
    }
}

struct Asked {
    opened: oneshot::Receiver<WebSocket>,
    connected: watch::Receiver<()>,
    place: OwnedSemaphorePermit,
}

/// Bytes to the Sandcrab of an arm and back. It ends with the connection of the arm.
pub struct ArmStream {
    web: WebSocket,
    connected: watch::Receiver<()>,
    _place: OwnedSemaphorePermit,
}

impl ArmStream {
    /// Joins the stream to a local socket until one of them ends.
    pub async fn join(mut self, socket: UnixStream) {
        let data = |message| match message {
            Message::Binary(bytes) => Some(bytes),
            _ => None,
        };
        tokio::select! {
            () = relay(self.web, socket, Local::Caller, data) => {}
            // Nothing is ever sent: this is the end of the arm's connection.
            _ = self.connected.changed() => {}
        }
    }
}

/// Nothing when the arm refused the call because it has as many of `what` as it can have.
pub(super) fn unless_full<T>(
    answer: Result<T, ServerClientError>,
    what: &str,
) -> Result<Option<T>, ServerClientError> {
    match answer {
        Err(ServerClientError::Refused(ApiError::LimitExceeded(full))) if full.what == what => {
            Ok(None)
        }
        answer => answer.map(Some),
    }
}

impl ConnectedArms {
    /// Makes one call to the Sandcrab of an arm. The client works for that call only: it opens a
    /// connection for each, and this is one stream. What the call returns, such as the output of a
    /// program, goes on until it is dropped or the arm's connection ends. An error of the call
    /// names the arm.
    pub async fn ask_sandcrab<T, F>(
        &self,
        arm: &ArmId,
        call: impl FnOnce(ServerClient) -> F,
    ) -> Result<T>
    where
        F: Future<Output = Result<T, ServerClientError>>,
    {
        self.ask_sandcrab_for(CALL_WAIT, arm, call).await
    }

    /// `ask_sandcrab` for a call that may take this long.
    pub(super) async fn ask_sandcrab_for<T, F>(
        &self,
        wait: Duration,
        arm: &ArmId,
        call: impl FnOnce(ServerClient) -> F,
    ) -> Result<T>
    where
        F: Future<Output = Result<T, ServerClientError>>,
    {
        let name = self.arm(arm)?.name;
        let failed =
            |why: ServerClientError| anyhow!("the arm `{name}`: {}", printable(&why.to_string()));
        // First, so that its error is not one of the client's about a socket.
        let stream = self.open_stream(arm).await?;
        let folder = tempfile::Builder::new()
            .permissions(Permissions::from_mode(0o700))
            .tempdir()?;
        let path = folder.path().join("arm.sock");
        let listener = UnixListener::bind(&path)?;
        let calling = async {
            let call = call(ServerClient::new(path));
            tokio::pin!(call);
            let (socket, _) = tokio::select! {
                answer = &mut call => return answer.map_err(failed),
                client = listener.accept() => client?,
            };
            drop(folder);
            tokio::spawn(stream.join(socket));
            call.await.map_err(failed)
        };
        match timeout(wait, calling).await {
            Ok(answer) => answer,
            Err(_) => bail!(
                "the arm `{name}` did not answer in {} seconds",
                wait.as_secs()
            ),
        }
    }

    /// Opens a stream of bytes to the Sandcrab of an arm. An arm that is not online is an error at
    /// once: nothing waits for it and nothing is tried again.
    pub async fn open_stream(&self, arm: &ArmId) -> Result<ArmStream> {
        let Arm { name, state, .. } = self.arm(arm)?;
        let offline = || match state {
            ArmState::NeedsUpdate => anyhow!(
                "the arm `{name}` needs an update: its version of Polvo is not the one of the hub"
            ),
            ArmState::Online | ArmState::Offline => anyhow!("the arm `{name}` is offline"),
        };
        let asked = {
            let mut open = self.open();
            let connection = open.get_mut(arm).ok_or_else(offline)?;
            connection.streams.ask()
        };
        let Asked {
            opened,
            connected,
            place,
        } = asked.with_context(|| {
            format!("the arm `{name}` has {MAX_STREAMS} open streams, as many as it may have")
        })?;
        let opening = async {
            // Also when the arm goes offline: what it was to open is dropped with its connection.
            let mut web = opened.await.map_err(|_| offline())?;
            // The arm says first how it went: nothing, or why there is no Sandcrab.
            match web.recv().await {
                Some(Ok(Message::Binary(nothing))) if nothing.is_empty() => Ok(web),
                Some(Ok(Message::Text(why))) => bail!("the arm `{name}` says: {}", printable(&why)),
                _ => bail!("the arm `{name}` ended the stream as it opened"),
            }
        };
        let web = timeout(OPEN_WAIT, opening).await.with_context(|| {
            let seconds = OPEN_WAIT.as_secs();
            format!("the arm `{name}` did not open a stream in {seconds} seconds")
        })??;
        Ok(ArmStream {
            web,
            connected,
            _place: place,
        })
    }

    /// Takes a stream that the hub waits for from this arm. Whoever gets it hands over the
    /// connection, and nobody can take the same one again.
    pub fn take_stream(&self, arm: &ArmId, id: StreamId) -> Option<oneshot::Sender<WebSocket>> {
        let waiting = self.open().get_mut(arm)?.streams.waiting.remove(&id)?;
        Some(waiting).filter(|waiting| !waiting.is_closed())
    }

    fn arm(&self, arm: &ArmId) -> Result<Arm> {
        let mut arms = self.list()?.into_iter();
        let known = arms.find(|known| known.id == *arm);
        known.context("the hub has no such arm")
    }
}
