use std::time::Duration;

use anyhow::{Context, Error, Result, anyhow};
use futures_util::stream::FuturesUnordered;
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode, Upgraded, header};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout_at};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

use super::dialled::{SandcrabSocket, carry};
use super::join::{ArmEnd, SavedHub, hub_client, printable, refusal};
use super::update::{NotInstalled, SelfUpdate, failed, step_as_said};
use super::{
    MAX_STREAMS, NEEDS_UPDATE, PING_EVERY, REMOVED, REPLACED, SILENCE, UPDATE_HEADER,
    VERSION_HEADER, WORKBENCHES_HEADER, WORKBENCHES_READY,
};
use crate::types::ArmUpdateState::{Installing, Ready, WaitingForPackage};

/// The longest wait between two tries.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// A connection that held this long was good: the next wait is a short one again.
const HELD: Duration = LONGEST_WAIT;
/// The hub sends only the names of streams.
const MAX_MESSAGE_BYTES: usize = 1024;

/// Why a connection, or a try to make one, ended.
pub(super) enum Ended {
    /// Another try cannot change it.
    ForGood(Error),
    ForNow(Error),
    /// The hub does not take this version, until one of the two is updated. It names its own when the
    /// owner wants the arm to update itself.
    Outdated(Error, Option<String>),
}

impl<E: Into<Error>> From<E> for Ended {
    fn from(why: E) -> Self {
        Self::ForNow(why.into())
    }
}

/// Stays connected to the hub, and connects again when the connection is gone. It returns only
/// with a reason that ends this for good, or when an update is in the place of this program.
pub(super) async fn stay_connected(
    saved: &SavedHub,
    version: &str,
    sandcrab: &SandcrabSocket,
    update: &SelfUpdate,
) -> Result<ArmEnd> {
    let hub = &saved.hub;
    let dial = Dial {
        // An address that cannot be used stays so.
        client: hub_client(hub)?,
        saved,
    };
    let mut failed_tries = 0;
    // Each change is said once. A refusal and an unreachable hub each end the other.
    let mut said_unreachable = false;
    let mut said_outdated = String::new();
    let workbenches = match sandcrab {
        Ok(_) => WORKBENCHES_READY,
        Err(why) => why,
    };
    // What the hub hears of an update. It changes only once the hub has heard it.
    let mut step = update.first_step();
    loop {
        let said = step_as_said(&step);
        let mut named = vec![(VERSION_HEADER, version), (WORKBENCHES_HEADER, workbenches)];
        if update.has_service {
            named.push((UPDATE_HEADER, &said));
        }
        let ended = match dial
            .open("/api/v1/arms/connect", &named, MAX_MESSAGE_BYTES)
            .await
        {
            Ok(socket) => {
                println!("Connected to the hub at {hub}");
                update.answered();
                step = Ready.into();
                said_unreachable = false;
                said_outdated.clear();
                let since = Instant::now();
                let ended = hold(socket, &dial, sandcrab).await;
                if since.elapsed() >= HELD {
                    failed_tries = 0;
                }
                ended
            }
            Err(ended) => ended,
        };
        let why = match ended {
            Ended::ForGood(why) => {
                update.answered();
                return Err(why);
            }
            Ended::ForNow(why) => why,
            Ended::Outdated(why, wanted) => {
                update.answered();
                let why = why.to_string();
                if why != said_outdated {
                    println!("{why}");
                    said_outdated = why;
                }
                said_unreachable = false;
                match (wanted.filter(|_| update.has_service), step.state) {
                    (Some(_), Ready) => {
                        println!("The owner asked on the hub for an update of this arm.");
                        step = Installing.into();
                        continue;
                    }
                    (Some(wanted), Installing | WaitingForPackage) => {
                        match update.install(&wanted).await {
                            Ok(()) => {
                                println!("The update is installed. The arm starts again.");
                                return Ok(ArmEnd::StartAgain);
                            }
                            Err(NotInstalled::NoPackageYet) if step.state == Installing => {
                                println!("The package of the update is not there yet.");
                                step = WaitingForPackage.into();
                                continue;
                            }
                            Err(NotInstalled::NoPackageYet) => {}
                            Err(NotInstalled::Failed(why)) => {
                                step = failed(format!("{why:#}"));
                                println!("The update failed: {why:#}");
                                continue;
                            }
                        }
                    }
                    // Never at once after a failure, whatever the hub says.
                    _ => step = Ready.into(),
                }
                // Only an update changes this, so there is no use in asking often.
                sleep(wait_before_next(u32::MAX, rand::random())).await;
                continue;
            }
        };
        if !said_unreachable {
            println!(
                "Cannot reach the hub at {hub}. The arm keeps trying. Cause: {}",
                printable(&why.root_cause().to_string())
            );
            said_unreachable = true;
            said_outdated.clear();
        }
        failed_tries += 1;
        sleep(wait_before_next(failed_tries, rand::random())).await;
    }
}

