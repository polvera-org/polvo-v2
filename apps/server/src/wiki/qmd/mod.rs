//! qmd, the semantic wiki search. Each space gets one `qmd mcp` in a sandbox with no network,
//! spoken to over its stdin and stdout. Only `WikiIndexManager` uses this.

mod mcp;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use sandcrab_sdk::MountMode;
use serde_json::json;
use tokio::runtime::Handle;

use self::mcp::Conn;
use crate::sandbox::{JobSandbox, SandboxEnvironment};
use crate::types::{API_VERSION, SpaceId, WikiSearchHit, WikiSearchSetup, WikiSearchState};
use crate::vendor::{linux_arch, run_install};

/// Where a sandbox sees the folder of qmd.
const GUEST_QMD: &str = "/opt/qmd";
/// The model is pinned by checksum. qmd pins its direct dependencies; npm resolves the rest, as
/// qmd ships no lockfile. qmd reads code with WebAssembly grammars, so the native builds are
/// skipped; better-sqlite3 then fetches its prebuilt binary. Sandboxes have no GPU.
const INSTALL: &str = r#"
set -euo pipefail
cd /opt/qmd
rm -rf new && mkdir new && cd new
# npm's cache does not fit in /tmp.
export HOME=$PWD/home
echo "Step 1 of 2: installing qmd"
npm install --prefix . --ignore-scripts --no-audit --no-fund @tobilu/qmd@2.9.0 >&2
npm rebuild better-sqlite3 >&2
rm -rf node_modules/@node-llama-cpp/*-cuda* node_modules/@node-llama-cpp/*-vulkan
echo "Step 2 of 2: downloading the search model"
curl -fsSL -o model.gguf https://huggingface.co/ggml-org/embeddinggemma-300M-GGUF/resolve/0f741b5a6585bd53aeb15cd1372c56f2a0f65e12/embeddinggemma-300M-Q8_0.gguf
echo "b5ce9d77a3fc4b3b39ccb5643c36777911cc4eb46a66962eadfa3f5f60490d63  model.gguf" | sha256sum -c - >&2
rm -rf home
cd .. && mv new 2.9.0
"#;
/// Measured on an x64 install: what it downloads, with the GPU parts that npm also gets, and
/// what it takes on disk. An arm64 install downloads less.
const DOWNLOAD_BYTES: u64 = 840_000_000;
const DISK_BYTES: u64 = 610_000_000;
const START_TIMEOUT: Duration = Duration::from_secs(120);
/// How long the first search in a space waits for its qmd. A warm start takes 0.6 s.
const FIRST_SEARCH_WAIT: Duration = Duration::from_secs(2);
/// How long a qmd that failed waits before the next search starts it again.
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// Adds new and changed notes to the index, then embeds the notes that have no vectors.
const UPDATE: &str = "qmd update && qmd embed";
/// The first start indexes the notes; later ones keep the index and update it.
/// The mask is qmd's `**/*.md` plus `.markdown`, the notes that full-text search reads.
const SERVE: &str = "qmd collection add /wiki --name wiki --mask '**/*.{md,markdown}' >/dev/null 2>&1; exec qmd mcp";

#[derive(Clone)]
pub struct Qmd {
    inner: Arc<Inner>,
}

struct Inner {
    data_dir: PathBuf,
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
    sandbox: JobSandbox,
    runtime: Handle,
    conn: Mutex<Conn>,
    updates: Mutex<Updates>,
}

#[derive(Default)]
struct Updates {
    runs: bool,
    /// Another one is wanted after the one that runs.
    again: bool,
    /// Notes changed, and the update that reads them has not ended: full-text search answers.
    behind: bool,
}

impl Qmd {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(Inner {
                data_dir,
                install: Mutex::new(Install::Idle),
                spaces: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// The folder that holds every installed version of qmd.
    fn root(&self) -> PathBuf {
        self.inner
            .data_dir
            .join("vendors")
            .join(format!("qmd-linux-{}", linux_arch()))
    }

    fn installed(&self) -> bool {
        self.root().join("2.9.0").is_dir()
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

    /// Install qmd in the background, unless it is installed or being installed.
    pub fn install(&self) {
        {
            let mut install = self.inner.install.lock().expect("qmd install poisoned");
            if matches!(*install, Install::Running(_)) || self.installed() {
                return;
            }
            *install = Install::Running("Starting".to_string());
        }
        let this = self.clone();
        tokio::spawn(async move {
            let result = this.run_install().await;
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

    async fn run_install(&self) -> Result<()> {
        let root = self.root();
        std::fs::create_dir_all(&root)?;
        run_install(&self.inner.data_dir, &root, GUEST_QMD, INSTALL, |output| {
            if let Some(step) = output.lines().rfind(|line| line.starts_with("Step ")) {
                *self.inner.install.lock().expect("qmd install poisoned") =
                    Install::Running(step.to_string());
            }
        })
        .await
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
        if server.updates.lock().expect("qmd updates poisoned").behind {
            return Err(WikiSearchState::Starting);
        }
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

    /// Bring qmd's index of a space up to date with its notes, which changed. Until then qmd
    /// does not answer. A qmd that is not running is not started: the first search starts it,
    /// and it updates its index when it starts.
    pub fn refresh(&self, space_id: &SpaceId) {
        let spaces = self.inner.spaces.lock().expect("qmd spaces poisoned");
        if let Some(Slot::Ready(server)) = spaces.get(space_id) {
            update(server.clone(), true);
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
        let runtime = Handle::current();
        std::thread::spawn(move || {
            let slot = match this.start(&id, &wiki_dir, runtime) {
                Ok(server) => {
                    let server = Arc::new(server);
                    update(server.clone(), false);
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
        server.clone().stop();
    }

    fn start(&self, space_id: &SpaceId, wiki_dir: &Path, runtime: Handle) -> Result<Server> {
        let data_dir = &self.inner.data_dir;
        let index_dir = data_dir
            .join("wiki-index")
            .join(space_id.as_str())
            .join("qmd");
        std::fs::create_dir_all(&index_dir)?;
        let mut env = SandboxEnvironment::new(false);
        env.mount(self.root(), GUEST_QMD, MountMode::ReadOnly);
        env.mount(wiki_dir, "/wiki", MountMode::ReadOnly);
        env.mount(index_dir, "/index", MountMode::ReadWrite);
        let bin = format!("{GUEST_QMD}/2.9.0/node_modules/.bin");
        let path = format!("{bin}:{}", env.variables["PATH"]);
        env.set("PATH", path);
        env.set("HOME", "/index");
        env.set("INDEX_PATH", "/index/index.sqlite");
        env.set("QMD_CONFIG_DIR", "/index");
        env.set("QMD_EMBED_MODEL", format!("{GUEST_QMD}/2.9.0/model.gguf"));

        let sandbox = runtime.block_on(JobSandbox::start(data_dir, env))?;
        let in_runtime = runtime.enter();
        let mut conn = Conn::new(sandbox.spawn(&["sh", "-c", SERVE])?);
        drop(in_runtime);
        let ready = conn.call("status", json!({}), START_TIMEOUT);
        let server = Server {
            sandbox,
            runtime,
            conn: Mutex::new(conn),
            updates: Mutex::default(),
        };
        match ready {
            Ok(_) => Ok(server),
            Err(err) => {
                Arc::new(server).stop();
                Err(anyhow!(err.message))
            }
        }
    }
}

impl Server {
    /// Stops the sandbox in the background.
    fn stop(self: Arc<Self>) {
        self.runtime
            .clone()
            .spawn(async move { self.sandbox.stop().await });
    }
}

/// Run one update now, or one more after the running one.
fn update(server: Arc<Server>, notes_changed: bool) {
    {
        let mut updates = server.updates.lock().expect("qmd updates poisoned");
        updates.behind |= notes_changed;
        if updates.runs {
            updates.again = true;
            return;
        }
        updates.runs = true;
    }
    server.runtime.clone().spawn(async move {
        loop {
            let update = server.sandbox.run(&["sh", "-c", UPDATE], |_| {});
            if let Err(err) = update.await {
                tracing::warn!(error = %err, "qmd update failed");
            }
            let mut updates = server.updates.lock().expect("qmd updates poisoned");
            if !updates.again {
                *updates = Updates::default();
                return;
            }
            updates.again = false;
        }
    });
}
