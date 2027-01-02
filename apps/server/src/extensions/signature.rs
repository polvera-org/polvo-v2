//! Pure webhook signature verification and post-check challenge extraction.
//!
//! Only [`verify_webhook`] can build a [`VerifiedWebhook`], so a caller cannot read a setup
//! challenge until the checks of its scheme have passed.

use std::fmt;
use std::time::Duration;

use chrono::{DateTime, Utc};
use http::{HeaderMap, HeaderName};
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::WebhookSigning;

/// Maximum age (or clock skew into the future) of a signed webhook request.
pub const MAX_TIMESTAMP_DRIFT: Duration = Duration::from_secs(5 * 60);

/// Maximum length of a plain-text setup challenge echoed back to a service.
const MAX_CHALLENGE_BYTES: usize = 1024;

const SLACK_SIGNATURE_HEADER: &str = "x-slack-signature";
const SLACK_TIMESTAMP_HEADER: &str = "x-slack-request-timestamp";

/// A webhook request that passed the checks of its scheme.
///
/// Only [`verify_webhook`] creates one, so methods on this type — including [`Self::challenge`] —
/// cannot run before verification succeeds.
#[derive(Debug, Clone)]
pub struct VerifiedWebhook<'a> {
    signing: WebhookSigning,
    body: &'a [u8],
    signature: [u8; 32],
}

/// Why a webhook failed signature verification.
///
/// HTTP routes map every variant to the same `401` response so unauthenticated callers cannot tell
/// a bad signature apart from a stale timestamp or a missing secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureError {
    MissingSecret,
    MissingHeader(String),
    DuplicateHeader(String),
    InvalidTimestamp,
    TimestampOutOfWindow,
    InvalidSignature,
}

impl fmt::Display for SignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingSecret => f.write_str("signing secret is empty"),
            Self::MissingHeader(name) => write!(f, "missing header `{name}`"),
            Self::DuplicateHeader(name) => write!(f, "duplicate header `{name}`"),
            Self::InvalidTimestamp => f.write_str("invalid request timestamp"),
            Self::TimestampOutOfWindow => {
                f.write_str("request timestamp is outside the 5-minute window")
            }
            Self::InvalidSignature => f.write_str("invalid webhook signature"),
        }
    }
}

impl std::error::Error for SignatureError {}

/// Checks a raw webhook request as `signing` says: an HMAC-SHA256 signature over the exact raw body
/// bytes, and with `slack-v0` also over a timestamp (within [`MAX_TIMESTAMP_DRIFT`]).
pub fn verify_webhook<'a>(
    signing: WebhookSigning,
    secret: &str,
    headers: &HeaderMap,
    body: &'a [u8],
    now: DateTime<Utc>,
) -> Result<VerifiedWebhook<'a>, SignatureError> {
    if secret.is_empty() {
        return Err(SignatureError::MissingSecret);
    }
    let signature = match &signing {
        WebhookSigning::SlackV0 => verify_slack_v0(secret, headers, body, now)?,
        WebhookSigning::HmacSha256 { signature_header } => {
            verify_hmac_sha256(secret, signature_header, headers, body)?
        }
    };
    Ok(VerifiedWebhook {
        signing,
        body,
        signature,
    })
}

impl<'a> VerifiedWebhook<'a> {
    /// The verified raw request body bytes.
    pub fn body(&self) -> &'a [u8] {
        self.body
    }

    /// The names of the headers that hold the signature and, if one is signed, the time.
    pub fn signed_headers(&self) -> Vec<&str> {
        match &self.signing {
            WebhookSigning::SlackV0 => vec![SLACK_SIGNATURE_HEADER, SLACK_TIMESTAMP_HEADER],
            WebhookSigning::HmacSha256 { signature_header } => vec![signature_header.as_str()],
        }
    }

    /// The signature that was checked, as text. The same request sent again has the same one,
    /// and a request with another body or another signed time has another.
    pub fn delivery_key(&self) -> String {
        hex::encode(self.signature)
    }

    /// If this verified webhook is a setup challenge, returns the plain-text challenge to echo
    /// back with `200 OK` and `Content-Type: text/plain`.
    pub fn challenge(&self) -> Option<String> {
        match self.signing {
            WebhookSigning::SlackV0 => slack_url_verification_challenge(self.body),
            WebhookSigning::HmacSha256 { .. } => None,
        }
    }
}

