use super::*;

fn refused(text: &str) -> String {
    let err = read_manifest(&"slack".parse().unwrap(), text).unwrap_err();
    format!("{err:#}")
}

#[test]
fn a_manifest_names_its_actions() {
    let text = "api: 0\ntitle: Slack\nactions:\n  post:\n    description: Post a message\n    run: [python3, actions/post.py]\n";
    let manifest = read_manifest(&"slack".parse().unwrap(), text).unwrap();
    assert_eq!(manifest.title, "Slack");
    assert_eq!(manifest.actions["post"].run, ["python3", "actions/post.py"]);
    // A `help` of spaces only is none.
    let fields = "api: 0\ntitle: Slack\ncredentials:\n  - { key: a, label: A, help: \" Find it there. \" }\n  - { key: b, label: B, help: \"  \" }";
    let manifest = read_manifest(&"slack".parse().unwrap(), fields).unwrap();
    let help = manifest
        .credentials
        .iter()
        .map(|field| field.help.as_deref());
    assert_eq!(help.collect::<Vec<_>>(), [Some("Find it there."), None]);
    // Every part is optional: an extension may bring only a skill.
    assert!(read_manifest(&"notes".parse().unwrap(), "api: 0\ntitle: Notes").is_ok());
}

#[test]
fn a_version_or_a_key_that_polvo_does_not_know_is_refused() {
    assert!(refused("title: Slack").contains("must start with `api: 0`"));
    assert!(refused("api: 1\ntitle: Slack").contains("`api: 1`"));
    assert!(refused("api: \"0\"\ntitle: Slack").contains("reads only `api: 0`"));
    assert!(refused("api: 0\ntitle: Slack\npage: page/").contains("unknown field `page`"));
    let action = |body: &str| format!("api: 0\ntitle: Slack\nactions:\n  {body}");
    assert!(refused(&action("post: { description: Post, run: [x], retry: 2 }")).contains("retry"));
    assert!(refused(&action("post: { description: Post, run: [] }")).contains("slack.post"));
    assert!(refused(&action("post: { description: Post, run: [''] }")).contains("slack.post"));
    assert!(refused(&action("Post_It: { description: Post, run: [x] }")).contains("Post_It"));
    assert!(refused("api: 0\ntitle: ' '").contains("title"));
}

#[test]
fn a_manifest_lists_the_fields_of_a_connection() {
    let text = "api: 0\ntitle: Slack\ncredentials:\n  - { key: bot_token, label: Bot token }\nsettings:\n  - { key: channel, label: Channel }\n";
    let manifest = read_manifest(&"slack".parse().unwrap(), text).unwrap();
    assert_eq!(manifest.credentials[0].key, "bot_token");
    assert_eq!(manifest.settings[0].label, "Channel");

    let fields = |list: &str, body: &str| format!("api: 0\ntitle: Slack\n{list}: [{body}]");
    let token = "{ key: bot_token, label: Bot token }";
    for (text, why) in [
        (
            fields("credentials", "{ key: Bot-Token, label: x }"),
            "Bot-Token",
        ),
        (fields("settings", "{ key: '', label: x }"), "is not a key"),
        (fields("credentials", &format!("{token}, {token}")), "twice"),
        (fields("settings", "{ key: channel, label: ' ' }"), "label"),
        (fields("settings", "{ key: channel }"), "label"),
        (
            fields("settings", "{ key: a, label: b, type: secret }"),
            "type",
        ),
        (
            fields("settings", "{ key: a, label: b, prefix: x- }"),
            "only a credential",
        ),
        (
            fields("credentials", "{ key: a, label: b, prefix: ' ' }"),
            "without spaces",
        ),
    ] {
        assert!(refused(&text).contains(why), "{text}: {}", refused(&text));
    }
}

