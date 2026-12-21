//! qmd, the semantic wiki search. Each space gets one `qmd mcp` in a container with no network,
//! spoken to over its stdin and stdout. Only `WikiIndexManager` uses this.

mod mcp;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::json;

use self::mcp::Conn;
use crate::types::{API_VERSION, SpaceId, WikiSearchHit, WikiSearchSetup, WikiSearchState};

/// qmd 2.9.0 with its embedding model. The tag changes when `images/qmd/Dockerfile` does.
pub const QMD_IMAGE: &str = "polvo/qmd:2.9.0-embed";
const DOCKERFILE: &str = include_str!("../../../../../images/qmd/Dockerfile");
/// Measured on the built image: what Docker downloads, and what the image takes on disk.
const DOWNLOAD_BYTES: u64 = 470_000_000;
const DISK_BYTES: u64 = 1_300_000_000;
const START_TIMEOUT: Duration = Duration::from_secs(120);
/// How long the first search in a space waits for its qmd. A warm start takes 0.6 s.
const FIRST_SEARCH_WAIT: Duration = Duration::from_secs(2);
/// How long a qmd that failed waits before the next search starts it again.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// Adds new and changed notes to the index, then embeds the notes that have no vectors.
const UPDATE: &str = "qmd update && qmd embed";

#[derive(Clone)]
pub struct Qmd {
    inner: Arc<Inner>,
}

struct Inner {
    index_root: PathBuf,
    install: Mutex<Install>,
    spaces: Mutex<HashMap<SpaceId, Slot>>,
}

enum Install {
    Idle,
    Running(String),
    Failed(String),
}

enum Slot {
    Starting,
    Ready(Arc<Server>),
    Failed(Instant),
}

struct Server {
    name: String,
    conn: Mutex<Conn>,
    /// (an update runs, another one is wanted after it)
    updates: Mutex<(bool, bool)>,
}

