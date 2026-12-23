use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{Connection, params};

use crate::types::{
    API_VERSION, SpaceId, WikiGraphNote, WikiGraphResponse, WikiIndexSummary, WikiLinksResponse,
    WikiSearchBackend, WikiSearchHit, WikiSearchResponse, WikiSearchState,
};
use crate::wiki::links::{ParsedNote, parse_markdown_note, resolve_links};
use crate::wiki::qmd::Qmd;

/// The path, size and time of each note. A wiki whose notes changed has another one.
type NoteStamps = Vec<(PathBuf, u64, Option<SystemTime>)>;

/// The notes that the index of a space was built from, since Polvo started.
type Indexed = Arc<Mutex<Option<NoteStamps>>>;

/// Wiki search: qmd when this Polvo has it, full-text search otherwise or meanwhile.
/// Indexes live outside Git, under `<index_root>/<space_id>/`: `fts.sqlite3` and `qmd/`.
///
/// One rule keeps them right: a search first compares the notes with those of the last index,
/// and builds it again if they differ. So it does not matter who changed a note, or how.
#[derive(Clone)]
pub struct WikiIndexManager {
    index_root: PathBuf,
    indexed: Arc<Mutex<HashMap<SpaceId, Indexed>>>,
    qmd: Qmd,
}

impl WikiIndexManager {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            index_root: data_dir.join("wiki-index"),
            qmd: Qmd::new(data_dir),
            indexed: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn qmd(&self) -> &Qmd {
        &self.qmd
    }

    /// Also the lock of the index of the space.
    fn indexed(&self, space_id: &SpaceId) -> Indexed {
        let mut map = self.indexed.lock().expect("wiki locks poisoned");
        map.entry(space_id.clone()).or_default().clone()
    }

    fn space_index_dir(&self, space_id: &SpaceId) -> PathBuf {
        self.index_root.join(space_id.as_str())
    }

    fn fts_db_path(&self, space_id: &SpaceId) -> PathBuf {
        self.space_index_dir(space_id).join("fts.sqlite3")
    }

    /// Rebuild the full-text index of a space from its `wiki/*.md` files, and update qmd's.
    pub fn reindex_space(&self, space_id: &SpaceId, wiki_dir: &Path) -> Result<WikiIndexSummary> {
        let indexed = self.indexed(space_id);
        let mut indexed = indexed.lock().expect("wiki space lock poisoned");
        self.index(space_id, wiki_dir, &mut indexed)
    }

    /// Builds the index again if a note was added, changed or removed since the last time, or
    /// if the index is gone.
    fn index_changed_notes(&self, space_id: &SpaceId, wiki_dir: &Path) -> Result<()> {
        let indexed = self.indexed(space_id);
        let mut indexed = indexed.lock().expect("wiki space lock poisoned");
        let lost = !self.fts_db_path(space_id).is_file();
        if lost || indexed.as_ref() != Some(&note_stamps(wiki_dir)?) {
            self.index(space_id, wiki_dir, &mut indexed)?;
        }
        Ok(())
    }

