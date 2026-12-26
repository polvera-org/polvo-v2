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
    let asked: Vec<String> = connect
        .iter()
        .flat_map(|part| part.fields.clone())
        .collect();
    // Without the secret every message is refused, and the page would wait for one.
    if setup.answer.is_some() && !has_signing_secret(&extension.manifest, &asked) {
        bail!("`answer` needs the secret of `webhook`, and no part asks for it");
    }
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
mod tests;