impl Qmd {
    pub fn new(index_root: PathBuf) -> Self {
        Self {
            inner: Arc::new(Inner {
                index_root,
                install: Mutex::new(Install::Idle),
                spaces: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// The file that says this Polvo has qmd. The image alone does not: another Polvo on the
    /// machine may have built it.
    fn marker(&self) -> PathBuf {
        self.inner.index_root.join("qmd-image")
    }

    fn installed(&self) -> bool {
        std::fs::read_to_string(self.marker()).is_ok_and(|tag| tag.trim() == QMD_IMAGE)
    }

    pub fn setup(&self) -> WikiSearchSetup {
        let install = self.inner.install.lock().expect("qmd install poisoned");
        let (state, step, error) = match &*install {
            Install::Running(step) => (WikiSearchState::Installing, Some(step.clone()), None),
            _ if self.installed() => (WikiSearchState::Ready, None, None),
            Install::Failed(err) => (WikiSearchState::Failed, None, Some(err.clone())),
            Install::Idle => (WikiSearchState::NotInstalled, None, None),
        };
        WikiSearchSetup {
            v: API_VERSION,
            state,
            step,
            error,
            download_bytes: DOWNLOAD_BYTES,
            disk_bytes: DISK_BYTES,
        }
    }

    /// Build the image in the background, unless it is built or being built.
    pub fn install(&self) {
        {
            let mut install = self.inner.install.lock().expect("qmd install poisoned");
            if matches!(*install, Install::Running(_)) || self.installed() {
                return;
            }
            *install = Install::Running("Starting".to_string());
        }
        let this = self.clone();
        std::thread::spawn(move || {
            let result = this.build();
            let mut install = this.inner.install.lock().expect("qmd install poisoned");
            *install = match result {
                Ok(()) => Install::Idle,
                Err(err) => {
                    tracing::warn!(error = %err, "qmd install failed");
                    Install::Failed(err.to_string())
                }
            };
        });
    }

    fn build(&self) -> Result<()> {
        let mut child = docker()
            .args(["build", "--progress=plain", "-t", QMD_IMAGE, "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("Docker is not available")?;
        child
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(DOCKERFILE.as_bytes())?;
        let mut tail = Vec::new();
        // BuildKit runs steps in parallel and repeats their lines: show only a later step.
        let mut shown = 0;
        for line in BufReader::new(child.stderr.take().expect("piped stderr")).lines() {
            let line = line?;
            if let Some((number, step)) = build_step(&line)
                && number > shown
            {
                shown = number;
                *self.inner.install.lock().expect("qmd install poisoned") = Install::Running(step);
            }
            tail.push(line);
            if tail.len() > 5 {
                tail.remove(0);
            }
        }
        if !child.wait()?.success() {
            bail!("docker build failed: {}", tail.join("\n"));
        }
        std::fs::create_dir_all(&self.inner.index_root)?;
        std::fs::write(self.marker(), QMD_IMAGE)?;
        Ok(())
    }

    /// Search with qmd, or say why it cannot answer now.
    pub fn search(
        &self,
        space_id: &SpaceId,
        wiki_dir: &Path,
        query: &str,
        limit: usize,
    ) -> Result<Vec<WikiSearchHit>, WikiSearchState> {
        let server = self.server(space_id, wiki_dir)?;
        let answer = server
            .conn
            .lock()
            .expect("qmd conn poisoned")
            .query(query, limit);
        answer.map_err(|err| {
            tracing::warn!(space_id = %space_id, error = %err.message, "qmd search failed");
            if err.stopped {
                self.stop(space_id, &server);
                WikiSearchState::Failed
            } else {
                WikiSearchState::Ready
            }
        })
    }

    /// Bring qmd's index of a space up to date with its notes. A qmd that is not running is
    /// not started: the first search starts it, and it updates its index when it starts.
    pub fn refresh(&self, space_id: &SpaceId) {
        let spaces = self.inner.spaces.lock().expect("qmd spaces poisoned");
        if let Some(Slot::Ready(server)) = spaces.get(space_id) {
            update(server.clone());
        }
    }

    /// The running qmd of a space. When there is none, starts it and waits a little for it.
    fn server(&self, space_id: &SpaceId, wiki_dir: &Path) -> Result<Arc<Server>, WikiSearchState> {
        match self.setup().state {
            WikiSearchState::Ready => {}
            state => return Err(state),
        }
        let mut spaces = self.inner.spaces.lock().expect("qmd spaces poisoned");
        match spaces.get(space_id) {
            Some(Slot::Ready(server)) => return Ok(server.clone()),
            Some(Slot::Starting) => return Err(WikiSearchState::Starting),
            Some(Slot::Failed(at)) if at.elapsed() < RETRY_AFTER => {
                return Err(WikiSearchState::Failed);
            }
            _ => {}
        }
        spaces.insert(space_id.clone(), Slot::Starting);
        drop(spaces);
        let (started, start_done) = channel();
        let (this, id, wiki_dir) = (self.clone(), space_id.clone(), wiki_dir.to_path_buf());
        std::thread::spawn(move || {
            let index_dir = this.inner.index_root.join(id.as_str()).join("qmd");
            let slot = match Server::start(&id, &wiki_dir, &index_dir) {
                Ok(server) => {
                    let server = Arc::new(server);
                    update(server.clone());
                    Slot::Ready(server)
                }
                Err(err) => {
                    tracing::warn!(space_id = %id, error = %err, "qmd did not start");
                    Slot::Failed(Instant::now())
                }
            };
            let mut spaces = this.inner.spaces.lock().expect("qmd spaces poisoned");
            spaces.insert(id, slot);
            let _ = started.send(());
        });
        // A qmd that starts quickly answers this search too, rather than full-text search.
        let _ = start_done.recv_timeout(FIRST_SEARCH_WAIT);
        match self
            .inner
            .spaces
            .lock()
            .expect("qmd spaces poisoned")
            .get(space_id)
        {
            Some(Slot::Ready(server)) => Ok(server.clone()),
            Some(Slot::Failed(_)) => Err(WikiSearchState::Failed),
            _ => Err(WikiSearchState::Starting),
        }
    }

    fn stop(&self, space_id: &SpaceId, server: &Arc<Server>) {
        let mut spaces = self.inner.spaces.lock().expect("qmd spaces poisoned");
        if matches!(spaces.get(space_id), Some(Slot::Ready(s)) if Arc::ptr_eq(s, server)) {
            spaces.insert(space_id.clone(), Slot::Failed(Instant::now()));
        }
        drop(spaces);
        server.kill();
    }
}

impl Server {
    fn start(space_id: &SpaceId, wiki_dir: &Path, index_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(index_dir)?;
        let wiki_dir = std::fs::canonicalize(wiki_dir)?;
        let index_dir = std::fs::canonicalize(index_dir)?;
        // Files qmd writes belong to the user who runs Polvo, also on Linux.
        let owner = std::fs::metadata(&index_dir)?;
        // Two Polvos on one machine may have spaces with the same id, never the same index.
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&index_dir, &mut hasher);
        let name = format!(
            "polvo-qmd-{space_id}-{:08x}",
            std::hash::Hasher::finish(&hasher) as u32
        );
        // A container left by this Polvo, if it was killed, has the same name.
        let _ = docker().args(["rm", "-f", &name]).output();
        let mut child = docker()
            .args([
                "run",
                "-i",
                "--rm",
                "--pull=never",
                "--network=none",
                "--name",
                &name,
            ])
            .arg(format!("--user={}:{}", owner.uid(), owner.gid()))
            .args(["-e", "HOME=/index", "-e", "INDEX_PATH=/index/index.sqlite"])
            .args(["-e", "QMD_CONFIG_DIR=/index", "-v"])
            .arg(format!("{}:/wiki:ro", wiki_dir.display()))
            .arg("-v")
            .arg(format!("{}:/index", index_dir.display()))
            .args([QMD_IMAGE, "sh", "-c"])
            // The first start indexes the notes; later ones keep the index and update it.
            // The mask is qmd's `**/*.md` plus `.markdown`, the notes that full-text search reads.
            .arg(
                "qmd collection add /wiki --name wiki --mask '**/*.{md,markdown}' >/dev/null 2>&1; \
                 exec qmd mcp",
            )
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Docker is not available")?;
        let stdin = child.stdin.take().expect("piped stdin");
        let (tx, lines) = channel();
        let stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let stderr = BufReader::new(child.stderr.take().expect("piped stderr"));
        std::thread::spawn(move || {
            for line in stderr.lines().map_while(Result::ok) {
                tracing::debug!(target: "qmd", "{line}");
            }
        });
        let mut conn = Conn {
            child,
            stdin,
            lines,
            next_id: 0,
        };
        let ready = conn.call("status", json!({}), START_TIMEOUT);
        let server = Self {
            name,
            conn: Mutex::new(conn),
            updates: Mutex::new((false, false)),
        };
        match ready {
            Ok(_) => Ok(server),
            Err(err) => {
                server.kill();
                Err(anyhow!(err.message))
            }
        }
    }

    fn kill(&self) {
        let _ = docker().args(["rm", "-f", &self.name]).output();
        let mut conn = self.conn.lock().expect("qmd conn poisoned");
        let _ = conn.child.kill();
        let _ = conn.child.wait();
    }
}

/// Run one update now, or one more after the running one.
fn update(server: Arc<Server>) {
    {
        let mut updates = server.updates.lock().expect("qmd updates poisoned");
        if updates.0 {
            updates.1 = true;
            return;
        }
        *updates = (true, false);
    }
    std::thread::spawn(move || {
        loop {
            let out = docker()
                .args(["exec", &server.name, "sh", "-c", UPDATE])
                .output();
            if !out.as_ref().is_ok_and(|out| out.status.success()) {
                tracing::warn!(container = %server.name, ?out, "qmd update failed");
            }
            let mut updates = server.updates.lock().expect("qmd updates poisoned");
            if !updates.1 {
                updates.0 = false;
                return;
            }
            updates.1 = false;
        }
    });
}

fn docker() -> Command {
    Command::new("docker")
}

/// `#8 [3/3] RUN npm install …` becomes step 3, "Step 3 of 3: installing qmd".
fn build_step(line: &str) -> Option<(u32, String)> {
    let (_, rest) = line.split_once(" [")?;
    let (count, instruction) = rest.split_once("] ")?;
    let (done, total) = count.split_once('/')?;
    let what = match instruction.split_whitespace().next()? {
        "FROM" => "downloading Node.js",
        "RUN" => "installing qmd",
        "ADD" => "downloading the search model",
        _ => return None,
    };
    Some((
        done.parse().ok()?,
        format!("Step {done} of {total}: {what}"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_steps_name_what_they_do() {
        let line = "#8 [3/3] RUN npm install -g @tobilu/qmd@2.9.0";
        assert_eq!(
            build_step(line),
            Some((3, "Step 3 of 3: installing qmd".to_string()))
        );
        assert_eq!(build_step("#9 exporting to image"), None);
    }
}