    fn index(
        &self,
        space_id: &SpaceId,
        wiki_dir: &Path,
        indexed: &mut Option<NoteStamps>,
    ) -> Result<WikiIndexSummary> {
        // Taken before the notes are read: a note that changes meanwhile is indexed again.
        let stamps = note_stamps(wiki_dir)?;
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
                params![
                    format!("wiki/{}", note.path),
                    note.title,
                    headings_str,
                    note.body
                ],
            )?;
        }
        tx.commit()?;
        self.qmd.refresh(space_id);
        *indexed = Some(stamps);

        Ok(WikiIndexSummary {
            status: "ready".to_string(),
            note_count: notes.len(),
            last_indexed_at: Some(Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
            last_error: None,
        })
    }

    /// Search a space's wiki with qmd, or with full-text search when qmd cannot answer.
    /// The index is first brought up to date with the Markdown files.
    pub fn search(
        &self,
        space_id: &SpaceId,
        wiki_dir: &Path,
        query: &str,
        limit: usize,
    ) -> Result<WikiSearchResponse> {
        let trimmed = query.trim();
        let limit = limit.clamp(1, 50);

        if trimmed.is_empty() {
            return Ok(WikiSearchResponse {
                v: API_VERSION,
                space_id: space_id.clone(),
                query: String::new(),
                backend: WikiSearchBackend::SqliteFts,
                status: self.qmd.setup().state,
                hits: Vec::new(),
            });
        }

        self.index_changed_notes(space_id, wiki_dir)?;
        let status = match self.qmd.search(space_id, wiki_dir, trimmed, limit) {
            Ok(hits) => {
                return Ok(WikiSearchResponse {
                    v: API_VERSION,
                    space_id: space_id.clone(),
                    query: trimmed.to_string(),
                    backend: WikiSearchBackend::Qmd,
                    status: WikiSearchState::Ready,
                    hits,
                });
            }
            Err(status) => status,
        };

        let indexed = self.indexed(space_id);
        let _guard = indexed.lock().expect("wiki space lock poisoned");

        let conn = Connection::open(self.fts_db_path(space_id))?;
        let fts_query = sanitize_fts_query(trimmed);

        let mut hits = Vec::new();
        if !fts_query.is_empty()
            && let Ok(mut stmt) = conn.prepare(
                "SELECT path, title, headings, body, bm25(notes_fts) AS rank
                 FROM notes_fts
                 WHERE notes_fts MATCH ?1
                 ORDER BY rank ASC
                 LIMIT ?2",
            )
            && let Ok(rows) = stmt.query_map(params![fts_query, limit as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, f64>(4)?,
                ))
            })
        {
            for row in rows.flatten() {
                let (path, title, _headings, body, rank) = row;
                let (heading, snippet) = extract_best_snippet(&body, trimmed);
                // Convert negative BM25 rank to positive 0..1 score
                let score = (1.0 / (1.0 + (-rank).max(0.0).recip().min(10.0))).clamp(0.05, 0.99);
                hits.push(WikiSearchHit {
                    path,
                    title,
                    heading,
                    score,
                    snippet,
                });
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
            space_id: space_id.clone(),
            query: trimmed.to_string(),
            backend: WikiSearchBackend::SqliteFts,
            status,
            hits,
        })
    }

    /// Compute outgoing links, backlinks, unresolved links, and related notes for a wiki note.
    pub fn get_links(
        &self,
        space_id: &SpaceId,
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
                if neighbor_set.contains(&l.source_path)
                    && rp != &full_target
                    && !neighbor_set.contains(rp)
                {
                    related_set.insert(rp.clone());
                }
                if neighbor_set.contains(rp)
                    && l.source_path != full_target
                    && !neighbor_set.contains(&l.source_path)
                {
                    related_set.insert(l.source_path.clone());
                }
            }
        }
        let mut related: Vec<String> = related_set.into_iter().collect();
        related.sort();

        Ok(WikiLinksResponse {
            v: API_VERSION,
            space_id: space_id.clone(),
            path: full_target,
            outgoing,
            backlinks,
            unresolved,
            related,
        })
    }

    /// Every note of a wiki and every link between them.
    pub fn graph(&self, space_id: &SpaceId, wiki_dir: &Path) -> Result<WikiGraphResponse> {
        let notes = collect_wiki_notes(wiki_dir)?;
        let links = resolve_links(&notes);
        Ok(WikiGraphResponse {
            v: API_VERSION,
            space_id: space_id.clone(),
            notes: notes
                .into_iter()
                .map(|note| WikiGraphNote {
                    path: format!("wiki/{}", note.path),
                    title: note.title,
                })
                .collect(),
            links,
        })
    }
}

pub fn collect_wiki_notes(wiki_dir: &Path) -> Result<Vec<ParsedNote>> {
    let mut notes = Vec::new();
    for (path, file) in note_files(wiki_dir)? {
        if let Ok(text) = std::fs::read_to_string(file) {
            notes.push(parse_markdown_note(&path, &text));
        }
    }
    Ok(notes)
}

fn note_stamps(wiki_dir: &Path) -> Result<NoteStamps> {
    let files = note_files(wiki_dir)?.into_iter();
    Ok(files
        .filter_map(|(_, file)| {
            let about = std::fs::metadata(&file).ok()?;
            Some((file, about.len(), about.modified().ok()))
        })
        .collect())
}

/// The notes of a wiki, each with its path in the wiki and its file, in the order of the paths.
fn note_files(wiki_dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    if !wiki_dir.is_dir() {
        return Ok(Vec::new());
    }
    let canon_base = std::fs::canonicalize(wiki_dir)?;
    let mut notes = Vec::new();
    walk_wiki(&canon_base, &canon_base, &mut notes)?;
    notes.sort();
    Ok(notes)
}

