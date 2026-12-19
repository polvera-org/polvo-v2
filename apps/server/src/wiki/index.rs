use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, params};

use crate::types::{
    API_VERSION, WikiIndexSummary, WikiLinksResponse, WikiSearchHit,
    WikiSearchResponse,
};
use crate::wiki::links::{ParsedNote, parse_markdown_note, resolve_links};

/// Single-writer per-space wiki index manager.
/// Keeps mutable indexes strictly outside Git under `<index_root>/<space_id>/fts.sqlite3`.
#[derive(Clone)]
pub struct WikiIndexManager {
    index_root: PathBuf,
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    prefer_qmd: bool,
}

impl WikiIndexManager {
    pub fn new(index_root: PathBuf) -> Self {
        let prefer_qmd = std::env::var("POLVO_WIKI_QMD")
            .ok()
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        Self {
            index_root,
            locks: Arc::new(Mutex::new(HashMap::new())),
            prefer_qmd,
        }
    }

    pub fn with_prefer_qmd(mut self, prefer: bool) -> Self {
        self.prefer_qmd = prefer;
        self
    }

    fn space_lock(&self, space_id: &str) -> Arc<Mutex<()>> {
        let mut map = self.locks.lock().expect("wiki locks poisoned");
        map.entry(space_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    pub fn space_index_dir(&self, space_id: &str) -> PathBuf {
        self.index_root.join(space_id)
    }

    fn fts_db_path(&self, space_id: &str) -> PathBuf {
        self.space_index_dir(space_id).join("fts.sqlite3")
    }

    /// Rebuild the per-space FTS5 index from canonical `wiki/*.md` files.
    pub fn reindex_space(&self, space_id: &str, wiki_dir: &Path) -> Result<WikiIndexSummary> {
        let lock = self.space_lock(space_id);
        let _guard = lock.lock().expect("wiki space lock poisoned");

        let notes = collect_wiki_notes(wiki_dir)?;
        let dir = self.space_index_dir(space_id);
        std::fs::create_dir_all(&dir)?;

        let db_path = self.fts_db_path(space_id);
        let conn = Connection::open(&db_path)
            .with_context(|| format!("failed to open wiki FTS index {}", db_path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                 path UNINDEXED,
                 title,
                 headings,
                 body,
                 tokenize = 'porter unicode61'
             );",
        )?;

        let tx = conn.unchecked_transaction()?;
        tx.execute("DELETE FROM notes_fts", [])?;
        for note in &notes {
            let headings_str = note.headings.join(" | ");
            tx.execute(
                "INSERT INTO notes_fts (path, title, headings, body) VALUES (?1, ?2, ?3, ?4)",
                params![format!("wiki/{}", note.path), note.title, headings_str, note.body],
            )?;
        }
        tx.commit()?;

        let backend = if self.prefer_qmd && try_qmd_available() {
            "qmd".to_string()
        } else {
            "sqlite_fts".to_string()
        };

        Ok(WikiIndexSummary {
            backend,
            status: "ready".to_string(),
            note_count: notes.len(),
            last_indexed_at: Some(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
            last_error: None,
        })
    }

    /// Search a space's wiki using offline BM25 FTS5 (or optional `qmd` in Docker when enabled).
    /// Automatically rebuilds a missing index from canonical Markdown files.
    pub fn search(
        &self,
        space_id: &str,
        wiki_dir: &Path,
        query: &str,
        limit: usize,
    ) -> Result<WikiSearchResponse> {
        let trimmed = query.trim();
        let limit = limit.clamp(1, 50);

        if trimmed.is_empty() {
            return Ok(WikiSearchResponse {
                v: API_VERSION,
                space_id: space_id.to_string(),
                query: String::new(),
                backend: "sqlite_fts".to_string(),
                status: "ready".to_string(),
                hits: Vec::new(),
            });
        }

        // Optional qmd container path when explicitly enabled
        if self.prefer_qmd {
            if let Ok(Some(hits)) = try_qmd_search(wiki_dir, &self.space_index_dir(space_id), trimmed, limit) {
                return Ok(WikiSearchResponse {
                    v: API_VERSION,
                    space_id: space_id.to_string(),
                    query: trimmed.to_string(),
                    backend: "qmd".to_string(),
                    status: "ready".to_string(),
                    hits,
                });
            }
        }

        let db_path = self.fts_db_path(space_id);
        if !db_path.is_file() {
            let _ = self.reindex_space(space_id, wiki_dir)?;
        }

        let lock = self.space_lock(space_id);
        let _guard = lock.lock().expect("wiki space lock poisoned");

        let conn = Connection::open(&db_path)?;
        let fts_query = sanitize_fts_query(trimmed);

        let mut hits = Vec::new();
        if !fts_query.is_empty() {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT path, title, headings, body, bm25(notes_fts) AS rank
                 FROM notes_fts
                 WHERE notes_fts MATCH ?1
                 ORDER BY rank ASC
                 LIMIT ?2",
            ) {
                if let Ok(rows) = stmt.query_map(params![fts_query, limit as i64], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, f64>(4)?,
                    ))
                }) {
                    for row in rows.flatten() {
                        let (path, title, _headings, body, rank) = row;
                        let (heading, snippet) = extract_best_snippet(&body, trimmed);
                        // Convert negative BM25 rank to positive 0..1 score
                        let score = (1.0 / (1.0 + (-rank).max(0.0).recip().min(10.0)))
                            .clamp(0.05, 0.99);
                        hits.push(WikiSearchHit {
                            path,
                            title,
                            heading,
                            score,
                            snippet,
                        });
                    }
                }
            }
        }

