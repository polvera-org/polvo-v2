//! The setup of an extension as its own files describe it: what the page shows, step by step,
//! until the space is connected and an agent answers.
//!
//! It is read apart from the rest of the manifest, and only for the page. So a mistake in it is
//! shown there, and the extension works all the same.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use url::Url;

use super::{Extension, Manifest};
use crate::types::{
    EventName, SetupAnswer, SetupHelp, SetupInfo, SetupLink, SetupPart, SetupTry, SetupUntil,
    WorkflowName,
};

/// The most that the file of a link may hold: it goes into an address.
const MAX_LINK_FILE_BYTES: u64 = 4 * 1024;
/// As much as a workflow of a space may hold.
const MAX_WORKFLOW_FILE_BYTES: u64 = 64 * 1024;
/// In the file of a link, the page puts the webhook address here.
const ADDRESS_SLOT: &str = "{{webhook_address}}";

/// `setup` of `extension.yaml`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Setup {
    connect: Vec<Part>,
    answer: Option<Answer>,
    #[serde(default)]
    r#try: Vec<Try>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    title: String,
    text: String,
    /// In place of `text` when Polvo has no public address.
    text_without_address: Option<String>,
    link: Option<Link>,
    #[serde(default)]
    fields: Vec<String>,
    #[serde(default)]
    address_check: bool,
    help: Option<SetupHelp>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    label: String,
    url: String,
    /// The page adds the text of `file` to the address under this name.
    parameter: Option<String>,
    file: Option<String>,
    /// In place of `file` when Polvo has no public address.
    file_without_address: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    workflow: String,
    events: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Try {
    title: String,
    text: String,
    event: String,
    until: SetupUntil,
    #[serde(default)]
    copy: Vec<String>,
    help: Option<SetupHelp>,
}

/// The setup that the extension describes, with the text of the files it names. None when it
/// describes none.
pub fn setup(extension: &Extension) -> Result<Option<SetupInfo>> {
    let Some(yaml) = &extension.manifest.setup else {
        return Ok(None);
    };
    let setup = Setup::deserialize(yaml).context("`setup`")?;
    checked(extension, setup).context("`setup`").map(Some)
}

fn checked(extension: &Extension, setup: Setup) -> Result<SetupInfo> {
    let connect = parts(extension, setup.connect).context("`connect`")?;
    let answer = setup.answer.map(|answer| answer_of(extension, answer));
    let answer = answer.transpose().context("`answer`")?;
    let tries = setup.r#try.into_iter().map(|step| -> Result<SetupTry> {
        let title = words("title", &step.title)?;
        let event = event_of(extension, &step.event)?;
        // Without the workflow nobody answers, and what the page waits for never comes.
        if !answer.as_ref().is_some_and(|on| on.events.contains(&event)) {
            bail!("`{}` is not in `events` of `answer`", step.event);
        }
        let copy = step.copy.iter().map(|text| words("copy", text));
        Ok(SetupTry {
            title,
            text: words("text", &step.text)?,
            event,
            until: step.until,
            copy: copy.collect::<Result<_>>()?,
            help: step.help.map(help_of).transpose()?,
        })
    });
    let tries = tries.collect::<Result<Vec<_>>>().context("`try`")?;
    Ok(SetupInfo {
        connect,
        answer,
        r#try: tries,
    })
}

fn parts(extension: &Extension, parts: Vec<Part>) -> Result<Vec<SetupPart>> {
    let manifest = &extension.manifest;
    let mut asked: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for part in parts {
        let title = words("title", &part.title)?;
        for key in &part.fields {
            let mut fields = manifest.credentials.iter().chain(&manifest.settings);
            if !fields.any(|field| field.key == *key) {
                bail!("`{title}`: `{key}` is not in `credentials` or `settings`");
            }
            if asked.contains(key) {
                bail!("`{title}`: `{key}` is asked for twice");
            }
            asked.push(key.clone());
        }
        if part.fields.is_empty() && !part.address_check {
            bail!("`{title}` needs `fields` or `address_check`: without one it is never done");
        }
        if part.address_check && !has_signing_secret(manifest, &asked) {
            bail!("`{title}`: `address_check` needs the secret of `webhook`, asked for before it");
        }
        let link = part.link.map(|link| link_of(extension, link)).transpose();
        found.push(SetupPart {
            text: words("text", &part.text)?,
            text_without_address: part
                .text_without_address
                .map(|text| words("text_without_address", &text))
                .transpose()?,
            link: link.with_context(|| format!("`{title}`"))?,
            fields: part.fields,
            address_check: part.address_check,
            help: part.help.map(help_of).transpose()?,
            title,
        });
    }
    if found.is_empty() {
        bail!("it has no part");
    }
    let mut needed = manifest.credentials.iter();
    if let Some(missing) =
        needed.find(|field| !manifest.is_optional(field) && !asked.contains(&field.key))
    {
        bail!("no part asks for `{}`", missing.key);
    }
    Ok(found)
}