fn verify_slack_v0(
    secret: &str,
    headers: &HeaderMap,
    body: &[u8],
    now: DateTime<Utc>,
) -> Result<[u8; 32], SignatureError> {
    let timestamp_str = single_header(
        headers,
        SLACK_TIMESTAMP_HEADER,
        SignatureError::InvalidTimestamp,
    )?;
    if timestamp_str.is_empty() || !timestamp_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SignatureError::InvalidTimestamp);
    }
    let timestamp: i64 = timestamp_str
        .parse()
        .map_err(|_| SignatureError::InvalidTimestamp)?;
    if now.timestamp().abs_diff(timestamp) > MAX_TIMESTAMP_DRIFT.as_secs() {
        return Err(SignatureError::TimestampOutOfWindow);
    }

    let signature_str = single_header(
        headers,
        SLACK_SIGNATURE_HEADER,
        SignatureError::InvalidSignature,
    )?;
    let hex_sig = signature_str
        .strip_prefix("v0=")
        .ok_or(SignatureError::InvalidSignature)?;
    let expected = hmac_sha256(
        secret.as_bytes(),
        &[b"v0:", timestamp_str.as_bytes(), b":", body],
    );
    check_hex(hex_sig, expected)
}

fn verify_hmac_sha256(
    secret: &str,
    signature_header: &HeaderName,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<[u8; 32], SignatureError> {
    let signature_str = single_header(
        headers,
        signature_header.as_str(),
        SignatureError::InvalidSignature,
    )?;
    let hex_sig = signature_str
        .strip_prefix("sha256=")
        .unwrap_or(signature_str);
    check_hex(hex_sig, hmac_sha256(secret.as_bytes(), &[body]))
}

/// Gives `expected` back when `hex_sig` is its hex. Compares in constant time.
fn check_hex(hex_sig: &str, expected: [u8; 32]) -> Result<[u8; 32], SignatureError> {
    let mut provided = [0u8; 32];
    hex::decode_to_slice(hex_sig, &mut provided).map_err(|_| SignatureError::InvalidSignature)?;
    if !bool::from(expected.ct_eq(&provided)) {
        return Err(SignatureError::InvalidSignature);
    }
    Ok(expected)
}

fn single_header<'a>(
    headers: &'a HeaderMap,
    name: &str,
    non_utf8: SignatureError,
) -> Result<&'a str, SignatureError> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Err(SignatureError::MissingHeader(name.into()));
    };
    if values.next().is_some() {
        return Err(SignatureError::DuplicateHeader(name.into()));
    }
    first.to_str().map_err(|_| non_utf8)
}

fn slack_url_verification_challenge(body: &[u8]) -> Option<String> {
    let payload: Value = serde_json::from_slice(body).ok()?;
    if payload.get("type").and_then(Value::as_str) != Some("url_verification") {
        return None;
    }
    let challenge = payload.get("challenge").and_then(Value::as_str)?;
    if challenge.is_empty() || challenge.len() > MAX_CHALLENGE_BYTES {
        return None;
    }
    Some(challenge.to_string())
}

/// RFC 2104 HMAC-SHA256 over `parts` concatenated in order.
fn hmac_sha256(secret: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut key = [0u8; BLOCK];
    if secret.len() > BLOCK {
        key[..32].copy_from_slice(&Sha256::digest(secret));
    } else {
        key[..secret.len()].copy_from_slice(secret);
    }

    let mut inner = Sha256::new();
    inner.update(key.map(|b| b ^ 0x36));
    for part in parts {
        inner.update(part);
    }
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(key.map(|b| b ^ 0x5c));
    outer.update(inner_digest);
    outer.finalize().into()
}

#[cfg(test)]
mod tests {
    use http::HeaderValue;

    use super::*;