        // Fallback to title/path/body substring match if FTS5 returned nothing
        if hits.is_empty() {
            let notes = collect_wiki_notes(wiki_dir)?;
            let needle = trimmed.to_lowercase();
            for note in notes {
                if note.title.to_lowercase().contains(&needle)
                    || note.path.to_lowercase().contains(&needle)
                    || note.body.to_lowercase().contains(&needle)
                {
                    let (heading, snippet) = extract_best_snippet(&note.body, trimmed);
                    hits.push(WikiSearchHit {
                        path: format!("wiki/{}", note.path),
                        title: note.title,
                        heading,
                        score: 0.5,
                        snippet,
                    });
                    if hits.len() >= limit {
                        break;
                    }
                }
            }
        }

        Ok(WikiSearchResponse {
            v: API_VERSION,
            space_id: space_id.to_string(),
            query: trimmed.to_string(),
            backend: "sqlite_fts".to_string(),
            status: "ready".to_string(),
            hits,
        })
    }

    /// Compute outgoing links, backlinks, unresolved links, and related notes for a wiki note.
    pub fn get_links(
        &self,
        space_id: &str,
        wiki_dir: &Path,
        rel_path: &str,
    ) -> Result<WikiLinksResponse> {
        let clean_rel = rel_path.trim_start_matches("wiki/");
        let full_target = format!("wiki/{clean_rel}");

        let notes = collect_wiki_notes(wiki_dir)?;
        let all_links = resolve_links(&notes);

        let mut outgoing = Vec::new();
        let mut unresolved = Vec::new();
        let mut backlinks = Vec::new();

        for link in &all_links {
            if link.source_path == full_target {
                if link.status == "resolved" {
                    outgoing.push(link.clone());
                } else {
                    unresolved.push(link.clone());
                }
            }
            if link.resolved_path.as_deref() == Some(full_target.as_str())
                && link.source_path != full_target
            {
                backlinks.push(link.clone());
            }
        }

        // Related notes: notes sharing outgoing targets or backlinks with this note
        let mut neighbor_set: HashSet<String> = HashSet::new();
        for l in &outgoing {
            if let Some(rp) = &l.resolved_path {
                neighbor_set.insert(rp.clone());
            }
        }
        for l in &backlinks {
            neighbor_set.insert(l.source_path.clone());
        }
        let mut related_set: HashSet<String> = HashSet::new();
        for l in &all_links {
            if let Some(rp) = &l.resolved_path {
                if neighbor_set.contains(&l.source_path) && rp != &full_target && !neighbor_set.contains(rp) {
                    related_set.insert(rp.clone());
                }
                if neighbor_set.contains(rp) && l.source_path != full_target && !neighbor_set.contains(&l.source_path) {
                    related_set.insert(l.source_path.clone());
                }
            }
        }
        let mut related: Vec<String> = related_set.into_iter().collect();
        related.sort();

        Ok(WikiLinksResponse {
            v: API_VERSION,
            space_id: space_id.to_string(),
            path: full_target,
            outgoing,
            backlinks,
            unresolved,
            related,
        })
    }
}

