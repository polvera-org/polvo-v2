use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::types::{AgentDetail, AgentId, DiagnosticItem, ModelFallback};

pub const SPACE_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_SPACE_MODEL: &str = "subq-savant-latest";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpaceYaml {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub main_agent: AgentId,
    #[serde(default = "default_model")]
    pub default_model: String,
    /// Whether the sandboxes of this space reach the network.
    #[serde(default = "default_true")]
    pub network: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_model() -> String {
    DEFAULT_SPACE_MODEL.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AgentYaml {
    pub id: AgentId,
    pub name: String,
    #[serde(default = "default_role")]
    pub role: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_true")]
    pub use_default_model: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_alias: Option<String>,
    #[serde(default = "default_harness")]
    pub harness: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallbacks: Vec<ModelFallback>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub delegates: Vec<AgentId>,
    #[serde(default)]
    pub credential_aliases: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

fn default_role() -> String {
    "Specialist".to_string()
}

fn default_color() -> String {
    "#48cae4".to_string()
}

fn default_true() -> bool {
    true
}

fn default_harness() -> String {
    "crab".to_string()
}

pub fn normalize_harness(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude-code" | "claude_code" => "claude".to_string(),
        "antigravity" | "agy" | "google" => "antigravity".to_string(),
        _ => "crab".to_string(),
    }
}

pub fn cap_fallbacks(fallbacks: Vec<ModelFallback>) -> Vec<ModelFallback> {
    fallbacks
        .into_iter()
        .filter(|item| !item.model.trim().is_empty())
        .take(2)
        .map(|mut item| {
            item.model = item.model.trim().to_string();
            item.harness = normalize_harness(&item.harness);
            item
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectYaml {
    pub id: String,
    pub alias: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_url: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone)]
pub struct BootstrapResult {
    pub space_yaml: SpaceYaml,
    pub initial_commit: String,
}

#[derive(Debug, Clone)]
pub struct LoadedSpace {
    pub space_yaml: SpaceYaml,
    pub agents: Vec<AgentDetail>,
    pub projects: Vec<ProjectYaml>,
    pub repairs: Vec<String>,
    pub diagnostics: Vec<DiagnosticItem>,
}

impl LoadedSpace {
    /// Why a file of the space could not be read, if it could not.
    pub fn error_in(&self, file: &str) -> Option<&str> {
        let mut found = self.diagnostics.iter();
        let error = found.find(|item| item.severity == "error" && item.file == file);
        error.map(|item| item.message.as_str())
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// The id that a name gives. A name without one gets a random id.
pub fn slugify_id(input: &str) -> String {
    slug_of(input).unwrap_or_else(|| format!("item-{}", &Uuid::new_v4().simple().to_string()[..6]))
}

/// The id that the name of an agent gives: an accented letter counts as the letter, so "José" is
/// `jose`. Versions before this left the letter out, as [`slug_of`] does.
pub fn agent_slug_of(name: &str) -> Option<String> {
    slug_of(&without_accents(name))
}

pub fn without_accents(text: &str) -> String {
    let plain = |c: char| match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ğ' => 'g',
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'ı' => 'i',
        'ł' => 'l',
        'ñ' | 'ń' | 'ň' => 'n',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => 'o',
        'ř' => 'r',
        'ś' | 'š' | 'ş' => 's',
        'ť' | 'ț' => 't',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ů' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    };
    let text = text.replace(['æ', 'Æ'], "ae").replace(['ß', 'ẞ'], "ss");
    text.chars().map(plain).collect()
}

/// None for a name without a letter or digit of ASCII.
pub fn slug_of(input: &str) -> Option<String> {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let slug = out.trim_matches('-');
    (!slug.is_empty()).then(|| slug.to_string())
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp_name = format!(".{file_name}.{}.tmp", Uuid::new_v4().simple());
    let tmp_path = path.with_file_name(tmp_name);
    std::fs::write(&tmp_path, bytes)?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}
