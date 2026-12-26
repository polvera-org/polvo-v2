use std::time::Duration;

use anyhow::{Context, Error, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode, Upgraded, header};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout_at};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::join::{SavedHub, hub_client, printable, refusal};
use super::{NEEDS_UPDATE, PING_EVERY, REMOVED, REPLACED, SILENCE, VERSION_HEADER};

/// The longest wait between two tries.
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// A connection that held this long was good: the next wait is a short one again.
const HELD: Duration = LONGEST_WAIT;

/// Why a connection, or a try to make one, ended.
enum Ended {
    /// Another try cannot change it.
    ForGood(Error),
    ForNow(Error),
    /// The hub does not take this version, until one of the two is updated.
    Outdated(Error),
}

impl<E: Into<Error>> From<E> for Ended {
    fn from(why: E) -> Self {
        Self::ForNow(why.into())
    }
}

/// Stays connected to the hub, and connects again when the connection is gone. It returns only
/// with a reason that ends this for good.
pub(super) async fn stay_connected(saved: &SavedHub, version: &str) -> Result<()> {
    let hub = &saved.hub;
    // An address that cannot be used stays so.
    let client = hub_client(hub)?;
    let mut failed_tries = 0;
    // Each change is said once. A refusal and an unreachable hub each end the other.
    let mut said_unreachable = false;
    let mut said_outdated = String::new();
    loop {
        let ended = match open(&client, saved, version).await {
            Ok(socket) => {
                println!("Connected to the hub at {hub}");
                said_unreachable = false;
                said_outdated.clear();
                let since = Instant::now();
                let ended = hold(socket, hub).await;
                if since.elapsed() >= HELD {
                    failed_tries = 0;
                }
                ended
            }
            Err(ended) => ended,
        };
        let why = match ended {
            Ended::ForGood(why) => return Err(why),
            Ended::ForNow(why) => why,
            Ended::Outdated(why) => {
                let why = why.to_string();
                if why != said_outdated {
                    println!("{why}");
                    said_outdated = why;
                }
                said_unreachable = false;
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

async fn open(
    client: &Client,
    saved: &SavedHub,
    version: &str,
) -> Result<WebSocketStream<Upgraded>, Ended> {
    let hub = &saved.hub;
    let key = generate_key();
    let response = client
        .get(format!("{hub}/api/v1/arms/connect"))
        .bearer_auth(&saved.token)
        .header(VERSION_HEADER, version)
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
        let (code, why) = refusal(hub, response).await;
        // A proxy in front of the hub answers 401 too, and may be put right again.
        let unknown = status == StatusCode::UNAUTHORIZED && code.as_deref() == Some("arm_unknown");
        return Err(if unknown {
            Ended::ForGood(why)
        } else if code.as_deref() == Some(NEEDS_UPDATE) {
            Ended::Outdated(why)
        } else {
            Ended::ForNow(why)
        });
    }
    let connection = response.upgrade().await?;
    Ok(WebSocketStream::from_raw_socket(connection, Role::Client, None).await)
}

/// Keeps the connection until it ends.
async fn hold(mut socket: WebSocketStream<Upgraded>, hub: &str) -> Ended {
    let mut pings = interval(PING_EVERY);
    pings.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            // A failed ping is no news: the read below ends too, and may still have the hub's reason.
            _ = pings.tick() => { let _ = socket.send(Message::Ping(Default::default())).await; }
            message = timeout_at(heard + SILENCE, socket.next()) => match message {
                Ok(Some(Ok(Message::Close(Some(frame))))) if !frame.reason.is_empty() => {
                    let why = anyhow!(printable(&frame.reason));
                    return match u16::from(frame.code) {
                        REMOVED | REPLACED => Ended::ForGood(why),
                        _ => Ended::ForNow(why),
                    };
                }
                Ok(Some(Ok(_))) => heard = Instant::now(),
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
