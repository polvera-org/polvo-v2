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
mod tests;