fn walk_wiki(canon_base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
    for path in std::fs::read_dir(dir)?.filter_map(|e| e.ok().map(|e| e.path())) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        // A link inside the wiki leads to notes that are found anyway, and could lead in a circle.
        let Ok(kind) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if kind.is_dir() {
            walk_wiki(canon_base, &path, out)?;
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("md" | "markdown")
            )
        {
            let rel = path
                .strip_prefix(canon_base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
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
    let mut lines = vec![
        "Shared wiki map (use wiki_search, or read the files in /workspace/wiki):".to_string(),
    ];
    for note in notes.iter().take(max_notes) {
        lines.push(format!("- wiki/{} — {}", note.path, note.title));
    }
    if notes.len() > max_notes {
        lines.push(format!("... and {} more notes", notes.len() - max_notes));
    }
    Ok(lines.join("\n"))
}

/// Any word of the query may match; BM25 ranks notes that have more of them, and rarer ones, first.
fn sanitize_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect();
    tokens.join(" OR ")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_knows_the_notes_that_changed_without_polvo() {
        let dir = tempfile::tempdir().unwrap();
        let wiki = dir.path().join("wiki");
        std::fs::create_dir_all(&wiki).unwrap();
        let write = |name: &str, text: &str| std::fs::write(wiki.join(name), text).unwrap();
        write("old.md", "# Deploy\n\nDeploy with the zebra script.\n");
        write("keep.md", "# Keep\n\nThe zebra stays here.\n");
        let manager = WikiIndexManager::new(dir.path().join("data"));
        let space = SpaceId::from("s1");
        let found = |query: &str| {
            let answer = manager.search(&space, &wiki, query, 10).unwrap();
            let mut hits: Vec<_> = answer.hits.into_iter().map(|hit| hit.path).collect();
            hits.sort();
            hits
        };
        assert_eq!(found("zebra"), ["wiki/keep.md", "wiki/old.md"]);

        // What a pull, an editor or the shell of an agent does.
        std::fs::remove_file(wiki.join("old.md")).unwrap();
        write(
            "new.md",
            "# New deploy\n\nDeploy with the zebra pipeline.\n",
        );
        write("keep.md", "# Keep\n\nThe giraffe is here now.\n");
        assert_eq!(found("zebra"), ["wiki/new.md"]);
        assert_eq!(found("giraffe"), ["wiki/keep.md"]);
    }

    #[test]
    fn a_search_builds_the_index_only_when_a_note_changed() {
        let dir = tempfile::tempdir().unwrap();
        let wiki = dir.path().join("wiki");
        std::fs::create_dir_all(&wiki).unwrap();
        std::fs::write(wiki.join("a.md"), "# A\n\nzebra\n").unwrap();
        let manager = WikiIndexManager::new(dir.path().join("data"));
        let space = SpaceId::from("s1");
        manager.search(&space, &wiki, "zebra", 10).unwrap();

        // An index that is emptied stays empty while the notes are the same.
        let index = manager.fts_db_path(&space);
        let conn = Connection::open(&index).unwrap();
        conn.execute("DELETE FROM notes_fts", []).unwrap();
        let rows = || -> i64 {
            conn.query_row("SELECT count(*) FROM notes_fts", [], |row| row.get(0))
                .unwrap()
        };
        manager.search(&space, &wiki, "zebra", 10).unwrap();
        assert_eq!(rows(), 0);
        std::fs::write(wiki.join("b.md"), "# B\n").unwrap();
        manager.search(&space, &wiki, "zebra", 10).unwrap();
        assert_eq!(rows(), 2);
    }

    #[test]
    fn graph_has_every_note_and_every_link_with_its_status() {
        let dir = tempfile::tempdir().unwrap();
        let wiki = dir.path().join("wiki");
        std::fs::create_dir_all(wiki.join("product")).unwrap();
        std::fs::write(
            wiki.join("index.md"),
            "# Home\n\nSee [[vision]] and [[pricing]].\n",
        )
        .unwrap();
        std::fs::write(wiki.join("product/vision.md"), "# Vision\n").unwrap();
        std::fs::write(wiki.join("loose.md"), "No title and no links.\n").unwrap();

        let manager = WikiIndexManager::new(dir.path().join("data"));
        let graph = manager.graph(&SpaceId::from("s1"), &wiki).unwrap();

        let notes: Vec<_> = graph
            .notes
            .iter()
            .map(|note| (note.path.as_str(), note.title.as_str()))
            .collect();
        assert_eq!(
            notes,
            [
                ("wiki/index.md", "Home"),
                ("wiki/loose.md", "loose"),
                ("wiki/product/vision.md", "Vision"),
            ]
        );
        let links: Vec<_> = graph
            .links
            .iter()
            .map(|link| (link.status.as_str(), link.resolved_path.as_deref()))
            .collect();
        assert_eq!(
            links,
            [
                ("resolved", Some("wiki/product/vision.md")),
                ("unresolved", None),
            ]
        );
    }
}