pub fn collect_wiki_notes(wiki_dir: &Path) -> Result<Vec<ParsedNote>> {
    if !wiki_dir.is_dir() {
        return Ok(Vec::new());
    }
    let canon_base = std::fs::canonicalize(wiki_dir)?;
    let mut notes = Vec::new();
    walk_wiki(&canon_base, &canon_base, &mut notes)?;
    notes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(notes)
}

fn walk_wiki(canon_base: &Path, dir: &Path, out: &mut Vec<ParsedNote>) -> Result<()> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();

    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Ok(canon) = std::fs::canonicalize(&path) else {
            continue;
        };
        if !canon.starts_with(canon_base) {
            continue;
        }
        if canon.is_dir() {
            walk_wiki(canon_base, &canon, out)?;
        } else if canon.is_file()
            && matches!(canon.extension().and_then(|e| e.to_str()), Some("md" | "markdown"))
        {
            let rel = canon
                .strip_prefix(canon_base)
                .unwrap_or(&canon)
                .to_string_lossy()
                .replace('\\', "/");
            if let Ok(text) = std::fs::read_to_string(&canon) {
                out.push(parse_markdown_note(&rel, &text));
            }
        }
    }
    Ok(())
}

/// Build a compact wiki map for agent launch prompts (never injects the entire wiki).
pub fn compact_wiki_map(wiki_dir: &Path, max_notes: usize) -> Result<String> {
    let notes = collect_wiki_notes(wiki_dir)?;
    if notes.is_empty() {
        return Ok("Wiki is currently empty.".to_string());
    }
    let mut lines = vec!["Shared wiki map (use wiki_search / wiki_read for full passages):".to_string()];
    for note in notes.iter().take(max_notes) {
        lines.push(format!("- wiki/{} — {}", note.path, note.title));
    }
    if notes.len() > max_notes {
        lines.push(format!("... and {} more notes", notes.len() - max_notes));
    }
    Ok(lines.join("\n"))
}

fn sanitize_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect();
    tokens.join(" ")
}

fn extract_best_snippet(body: &str, query: &str) -> (Option<String>, String) {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    let mut current_heading: Option<String> = None;
    let mut best_heading: Option<String> = None;
    let mut best_line: Option<String> = None;
    let mut best_hits = 0usize;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|&c| c == '#').count();
            if hashes <= 6 && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                current_heading = Some(trimmed[hashes + 1..].trim().to_string());
            }
        }
        let lower = trimmed.to_lowercase();
        let hits = terms.iter().filter(|t| lower.contains(t.as_str())).count();
        if hits > best_hits {
            best_hits = hits;
            best_heading = current_heading.clone();
            best_line = Some(trimmed.to_string());
        }
    }

    let snippet = best_line
        .or_else(|| {
            body.lines()
                .map(str::trim)
                .find(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_string)
        })
        .unwrap_or_default();
    let snippet = if snippet.chars().count() > 220 {
        format!("{}...", snippet.chars().take(217).collect::<String>())
    } else {
        snippet
    };
    (best_heading, snippet)
}

fn try_qmd_available() -> bool {
    Command::new("docker")
        .args(["image", "inspect", "polvo-probe/qmd:test"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn try_qmd_search(
    wiki_dir: &Path,
    index_dir: &Path,
    query: &str,
    limit: usize,
) -> Result<Option<Vec<WikiSearchHit>>> {
    if !try_qmd_available() {
        return Ok(None);
    }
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
            "polvo-probe/qmd:test",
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

    let parsed: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap_or_default();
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
    Ok(Some(hits))
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
