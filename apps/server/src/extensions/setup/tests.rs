use super::super::{load, write_built_in};
use super::*;

const MANIFEST: &str = "api: 0
title: Demo
credentials:
  - { key: token, label: Token, prefix: demo- }
  - { key: secret, label: Signing secret }
settings: [{ key: channel, label: Channel }]
webhook: { signing: slack-v0, secret: secret }
events: { dm: { description: A message }, mention: { description: A mention } }
receive: { run: [python3, receive.py] }
actions: { post: { description: Post, run: [post] } }
";
const PART: &str = "{ title: Give all, text: Do it, fields: [secret, token] }";

/// The folder of an extension with this `setup`, and what Polvo makes of it.
fn demo(setup: &str) -> (tempfile::TempDir, Result<Option<SetupInfo>>) {
    demo_with(setup, |_| {})
}

fn demo_with(
    text: &str,
    change: impl FnOnce(&Path),
) -> (tempfile::TempDir, Result<Option<SetupInfo>>) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("extensions/demo");
    std::fs::create_dir_all(dir.join("workflows")).unwrap();
    std::fs::write(dir.join("extension.yaml"), format!("{MANIFEST}{text}")).unwrap();
    std::fs::write(dir.join("workflows/answer.yaml"), "steps: []\n").unwrap();
    std::fs::write(dir.join("app.yaml"), "url: \"{{webhook_address}}\"\n").unwrap();
    std::fs::write(dir.join("plain.yaml"), "name: Demo\n").unwrap();
    change(&dir);
    // The extension itself is read, whatever its setup is.
    let extension = load(tmp.path(), &"demo".parse().unwrap()).unwrap();
    assert_eq!(extension.manifest.actions["post"].run, ["post"]);
    let found = setup(&extension);
    (tmp, found)
}

fn refused(setup: &str) -> String {
    format!("{:#}", demo(setup).1.unwrap_err())
}

fn with_link(link: &str) -> String {
    format!(
        "setup: {{ connect: [{{ title: Make it, text: Do it, fields: [token], link: {link} }}] }}"
    )
}

#[test]
fn a_setup_brings_the_text_of_its_files_and_the_full_names_of_its_events() {
    assert!(demo("").1.unwrap().is_none());
    let text = "setup:
  connect:
    - title: Make the app
      text: |
        First this.
        Then **that**.
      text_without_address: Only this.
      link:
        label: Create it
        url: https://demo.example.com/new?a=1
        parameter: manifest
        file: app.yaml
        file_without_address: plain.yaml
      fields: [secret, channel]
      help: { title: Another way, text: Copy it. }
    - { title: Check, text: Wait, address_check: true }
    - { title: Install, text: Do it, fields: [token] }
  answer: { workflow: answer, events: [dm] }
  try:
    - { title: Say hello, text: Write, event: dm, until: sender_allowed }
    - { title: Ask, text: Write, event: dm, until: answered, copy: [What now?] }
";
    let found = demo(text).1.unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(found).unwrap(),
        serde_json::json!({
            "connect": [
                {
                    "title": "Make the app", "text": "First this.\nThen **that**.",
                    "text_without_address": "Only this.",
                    "link": {
                        "label": "Create it", "url": "https://demo.example.com/new?a=1",
                        "parameter": "manifest", "content": "url: \"{{webhook_address}}\"\n",
                        "content_without_address": "name: Demo\n",
                    },
                    "fields": ["secret", "channel"], "address_check": false,
                    "help": { "title": "Another way", "text": "Copy it." },
                },
                { "title": "Check", "text": "Wait", "fields": [], "address_check": true },
                { "title": "Install", "text": "Do it", "fields": ["token"], "address_check": false },
            ],
            "answer": { "workflow": "answer", "content": "steps: []\n", "events": ["demo.dm"] },
            "try": [
                { "title": "Say hello", "text": "Write", "event": "demo.dm", "until": "sender_allowed", "copy": [] },
                { "title": "Ask", "text": "Write", "event": "demo.dm", "until": "answered", "copy": ["What now?"] },
            ],
        })
    );
}

