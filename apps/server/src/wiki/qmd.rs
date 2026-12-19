use std::path::Path;
use std::process::Command;

use anyhow::Result;

use crate::types::WikiSearchHit;

pub const PRODUCT_QMD_IMAGE: &str = "polvo/qmd:2.9.0";
pub const PROBE_QMD_IMAGE: &str = "polvo-probe/qmd:test";

pub fn qmd_image() -> Option<&'static str> {
    if image_present(PRODUCT_QMD_IMAGE) {
        Some(PRODUCT_QMD_IMAGE)
    } else if image_present(PROBE_QMD_IMAGE) {
        Some(PROBE_QMD_IMAGE)
    } else {
        None
    }
}

pub fn try_qmd_available() -> bool {
    qmd_image().is_some()
}

pub fn try_qmd_search(
    wiki_dir: &Path,
    index_dir: &Path,
    query: &str,
    limit: usize,
) -> Result<Option<Vec<WikiSearchHit>>> {
    let Some(image) = qmd_image() else {
        return Ok(None);
    };
    std::fs::create_dir_all(index_dir)?;
    let canon_wiki = std::fs::canonicalize(wiki_dir)?;
    let canon_idx = std::fs::canonicalize(index_dir)?;

    let out = Command::new("docker")
        .args([
            "run",
            "--rm",
            "--network=none",
            "-v",
            &format!("{}:/wiki:ro", canon_wiki.display()),
            "-v",
            &format!("{}:/home/sandcrab/.cache/qmd:rw", canon_idx.display()),
            image,
            "sh",
            "-lc",
            &format!(
                "qmd collection add /wiki --name wiki >/dev/null 2>&1 || qmd update >/dev/null 2>&1; qmd search {} --format json --full-path -n {}",
                shell_quote(query),
                limit
            ),
        ])
        .output()?;

    if !out.status.success() {
        return Ok(None);
    }

    Ok(Some(parse_qmd_hits(&out.stdout)))
}

fn image_present(image: &str) -> bool {
    Command::new("docker")
        .args(["image", "inspect", image])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn parse_qmd_hits(stdout: &[u8]) -> Vec<WikiSearchHit> {
    let parsed: Vec<serde_json::Value> = serde_json::from_slice(stdout).unwrap_or_default();
    let mut hits = Vec::new();
    for item in parsed {
        let file = item
            .get("file")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_start_matches("/wiki/");
        if file.is_empty() {
            continue;
        }
        hits.push(WikiSearchHit {
            path: format!("wiki/{file}"),
            title: item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(file)
                .to_string(),
            heading: None,
            score: item.get("score").and_then(|v| v.as_f64()).unwrap_or(0.5),
            snippet: item
                .get("snippet")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }
    hits
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
