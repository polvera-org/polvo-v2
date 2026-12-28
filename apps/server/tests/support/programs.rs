//! Sandboxes in memory whose programs with a full path run on this computer: what the hub sets up
//! in a workbench then really happens, in a folder of its own for each sandbox.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sandcrab_core::testing::FakeBackend;
use sandcrab_core::{
    BackendCapabilities, BackendKind, BoxedStream, Connector, LifecycleTimings, NetworkConfig,
    PublishedPort, ResolvedSpec, Result, RuntimeBackend, SandboxHandle, SandboxId,
};
use sandcrab_sdk::protocol::{ProcessExit, RecordKind, encode_record};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional, duplex, split};
use tokio::process::Command;

/// The folder of a workbench that holds its keys.
const KEYS: &str = "/home/sandcrab/.polvo";
const SSHD: &str = "/usr/sbin/sshd";
/// Instead of `sshd`: it says which sandbox it is in, and then repeats what it hears.
const ECHO: &str = r#"echo "in $0"; exec cat"#;

#[derive(Clone, Debug)]
pub struct Programs {
    sandboxes: FakeBackend,
    root: PathBuf,
    /// The real one, for a test that has it.
    pub sshd: Arc<Mutex<Option<PathBuf>>>,
    /// Whether the image has no SSH server.
    pub old_image: Arc<AtomicBool>,
    /// What each `sshd` was started with.
    pub started: Arc<Mutex<Vec<Value>>>,
    pub running: Arc<AtomicUsize>,
}

impl Programs {
    pub fn new(sandboxes: FakeBackend, root: &Path) -> Self {
        Self {
            sandboxes,
            root: root.to_path_buf(),
            sshd: Arc::default(),
            old_image: Arc::default(),
            started: Arc::default(),
            running: Arc::default(),
        }
    }

    /// The folder that a sandbox has in the place of `KEYS`.
    pub fn keys(&self, sandbox: &str) -> PathBuf {
        self.root.join(sandbox)
    }

    pub fn running(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }

    async fn run(self, sandbox: String, request: Value, stream: BoxedStream) {
        let keys = self.keys(&sandbox).display().to_string();
        let argv: Vec<String> = serde_json::from_value(request["params"]["argv"].clone()).unwrap();
        let mut argv: Vec<String> = argv.iter().map(|arg| arg.replace(KEYS, &keys)).collect();
        // This computer may have no `sshd`, so a script that looks for one finds what the test says.
        let old_image = self.old_image.load(Ordering::SeqCst);
        let looked_for = if old_image { "/none/sshd" } else { "/bin/sh" };
        for arg in &mut argv[1..] {
            *arg = arg.replace(SSHD, looked_for);
        }
        if argv[0].ends_with("sshd") {
            self.started.lock().unwrap().push(request["params"].clone());
            match self.sshd.lock().unwrap().as_ref() {
                Some(sshd) => argv[0] = sshd.display().to_string(),
                None => argv = ["/bin/sh", "-c", ECHO, &sandbox].map(String::from).to_vec(),
            }
        }
        let mut child = Command::new(&argv[0])
            .args(&argv[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        self.running.fetch_add(1, Ordering::SeqCst);
        let (mut input, mut output) = (child.stdin.take(), child.stdout.take().unwrap());
        let (mut reader, mut writer) = split(stream);
        let ack = json!({
            "jsonrpc": "2.0", "id": request["id"],
            "result": { "process_id": request["params"]["process_id"], "pid": 1 },
        });
        let ack = ack.to_string();
        let frame = [&(ack.len() as u32).to_be_bytes(), ack.as_bytes()].concat();
        let inward = async {
            while let Ok(kind) = reader.read_u8().await {
                let mut bytes = vec![0; reader.read_u32().await.unwrap() as usize];
                reader.read_exact(&mut bytes).await.unwrap();
                if kind == RecordKind::StdinEof.byte() {
                    input = None;
                } else if let Some(input) = &mut input {
                    let _ = input.write_all(&bytes).await;
                }
            }
        };
        let outward = async {
            writer.write_all(&frame).await?;
            let mut chunk = vec![0; 64 * 1024];
            while let read @ 1.. = output.read(&mut chunk).await? {
                let record = encode_record(RecordKind::Stdout, &chunk[..read]).unwrap();
                writer.write_all(&record).await?;
            }
            let ended = child.wait_with_output().await?;
            let exit = ProcessExit {
                code: ended.status.code(),
                signal: None,
                stderr_tail: String::from_utf8_lossy(&ended.stderr).into(),
                timed_out: false,
                cancelled: false,
                overflow: false,
                tree_clean: true,
                duration_ms: 1,
            };
            writer.write_all(&exit.encode_record()).await
        };
        tokio::select! {
            () = inward => {}
            _ = outward => {}
        }
        self.running.fetch_sub(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl RuntimeBackend for Programs {
    fn kind(&self) -> BackendKind {
        self.sandboxes.kind()
    }

    fn capabilities(&self) -> BackendCapabilities {
        self.sandboxes.capabilities()
    }

    fn enforces_network_policy(&self, network: &NetworkConfig) -> bool {
        self.sandboxes.enforces_network_policy(network)
    }

    async fn spawn(&self, spec: &ResolvedSpec) -> Result<Box<dyn SandboxHandle>> {
        let inner = self.sandboxes.spawn(spec).await?;
        let connector = Arc::new(Ways {
            sandbox: inner.id().to_string(),
            inner: inner.connector(),
            programs: self.clone(),
        });
        Ok(Box::new(Handle { inner, connector }))
    }
}

struct Handle {
    inner: Box<dyn SandboxHandle>,
    connector: Arc<Ways>,
}

#[async_trait]
impl SandboxHandle for Handle {
    fn id(&self) -> SandboxId {
        self.inner.id()
    }

    fn connector(&self) -> Arc<dyn Connector> {
        self.connector.clone()
    }

    fn published_ports(&self) -> Vec<PublishedPort> {
        self.inner.published_ports()
    }

    fn timings(&self) -> LifecycleTimings {
        self.inner.timings()
    }

    async fn destroy(self: Box<Self>) -> Result<()> {
        self.inner.destroy().await
    }
}

#[derive(Debug)]
struct Ways {
    sandbox: String,
    inner: Arc<dyn Connector>,
    programs: Programs,
}

#[async_trait]
impl Connector for Ways {
    async fn connect(&self) -> std::io::Result<BoxedStream> {
        let (ours, mut theirs) = duplex(64 * 1024);
        let mut inner = self.inner.connect().await?;
        let (sandbox, programs) = (self.sandbox.clone(), self.programs.clone());
        tokio::spawn(async move {
            let Ok(length) = theirs.read_u32().await else {
                return;
            };
            let mut frame = vec![0; length as usize];
            theirs.read_exact(&mut frame).await.unwrap();
            let request: Value = serde_json::from_slice(&frame).unwrap();
            let program = request["params"]["argv"][0].as_str().unwrap_or_default();
            if request["method"] == "process.open" && program.starts_with('/') {
                return programs.run(sandbox, request, Box::new(theirs)).await;
            }
            let _ = inner.write_u32(length).await;
            let _ = inner.write_all(&frame).await;
            let _ = copy_bidirectional(&mut theirs, &mut inner).await;
        });
        Ok(Box::new(ours))
    }
}