/// How long to wait after so many failed tries: twice as long after each one, from 2 seconds to
/// `LONGEST_WAIT`. `random` is from 0 to 1 and takes up to half away, so that the arms of a hub
/// that restarts do not all come back at once.
fn wait_before_next(failed_tries: u32, random: f64) -> Duration {
    let longest = Duration::from_secs(2u64.saturating_pow(failed_tries)).min(LONGEST_WAIT);
    longest.mul_f64(0.5 + random / 2.0)
}

/// How this arm reaches its hub, and no other address.
pub(super) struct Dial<'a> {
    client: Client,
    saved: &'a SavedHub,
}

impl Dial<'_> {
    /// Opens a WebSocket at a path of the hub, with these headers. It takes messages of up to
    /// `limit` bytes.
    pub async fn open(
        &self,
        path: &str,
        headers: &[(&str, &str)],
        limit: usize,
    ) -> Result<WebSocketStream<Upgraded>, Ended> {
        let hub = &self.saved.hub;
        let key = generate_key();
        let mut request = self
            .client
            .get(format!("{hub}{path}"))
            .bearer_auth(&self.saved.token);
        for (name, value) in headers {
            // As bytes: a `&str` must be ASCII, and a sentence can quote a path that is not.
            request = request.header(*name, value.as_bytes());
        }
        let response = request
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
            let status = response.status();
            let wanted = response.headers().get(UPDATE_HEADER);
            let wanted = wanted
                .and_then(|version| version.to_str().ok())
                .map(str::to_string);
            let (code, why) = refusal(hub, response).await;
            // A proxy in front of the hub answers 401 too, and may be put right again.
            let unknown =
                status == StatusCode::UNAUTHORIZED && code.as_deref() == Some("arm_unknown");
            return Err(if unknown {
                Ended::ForGood(why)
            } else if code.as_deref() == Some(NEEDS_UPDATE) {
                Ended::Outdated(why, wanted)
            } else {
                Ended::ForNow(why)
            });
        }
        let connection = response.upgrade().await?;
        let limits = WebSocketConfig::default()
            .max_message_size(Some(limit))
            .max_frame_size(Some(limit));
        Ok(WebSocketStream::from_raw_socket(connection, Role::Client, Some(limits)).await)
    }
}

/// Keeps the connection until it ends, and opens the streams that the hub asks for. They end with it.
async fn hold(
    mut socket: WebSocketStream<Upgraded>,
    dial: &Dial<'_>,
    sandcrab: &SandcrabSocket,
) -> Ended {
    let hub = &dial.saved.hub;
    let mut streams = FuturesUnordered::new();
    let mut pings = interval(PING_EVERY);
    pings.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            // A failed ping is no news: the read below ends too, and may still have the hub's reason.
            _ = pings.tick() => { let _ = socket.send(Message::Ping(Default::default())).await; }
            // How a stream ended is for the hub to say: there is who asked for it.
            Some(_) = streams.next() => {}
            message = timeout_at(heard + SILENCE, socket.next()) => match message {
                Ok(Some(Ok(Message::Close(Some(frame))))) if !frame.reason.is_empty() => {
                    let why = anyhow!(printable(&frame.reason));
                    return match u16::from(frame.code) {
                        REMOVED | REPLACED => Ended::ForGood(why),
                        _ => Ended::ForNow(why),
                    };
                }
                Ok(Some(Ok(message))) => {
                    heard = Instant::now();
                    // Twice what a hub asks for: a stream can end there a moment before it does here.
                    if let Message::Text(name) = message
                        && let Ok(stream) = name.parse()
                        && streams.len() < 2 * MAX_STREAMS
                    {
                        streams.push(carry(dial, stream, sandcrab));
                    }
                }
                Ok(_) => return anyhow!("The connection to the hub at {hub} ended.").into(),
                Err(_) => return anyhow!(
                    "The hub at {hub} has not answered for {} seconds.",
                    SILENCE.as_secs()
                )
                .into(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_up_to_a_minute_and_random_takes_up_to_half_away() {
        let longest = [2, 4, 8, 16, 32, 60, 60];
        for (failed_tries, longest) in (1..).zip(longest).chain([(u32::MAX, 60)]) {
            let longest = Duration::from_secs(longest);
            assert_eq!(wait_before_next(failed_tries, 0.0), longest / 2);
            assert_eq!(wait_before_next(failed_tries, 1.0), longest);
            let wait = wait_before_next(failed_tries, rand::random());
            assert!(wait >= longest / 2 && wait <= longest, "{wait:?}");
        }
    }
}