#[test]
fn an_id_is_a_safe_folder_name_and_an_action_has_two_parts() {
    for bad in ["", "..", "a/b", "Slack", "a.b", "a_b", "a b"] {
        assert!(bad.parse::<ExtensionId>().is_err(), "{bad}");
    }
    let name: ActionName = "cal-com.book-2".parse().unwrap();
    assert_eq!(name.extension.as_str(), "cal-com");
    assert_eq!(name.action(), "book-2");
    assert_eq!(name.to_string(), "cal-com.book-2");
    for bad in ["slack", "slack.", ".post", "slack.post.now", "../x.post"] {
        assert!(bad.parse::<ActionName>().is_err(), "{bad}");
    }
    let event: EventName = "cal-com.booking-2".parse().unwrap();
    assert_eq!(event.extension.as_str(), "cal-com");
    assert_eq!(event.event(), "booking-2");
    assert_eq!(event.to_string(), "cal-com.booking-2");
    for bad in [
        "slack",
        "slack.",
        ".mention",
        "slack.mention.now",
        "slack.Mention",
        "slack.a_b",
        "../x.mention",
    ] {
        assert!(bad.parse::<EventName>().is_err(), "{bad}");
    }
}

#[test]
fn a_manifest_names_its_webhook_events_and_receive() {
    let text = "\
api: 0
title: Slack
credentials:
  - { key: signing_secret, label: Signing secret }
webhook:
  signing: slack-v0
  secret: signing_secret
events:
  mention:
    description: Someone mentions the bot
receive:
  run: [python3, receive.py]
";
    let manifest = read_manifest(&"slack".parse().unwrap(), text).unwrap();
    assert_eq!(
        manifest.webhook,
        Some(WebhookConfig {
            signing: WebhookSigning::SlackV0,
            headers: Vec::new(),
            secret: "signing_secret".into(),
        })
    );
    assert_eq!(
        manifest.events["mention"].description,
        "Someone mentions the bot"
    );
    assert_eq!(
        manifest.receive.as_ref().unwrap().run,
        ["python3", "receive.py"]
    );

    let signing = "signing: hmac-sha256\n  signature_header: x-hub-signature-256";
    let manifest = text.replace("signing: slack-v0", signing);
    let manifest = read_manifest(&"github".parse().unwrap(), &manifest).unwrap();
    assert_eq!(
        manifest.webhook.unwrap().signing,
        WebhookSigning::HmacSha256 {
            signature_header: HeaderName::from_static("x-hub-signature-256"),
        }
    );

    // Only the events of Polvo itself need no webhook.
    let alone = "api: 0\ntitle: X\nevents: { mention: { description: Mention } }\n";
    assert!(refused(alone).contains("`webhook` is needed"));
    assert!(read_manifest(&"polvo".parse().unwrap(), alone).is_ok());

    let base = "api: 0\ntitle: Slack\ncredentials: [{ key: signing_secret, label: Secret }]\n";
    let valid_webhook = "webhook: { signing: slack-v0, secret: signing_secret }\n";
    let valid_events = "events: { mention: { description: Mention } }\n";
    let valid_receive = "receive: { run: [python3, receive.py] }\n";
    for (yaml, why) in [
        (
            format!("{base}{valid_webhook}{valid_events}"),
            "`receive` is needed",
        ),
        (
            format!("{base}{valid_events}{valid_receive}"),
            "`webhook` is needed",
        ),
        (
            format!("{base}{valid_webhook}{valid_receive}"),
            "at least one event",
        ),
        (
            format!(
                "{base}webhook: {{ signing: slack-v0, secret: other }}\n{valid_events}{valid_receive}"
            ),
            "is not in `credentials`",
        ),
        (
            format!(
                "{base}webhook: {{ signing: linear, secret: signing_secret }}\n{valid_events}{valid_receive}"
            ),
            "unknown variant `linear`",
        ),
        (
            format!(
                "{base}webhook: {{ signing: slack-v0, secret: signing_secret, header: x }}\n{valid_events}{valid_receive}"
            ),
            "unknown field `header`",
        ),
        (
            format!(
                "{base}webhook: {{ signing: hmac-sha256, secret: signing_secret }}\n{valid_events}{valid_receive}"
            ),
            "`webhook.signature_header` is needed with `hmac-sha256`",
        ),
        (
            format!(
                "{base}webhook: {{ signing: slack-v0, signature_header: x-slack-signature, secret: signing_secret }}\n{valid_events}{valid_receive}"
            ),
            "`webhook.signature_header` is not for `slack-v0`",
        ),
        (
            format!(
                "{base}webhook: {{ signing: hmac-sha256, signature_header: X-Hub-Signature-256, secret: signing_secret }}\n{valid_events}{valid_receive}"
            ),
            "`X-Hub-Signature-256` is not the name of a header in lowercase",
        ),
        (
            format!(
                "{base}webhook: {{ signing: hmac-sha256, signature_header: '', secret: signing_secret }}\n{valid_events}{valid_receive}"
            ),
            "`webhook.signature_header`: `` is not the name",
        ),
        (
            format!(
                "{base}{valid_webhook}events: {{ Bad_Event: {{ description: x }} }}\n{valid_receive}"
            ),
            "Bad_Event",
        ),
        (
            format!(
                "{base}{valid_webhook}events: {{ mention: {{ description: ' ' }} }}\n{valid_receive}"
            ),
            "slack.mention",
        ),
        (
            format!(
                "{base}{valid_webhook}events: {{ mention: {{ description: x, extra: 1 }} }}\n{valid_receive}"
            ),
            "unknown field `extra`",
        ),
        (
            format!("{base}{valid_webhook}{valid_events}receive: {{ run: [] }}\n"),
            "`receive.run` must not be empty",
        ),
        (
            format!("{base}{valid_webhook}{valid_events}receive: {{ run: [''] }}\n"),
            "`receive.run` must not be empty",
        ),
        (
            format!("{base}{valid_webhook}{valid_events}receive: {{ run: [x], timeout: 5 }}\n"),
            "unknown field `timeout`",
        ),
    ] {
        let err = refused(&yaml);
        assert!(err.contains(why), "{yaml}\n--- error: {err}");
    }
}