    fn sign_slack_v0(secret: &str, timestamp: &str, body: &[u8]) -> HeaderMap {
        let mac = hmac_sha256(
            secret.as_bytes(),
            &[b"v0:", timestamp.as_bytes(), b":", body],
        );
        let mut headers = HeaderMap::new();
        headers.insert(
            SLACK_TIMESTAMP_HEADER,
            HeaderValue::from_str(timestamp).unwrap(),
        );
        headers.insert(
            SLACK_SIGNATURE_HEADER,
            HeaderValue::from_str(&format!("v0={}", hex::encode(mac))).unwrap(),
        );
        headers
    }

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(secs, 0).unwrap()
    }

    #[test]
    fn hmac_sha256_matches_rfc_4231_vectors() {
        // Test Case 1
        assert_eq!(
            hex::encode(hmac_sha256(&[0x0b; 20], &[b"Hi There"])),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // Test Case 2 (also split across parts)
        assert_eq!(
            hex::encode(hmac_sha256(
                b"Jefe",
                &[b"what do ya want ", b"for nothing?"]
            )),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Test Case 6: key longer than the 64-byte SHA-256 block size (131 bytes)
        assert_eq!(
            hex::encode(hmac_sha256(
                &[0xaa; 131],
                &[b"Test Using Larger Than Block-Size Key - Hash Key First"]
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn slack_official_vector_verifies() {
        let secret = "8f742231b10e8888abcd99yyyzzz85a5";
        let ts = "1531420618";
        let body = b"token=xyzz0WbapA4vBCDEFasx0q6G&team_id=T1DC2JH3J&team_domain=testteamnow&channel_id=G8PSS9T3V&channel_name=foobar&user_id=U2CERLKJA&user_name=roadrunner&command=%2Fwebhook-collect&text=&response_url=https%3A%2F%2Fhooks.slack.com%2Fcommands%2FT1DC2JH3J%2F397700885554%2F96rGlfmibIGlgcZRskXaIFfN&trigger_id=398738663015.47445629121.803a0bc887a14d10d2c447fce8b6703c";
        let mut headers = HeaderMap::new();
        headers.insert(SLACK_TIMESTAMP_HEADER, HeaderValue::from_static(ts));
        headers.insert(
            SLACK_SIGNATURE_HEADER,
            HeaderValue::from_static(
                "v0=a2114d57b48eac39b9ad189dd8316235a7b4a8d21a10bd27519666489c69b503",
            ),
        );
        let verified = verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &headers,
            body,
            at(1531420618),
        )
        .unwrap();
        assert_eq!(verified.body(), body);
        assert_eq!(verified.challenge(), None);
    }

    #[test]
    fn wrong_signature_tampered_body_and_empty_secret_are_refused() {
        let secret = "test-signing-secret";
        let body = br#"{"type":"event_callback","event_id":"Ev1"}"#;
        let headers = sign_slack_v0(secret, "1700000000", body);
        let now = at(1700000000);

        assert!(verify_webhook(WebhookSigning::SlackV0, secret, &headers, body, now).is_ok());
        assert_eq!(
            verify_webhook(WebhookSigning::SlackV0, "", &headers, body, now).unwrap_err(),
            SignatureError::MissingSecret
        );
        assert_eq!(
            verify_webhook(WebhookSigning::SlackV0, "wrong-secret", &headers, body, now)
                .unwrap_err(),
            SignatureError::InvalidSignature
        );

        // One byte changed in the raw body.
        let mut tampered = body.to_vec();
        let idx = tampered.len() - 3;
        tampered[idx] = b'2';
        assert_eq!(
            verify_webhook(WebhookSigning::SlackV0, secret, &headers, &tampered, now).unwrap_err(),
            SignatureError::InvalidSignature
        );

        // Missing or wrong version prefix.
        let mut bad_prefix = headers.clone();
        bad_prefix.insert(
            SLACK_SIGNATURE_HEADER,
            HeaderValue::from_static(
                "v1=0000000000000000000000000000000000000000000000000000000000000000",
            ),
        );
        assert_eq!(
            verify_webhook(WebhookSigning::SlackV0, secret, &bad_prefix, body, now).unwrap_err(),
            SignatureError::InvalidSignature
        );
    }

    #[test]
    fn timestamp_window_and_header_rules_are_enforced() {
        let secret = "test-signing-secret";
        let body = b"{}";
        let ts = 1_700_000_000i64;
        let headers = sign_slack_v0(secret, &ts.to_string(), body);

        // Exact 5-minute boundaries (past and future) pass; 301 seconds fail.
        assert!(
            verify_webhook(
                WebhookSigning::SlackV0,
                secret,
                &headers,
                body,
                at(ts + 300)
            )
            .is_ok()
        );
        assert!(
            verify_webhook(
                WebhookSigning::SlackV0,
                secret,
                &headers,
                body,
                at(ts - 300)
            )
            .is_ok()
        );
        assert_eq!(
            verify_webhook(
                WebhookSigning::SlackV0,
                secret,
                &headers,
                body,
                at(ts + 301)
            )
            .unwrap_err(),
            SignatureError::TimestampOutOfWindow
        );
        assert_eq!(
            verify_webhook(
                WebhookSigning::SlackV0,
                secret,
                &headers,
                body,
                at(ts - 301)
            )
            .unwrap_err(),
            SignatureError::TimestampOutOfWindow
        );

        // Missing or duplicate headers are refused.
        let empty = HeaderMap::new();
        assert_eq!(
            verify_webhook(WebhookSigning::SlackV0, secret, &empty, body, at(ts)).unwrap_err(),
            SignatureError::MissingHeader(SLACK_TIMESTAMP_HEADER.into())
        );
        let mut dup = headers.clone();
        dup.append(SLACK_SIGNATURE_HEADER, HeaderValue::from_static("v0=aa"));
        assert_eq!(
            verify_webhook(WebhookSigning::SlackV0, secret, &dup, body, at(ts)).unwrap_err(),
            SignatureError::DuplicateHeader(SLACK_SIGNATURE_HEADER.into())
        );

        // Non-digit timestamps (including leading `+` or `-`) are refused.
        for bad_ts in [
            "",
            "+1700000000",
            "-1700000000",
            "abc",
            "999999999999999999999",
        ] {
            let mut h = headers.clone();
            h.insert(
                SLACK_TIMESTAMP_HEADER,
                HeaderValue::from_str(bad_ts).unwrap(),
            );
            assert_eq!(
                verify_webhook(WebhookSigning::SlackV0, secret, &h, body, at(ts)).unwrap_err(),
                SignatureError::InvalidTimestamp,
                "{bad_ts}"
            );
        }
    }

    #[test]
    fn challenge_is_returned_only_after_verification_and_only_for_url_verification() {
        let secret = "test-signing-secret";
        let ts = 1_700_000_000i64;
        let challenge_body =
            br#"{"type":"url_verification","challenge":"3eZbrw1aBm2rZgRNFdxV2595E9CY3gmd"}"#;
        let headers = sign_slack_v0(secret, &ts.to_string(), challenge_body);

        let verified = verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &headers,
            challenge_body,
            at(ts),
        )
        .unwrap();
        assert_eq!(
            verified.challenge().as_deref(),
            Some("3eZbrw1aBm2rZgRNFdxV2595E9CY3gmd")
        );

        // Bad signature cannot produce a VerifiedWebhook at all.
        assert!(
            verify_webhook(
                WebhookSigning::SlackV0,
                "wrong",
                &headers,
                challenge_body,
                at(ts)
            )
            .is_err()
        );

        // An ordinary event that happens to carry a `challenge` key is not a url_verification.
        let non_challenge = br#"{"type":"event_callback","challenge":"not-a-setup"}"#;
        let headers = sign_slack_v0(secret, &ts.to_string(), non_challenge);
        let verified = verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &headers,
            non_challenge,
            at(ts),
        )
        .unwrap();
        assert_eq!(verified.challenge(), None);

        // Empty challenge is ignored.
        let empty_challenge = br#"{"type":"url_verification","challenge":""}"#;
        let headers = sign_slack_v0(secret, &ts.to_string(), empty_challenge);
        let verified = verify_webhook(
            WebhookSigning::SlackV0,
            secret,
            &headers,
            empty_challenge,
            at(ts),
        )
        .unwrap();
        assert_eq!(verified.challenge(), None);
    }
}