#[test]
fn a_setup_that_could_not_be_followed_is_refused_with_the_reason() {
    let connect = |parts: &str| format!("setup: {{ connect: [{parts}] }}");
    let and = |rest: &str| format!("setup: {{ connect: [{PART}], {rest} }}");
    let hello = "title: Hello, text: Write, event: dm";
    for (text, why) in [
        ("setup: {}".to_string(), "missing field `connect`"),
        ("setup: later".to_string(), "invalid type"),
        (connect(""), "it has no part"),
        (and("page: x"), "unknown field `page`"),
        (
            connect("{ title: A, text: B, fields: [password] }"),
            "`password` is not in",
        ),
        (
            connect("{ title: A, text: B, fields: [token, token] }"),
            "asked for twice",
        ),
        (connect("{ title: A, text: B }"), "never done"),
        (
            connect("{ title: ' ', text: B, fields: [token] }"),
            "`title` must not be empty",
        ),
        (
            connect("{ title: A, text: B, fields: [secret] }"),
            "no part asks for `token`",
        ),
        (
            connect("{ title: A, text: B, fields: [token], address_check: true }"),
            "needs the secret of `webhook`",
        ),
        (
            "setup: { connect: [{ title: A, text: B, fields: [token] }], \
             answer: { workflow: answer, events: [dm] } }"
                .to_string(),
            "`answer` needs the secret of `webhook`",
        ),
        (
            and("answer: { workflow: answer, events: [] }"),
            "at least one event",
        ),
        (
            and("answer: { workflow: answer, events: [call] }"),
            "`call` is not in",
        ),
        (
            and("answer: { workflow: ../answer, events: [dm] }"),
            "a workflow's name",
        ),
        (
            and("answer: { workflow: other, events: [dm] }"),
            "`workflows/other.yaml` cannot be read",
        ),
        (
            and(&format!("try: [{{ {hello}, until: answered }}]")),
            "`dm` is not in `events` of `answer`",
        ),
        (
            and(&format!(
                "answer: {{ workflow: answer, events: [dm] }}, try: [{{ {hello}, until: later }}]"
            )),
            "unknown variant `later`",
        ),
    ] {
        let err = refused(&text);
        assert!(err.contains(why), "{text}\n--- error: {err}");
    }
}

#[test]
fn a_link_is_https_and_says_what_it_carries() {
    let ok = "label: Open, url: 'https://demo.example.com'";
    assert!(demo(&with_link(&format!("{{ {ok} }}"))).1.is_ok());
    for (link, why) in [
        (
            "{ label: Open, url: 'http://demo.example.com' }".to_string(),
            "https://",
        ),
        (
            "{ label: Open, url: 'javascript:alert(1)' }".to_string(),
            "https://",
        ),
        (
            "{ label: Open, url: 'https://a:b@demo.example.com' }".to_string(),
            "no login",
        ),
        ("{ label: Open, url: demo }".to_string(), "`demo`"),
        (format!("{{ {ok}, file: plain.yaml }}"), "need each other"),
        (format!("{{ {ok}, parameter: text }}"), "need each other"),
        (
            format!("{{ {ok}, parameter: 'a&b', file: plain.yaml }}"),
            "`parameter`",
        ),
        (
            format!("{{ {ok}, parameter: text, file: app.yaml }}"),
            "`file_without_address` is needed",
        ),
        (
            format!("{{ {ok}, parameter: text, file: app.yaml, file_without_address: app.yaml }}"),
            "must not have",
        ),
    ] {
        let err = refused(&with_link(&link));
        assert!(err.contains(why), "{link}\n--- error: {err}");
    }
}

#[test]
fn a_file_outside_the_folder_or_too_large_is_refused() {
    let link = |file: &str| {
        with_link(&format!(
            "{{ label: Open, url: 'https://demo.example.com', parameter: text, file: '{file}' }}"
        ))
    };
    for (file, why) in [
        ("", "not a path inside"),
        ("/etc/hosts", "not a path inside"),
        ("../../secret.key", "not a path inside"),
        ("workflows/../plain.yaml", "not a path inside"),
        ("workflows", "is not a file"),
        ("gone.yaml", "cannot be read"),
        ("large.yaml", "larger than 4 KiB"),
        ("binary.yaml", "is not text"),
    ] {
        let (_tmp, found) = demo_with(&link(file), |dir| {
            std::fs::write(dir.join("large.yaml"), "a".repeat(4 * 1024 + 1)).unwrap();
            std::fs::write(dir.join("binary.yaml"), [0xff, 0xfe]).unwrap();
        });
        let err = format!("{:#}", found.unwrap_err());
        assert!(err.contains(why), "{file}\n--- error: {err}");
    }
    let (_tmp, found) = demo_with(&link("full.yaml"), |dir| {
        std::fs::write(dir.join("full.yaml"), "a".repeat(4 * 1024)).unwrap();
    });
    assert!(found.is_ok());
}