fn has_signing_secret(manifest: &Manifest, asked: &[String]) -> bool {
    let webhook = manifest.webhook.as_ref();
    webhook.is_some_and(|webhook| asked.contains(&webhook.secret))
}

fn link_of(extension: &Extension, link: Link) -> Result<SetupLink> {
    let url = Url::parse(&link.url).map_err(|err| anyhow!("`{}`: {err}", link.url))?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        bail!("`{}` must start with https:// and hold no login", link.url);
    }
    let read = |file: Option<&String>| {
        file.map(|file| read_file(&extension.dir, file, MAX_LINK_FILE_BYTES))
            .transpose()
    };
    let content = read(link.file.as_ref())?;
    let content_without_address = read(link.file_without_address.as_ref())?;
    if content.is_some() != link.parameter.is_some() {
        bail!("`file` and `parameter` need each other");
    }
    if let Some(parameter) = &link.parameter {
        let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        if parameter.is_empty() || !parameter.bytes().all(plain) {
            bail!("`parameter`: use letters, digits, - and _");
        }
    }
    let has_slot = |text: &Option<String>| text.as_ref().is_some_and(|t| t.contains(ADDRESS_SLOT));
    if has_slot(&content) != content_without_address.is_some() {
        bail!("`file_without_address` is needed when `file` has {ADDRESS_SLOT}, and only then");
    }
    if has_slot(&content_without_address) {
        bail!("`file_without_address` must not have {ADDRESS_SLOT}");
    }
    Ok(SetupLink {
        label: words("label", &link.label)?,
        url: link.url,
        parameter: link.parameter,
        content,
        content_without_address,
    })
}

fn answer_of(extension: &Extension, answer: Answer) -> Result<SetupAnswer> {
    let workflow = answer
        .workflow
        .parse::<WorkflowName>()
        .map_err(|err| anyhow!(err))?;
    if answer.events.is_empty() {
        bail!("`events` must name at least one event");
    }
    let events = answer.events.iter().map(|event| event_of(extension, event));
    let events = events.collect::<Result<_>>()?;
    let file = format!("workflows/{workflow}.yaml");
    Ok(SetupAnswer {
        content: read_file(&extension.dir, &file, MAX_WORKFLOW_FILE_BYTES)?,
        workflow,
        events,
    })
}

fn event_of(extension: &Extension, event: &str) -> Result<EventName> {
    if !extension.manifest.events.contains_key(event) {
        bail!("`{event}` is not in `events` of the extension");
    }
    EventName::of(&extension.id, event).map_err(|err| anyhow!(err))
}

fn help_of(help: SetupHelp) -> Result<SetupHelp> {
    Ok(SetupHelp {
        title: help.title.map(|title| words("title", &title)).transpose()?,
        text: words("text", &help.text)?,
    })
}

fn words(key: &str, text: &str) -> Result<String> {
    match text.trim() {
        "" => bail!("`{key}` must not be empty"),
        text => Ok(text.to_string()),
    }
}

/// The text of a file in the extension's folder. The page shows it and can send it to the
/// service, so nothing from outside the folder may come in: no link is followed on the way, not
/// even one that stays inside.
fn read_file(dir: &Path, name: &str, max: u64) -> Result<String> {
    let path = Path::new(name);
    let inside = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if name.is_empty() || !inside {
        bail!("`{name}` is not a path inside the extension's folder");
    }
    let mut file = dir.to_path_buf();
    let mut is_file = false;
    for part in path.components() {
        file.push(part);
        let meta =
            std::fs::symlink_metadata(&file).with_context(|| format!("`{name}` cannot be read"))?;
        if meta.is_symlink() {
            bail!("`{name}` is behind a link, and Polvo follows none");
        }
        is_file = meta.is_file();
    }
    if !is_file {
        bail!("`{name}` is not a file");
    }
    let mut bytes = Vec::new();
    File::open(&file)
        .and_then(|file| file.take(max + 1).read_to_end(&mut bytes))
        .with_context(|| format!("`{name}` cannot be read"))?;
    if bytes.len() as u64 > max {
        bail!("`{name}` is larger than {} KiB", max / 1024);
    }
    String::from_utf8(bytes).map_err(|_| anyhow!("`{name}` is not text"))
}

#[cfg(test)]
mod tests {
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
                format!(
                    "{{ {ok}, parameter: text, file: app.yaml, file_without_address: app.yaml }}"
                ),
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
}