#[test]
fn a_manifest_names_more_headers_for_receive_but_none_that_may_hold_a_credential() {
    let read = |signing: &str, headers: &str| {
        let text = format!(
            "api: 0
title: GitHub
credentials: [{{ key: secret, label: Secret }}]
webhook: {{ {signing}, secret: secret, headers: {headers} }}
events: {{ comment: {{ description: Someone comments }} }}
receive: {{ run: [python3, receive.py] }}
"
        );
        read_manifest(&"github".parse().unwrap(), &text)
            .map(|manifest| manifest.webhook.unwrap().headers)
            .map_err(|err| format!("{err:#}"))
    };
    let github = "signing: hmac-sha256, signature_header: x-hub-signature-256";
    let slack = "signing: slack-v0";

    let named = read(github, "[x-github-event, x-github-delivery]").unwrap();
    assert_eq!(named, ["x-github-event", "x-github-delivery"]);
    assert!(read(slack, "[x-slack-retry-num, x-forwarded-for, forwarded]").is_ok());
    assert!(read(github, "[]").unwrap().is_empty());
    assert!(read(github, "[a, b, c, d, e, f, g, h]").is_ok());

    for private in [
        "authorization",
        "proxy-authorization",
        "cookie",
        "x-api-key",
        "x-gitlab-token",
        "x-telegram-bot-api-secret-token",
        "x-forwarded-access-token",
        "x-auth-request-email",
        "x-amzn-oidc-accesstoken",
        "x-amzn-oidc-data",
        "x-goog-iap-jwt-assertion",
        "cf-access-jwt-assertion",
        "cf-access-client-secret",
        "x-original-url",
        "x-forwarded-uri",
        "x-envoy-original-path",
    ] {
        let err = read(github, &format!("[x-github-event, {private}]")).unwrap_err();
        assert!(err.contains("may hold a credential"), "{private}: {err}");
    }
    for (signing, headers, why) in [
        (github, "[x-hub-signature-256]", "without naming it here"),
        (slack, "[x-slack-signature]", "without naming it here"),
        (
            slack,
            "[x-slack-request-timestamp]",
            "without naming it here",
        ),
        (github, "[content-type]", "without naming it here"),
        (
            github,
            "[X-GitHub-Event]",
            "not the name of a header in lowercase",
        ),
        (github, "['']", "not the name of a header in lowercase"),
        (github, "[x-a, x-a]", "has `x-a` twice"),
        (github, "[a, b, c, d, e, f, g, h, i]", "more than 8"),
        (github, "x-github-event", "expected a sequence"),
    ] {
        let err = read(signing, headers).unwrap_err();
        assert!(err.contains(why), "{headers}: {err}");
    }
}