#[cfg(unix)]
#[test]
fn no_link_is_followed_to_a_file_not_even_inside_the_folder() {
    use std::os::unix::fs::symlink;
    let open = |file: &str| {
        with_link(&format!(
            "{{ label: Open, url: 'https://demo.example.com', parameter: text, file: {file} }}"
        ))
    };
    let answer =
        format!("setup: {{ connect: [{PART}], answer: {{ workflow: linked, events: [dm] }} }}");
    for text in [
        open("outside.yaml"),
        open("inside.yaml"),
        open("folder/secret.key"),
        answer,
    ] {
        let (_tmp, found) = demo_with(&text, |dir| {
            let data = dir.parent().unwrap().parent().unwrap();
            std::fs::write(data.join("secret.key"), "private").unwrap();
            symlink(data.join("secret.key"), dir.join("outside.yaml")).unwrap();
            symlink("plain.yaml", dir.join("inside.yaml")).unwrap();
            symlink(data, dir.join("folder")).unwrap();
            symlink(data.join("secret.key"), dir.join("workflows/linked.yaml")).unwrap();
        });
        let err = format!("{:#}", found.unwrap_err());
        assert!(err.contains("behind a link"), "{text}\n--- error: {err}");
    }
}

#[test]
fn the_app_that_slack_is_asked_to_make_can_answer_or_only_post() {
    let tmp = tempfile::tempdir().unwrap();
    write_built_in(tmp.path()).unwrap();
    let slack = load(tmp.path(), &"slack".parse().unwrap()).unwrap();
    let found = setup(&slack).unwrap().unwrap();
    let link = found.connect[0].link.as_ref().unwrap();
    assert_eq!(link.url, "https://api.slack.com/apps?new_app=1");
    assert_eq!(link.parameter.as_deref(), Some("manifest_yaml"));
    let app = |text: &str| serde_yaml::from_str::<serde_json::Value>(text).unwrap();

    let address = "https://polvo.example.com/webhooks/t0ken";
    let content = link.content.as_ref().unwrap();
    let answers = app(&content.replace(ADDRESS_SLOT, address));
    assert_eq!(
        answers,
        serde_json::json!({
            "display_information": { "name": "Polvo" },
            "features": {
                "app_home": {
                    "home_tab_enabled": false,
                    "messages_tab_enabled": true,
                    "messages_tab_read_only_enabled": false,
                },
                "bot_user": { "display_name": "Polvo" },
            },
            "oauth_config": {
                "scopes": { "bot": ["app_mentions:read", "chat:write", "im:history"] },
            },
            "settings": {
                "event_subscriptions": {
                    "request_url": address,
                    "bot_events": ["app_mention", "message.im"],
                },
                "org_deploy_enabled": false,
                "socket_mode_enabled": false,
                "token_rotation_enabled": false,
            },
        })
    );

    let posts = app(link.content_without_address.as_ref().unwrap());
    assert_eq!(
        posts["oauth_config"]["scopes"]["bot"],
        serde_json::json!(["chat:write"])
    );
    assert!(posts["settings"].get("event_subscriptions").is_none());

    let answer = found.answer.unwrap();
    assert_eq!(answer.workflow.as_str(), "answer-in-slack");
    let events = answer.events.iter().map(EventName::to_string);
    assert_eq!(events.collect::<Vec<_>>(), ["slack.dm", "slack.mention"]);
    assert_eq!(found.r#try.len(), 3);
}

/// GitHub sends its `ping` as soon as it has the address, so the token and the secret come first.
#[test]
fn github_gets_the_address_after_the_token_and_the_secret_are_given() {
    let tmp = tempfile::tempdir().unwrap();
    write_built_in(tmp.path()).unwrap();
    let github = load(tmp.path(), &"github".parse().unwrap()).unwrap();
    let found = setup(&github).unwrap().unwrap();
    let parts = found.connect.iter();
    let parts = parts.map(|part| (part.fields.join(","), part.address_check));
    assert_eq!(
        parts.collect::<Vec<_>>(),
        [
            ("token".into(), false),
            ("webhook_secret".into(), false),
            (String::new(), true)
        ]
    );
    // The fewest rights: GitHub fills them in from the link.
    let link = found.connect[0].link.as_ref().unwrap();
    let url = Url::parse(&link.url).unwrap();
    let rights = url
        .query_pairs()
        .filter(|(key, _)| key != "name" && key != "description");
    assert_eq!(
        rights.collect::<Vec<_>>(),
        [
            ("pull_requests".into(), "write".into()),
            ("actions".into(), "read".into())
        ]
    );
    let answer = found.answer.unwrap();
    assert_eq!(answer.workflow.as_str(), "explain-failed-checks");
    assert_eq!(answer.events[0].to_string(), "github.check-finished");
}
