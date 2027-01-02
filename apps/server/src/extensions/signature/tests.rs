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
        verify_webhook(WebhookSigning::SlackV0, "wrong-secret", &headers, body, now).unwrap_err(),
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
