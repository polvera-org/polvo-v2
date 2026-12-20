use std::io::{self, IsTerminal};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use directories::ProjectDirs;
use polvo::auth::AuthService;
use polvo::broker::{CredentialBroker, SecretStore};
use polvo::events::EventHub;
use polvo::http::{AppState, build_router};
use polvo::proposals::save_leftover_copies;
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, FallbackRuntime, RoutedRuntime, Runtime, ScriptedRuntime,
};
use polvo::storage::Storage;
use polvo::wiki::WikiIndexManager;
use sandcrab_sdk::{MountMode, MountRoot, ReapScope};
use tokio::net::TcpListener;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "polvo",
    version,
    about = "Start the Polvo local server",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    #[command(flatten)]
    serve: ServeArgs,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run the loopback HTTP + SSE server
    Serve(ServeArgs),
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq, Default)]
enum RuntimeKind {
    Scripted,
    #[default]
    Live,
}

#[derive(Debug, Parser)]
struct ServeArgs {
    /// TCP port to bind on 127.0.0.1
    #[arg(long, default_value_t = 4141)]
    port: u16,

    /// Data directory (defaults to platform ProjectDirs for Polvo)
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Enable dev mode (allows Origin http://localhost:3000)
    #[arg(long, default_value_t = false)]
    dev: bool,

    /// Runtime implementation to use
    #[arg(long, value_enum, default_value_t = RuntimeKind::Live)]
    runtime: RuntimeKind,

    /// Do not open a browser after the server starts
    #[arg(long, default_value_t = false)]
    no_open: bool,

    /// Open a browser after the server starts
    #[arg(long, default_value_t = false)]
    open: bool,

    /// Delay in milliseconds between scripted runtime steps
    #[arg(long, env = "POLVO_SCRIPTED_DELAY_MS", default_value_t = 40)]
    scripted_delay_ms: u64,

    /// Register or reuse a dev space (repeatable; paired by index with --project and --readonly)
    #[arg(long = "dev-space")]
    dev_spaces: Vec<String>,

    /// Writable project directory for the corresponding --dev-space (repeatable)
    #[arg(long = "project")]
    projects: Vec<PathBuf>,

    /// Read-only directory for the corresponding --dev-space (repeatable)
    #[arg(long = "readonly")]
    readonlys: Vec<PathBuf>,
}

fn default_data_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("org", "polvera", "Polvo")
        .context("could not determine platform data directory")?;
    Ok(dirs.data_dir().to_path_buf())
}

fn default_web_dist_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../web/dist")
}

fn is_dir_writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(".polvo_write_probe");
    match std::fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let (args, launched_bare) = match cli.command {
        Some(Commands::Serve(args)) => (args, false),
        None => (cli.serve, true),
    };
    serve(args, launched_bare).await
}

async fn serve(args: ServeArgs, launched_bare: bool) -> Result<()> {
    if args.projects.len() > args.dev_spaces.len() || args.readonlys.len() > args.dev_spaces.len() {
        bail!("--project and --readonly flags must be paired with --dev-space flags");
    }

    let data_dir = match args.data_dir.clone() {
        Some(dir) => dir,
        None => default_data_dir()?,
    };

    let (auth, pairing_code) = AuthService::initialize(&data_dir, args.port, args.dev)?;
    let data_dir_writable = is_dir_writable(&data_dir);

    let db_path = data_dir.join("polvo.sqlite3");
    let storage = Storage::open(&db_path)?;

    // Before anything touches the turns of the last process: if it still runs, this fails here.
    let addr = SocketAddr::from(([127, 0, 0, 1], args.port));
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;

    let interrupted = storage.mark_interrupted_on_startup()?;
    if !interrupted.is_empty() {
        info!(
            count = interrupted.len(),
            "marked previously active runs as interrupted (server_restarted)"
        );
    }
    let interrupted_plans = polvo::plans::reconcile_interrupted_plans(&storage)?;
    if interrupted_plans > 0 {
        info!(
            count = interrupted_plans,
            "marked previously claimed plan attempts as interrupted (server_restarted)"
        );
    }
    for path in polvo::spaces::leftover_checkouts::find_leftover_checkouts(&storage) {
        warn!(
            path = %path.display(),
            "found a working copy left by an earlier version; it may hold unmerged commits on a polvo/... branch. Polvo will not merge or delete it"
        );
    }

    let mut allowed_mounts: Vec<MountRoot> = Vec::new();
    for (idx, name) in args.dev_spaces.iter().enumerate() {
        let project_dir = match args.projects.get(idx) {
            Some(p) => p.clone(),
            None => {
                let p = data_dir.join("dev-spaces").join(name).join("project");
                std::fs::create_dir_all(&p)?;
                p
            }
        };
        let readonly_dir = match args.readonlys.get(idx) {
            Some(r) => r.clone(),
            None => {
                let r = data_dir.join("dev-spaces").join(name).join("readonly");
                std::fs::create_dir_all(&r)?;
                r
            }
        };
        allowed_mounts.push(MountRoot {
            path: project_dir.clone(),
            max_mode: MountMode::ReadWrite,
        });
        allowed_mounts.push(MountRoot {
            path: readonly_dir.clone(),
            max_mode: MountMode::ReadOnly,
        });
        let (space, thread_id) = storage.upsert_dev_space(
            name,
            &project_dir.to_string_lossy(),
            &readonly_dir.to_string_lossy(),
        )?;
        info!(space_id = %space.id, name = %space.name, thread_id = %thread_id, "dev space ready");
    }

    let hub = EventHub::new();
    let wiki_index = WikiIndexManager::new(data_dir.join("wiki-index"));
    let secrets = SecretStore::open_or_create(&data_dir)?;
    let broker = CredentialBroker::start().await.ok();
    let tools_bridge =
        polvo::runtime::ToolsBridge::start(storage.clone(), wiki_index.clone(), hub.clone())
            .await
            .ok();
    let workcopies_dir = data_dir.join("workcopies");
    std::fs::create_dir_all(&workcopies_dir)?;
    allowed_mounts.push(MountRoot {
        path: workcopies_dir.clone(),
        max_mode: MountMode::ReadWrite,
    });
    allowed_mounts.push(MountRoot {
        path: data_dir.clone(),
        max_mode: MountMode::ReadWrite,
    });
    if let Ok(spaces) = storage.list_spaces() {
        for space in spaces {
            if let Ok(Some(rec)) = storage.get_space(&space.id) {
                if !rec.root_path.is_empty() {
                    allowed_mounts.push(MountRoot {
                        path: PathBuf::from(&rec.root_path),
                        max_mode: MountMode::ReadWrite,
                    });
                }
                if let Ok(bindings) = storage.list_project_bindings(&space.id) {
                    for (_id, _alias, local_path, _kind) in bindings {
                        allowed_mounts.push(MountRoot {
                            path: PathBuf::from(local_path),
                            max_mode: MountMode::ReadWrite,
                        });
                    }
                }
            }
        }
    }

    let (runtime, runtime_mode): (Arc<dyn Runtime>, String) = match args.runtime {
        RuntimeKind::Scripted => (
            Arc::new(ScriptedRuntime::new(args.scripted_delay_ms)),
            "scripted".to_string(),
        ),
        RuntimeKind::Live => {
            let cfg = CrabRuntimeConfig::from_env_or_store(data_dir.clone(), allowed_mounts)?;
            let live =
                CrabRuntime::new(cfg)?.with_services(polvo::runtime::crab::CrabRuntimeServices {
                    storage: storage.clone(),
                    secrets: secrets.clone(),
                    broker: broker.clone(),
                    wiki_index: wiki_index.clone(),
                    hub: hub.clone(),
                    workcopies_dir: workcopies_dir.clone(),
                    data_dir: data_dir.clone(),
                    tools_bridge: tools_bridge.clone(),
                });
            if let Some(sandcrab) = live.sandcrab() {
                // An agent whose sandbox outlived the last process could still write its files.
                match sandcrab.reap_orphans(ReapScope::Owned).await {
                    Ok(_) => save_leftover_copies(&storage, &workcopies_dir)?,
                    Err(err) => {
                        warn!(error = %err, "agent files left by a crash are saved at the next start, when Docker is available")
                    }
                }
                info!(model = %live.model(), template = %live.template(), "live Sandcrab runtime ready");
            } else {
                info!(model = %live.model(), template = %live.template(), "live runtime started without Sandcrab");
            }
            (
                Arc::new(FallbackRuntime::new(
                    Arc::new(RoutedRuntime::new(live)),
                    storage.clone(),
                )),
                "live".to_string(),
            )
        }
    };
    polvo::plans::install_plan_runtime(runtime.clone(), hub.clone());
    polvo::plans::schedule_spaces_after_restart(&storage, &hub, runtime.clone())?;
    polvo::plans::resume_parents_after_restart(&storage, &hub, runtime.clone())?;

    let state = AppState {
        storage,
        auth,
        hub,
        runtime,
        wiki_index,
        secrets,
        oauth: polvo::oauth::OAuthHub::new(data_dir.clone()),
        broker,
        data_dir_writable,
        runtime_mode,
        web_dist_dir: default_web_dist_dir(),
    };

    let app = build_router(state);
    let url = format!("http://{addr}");
    println!("Polvo server listening on {url}");
    println!("Data directory: {}", data_dir.display());
    println!("Pairing code (one-time, 10m TTL): {pairing_code}");

    if should_open_browser(&args, launched_bare) {
        open_browser(&url);
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("server error")?;

    Ok(())
}

fn should_open_browser(args: &ServeArgs, launched_bare: bool) -> bool {
    if args.no_open {
        return false;
    }
    if args.open {
        return true;
    }
    launched_bare && io::stdout().is_terminal()
}

fn open_browser(url: &str) {
    let result = {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open").arg(url).spawn()
        }
        #[cfg(target_os = "linux")]
        {
            std::process::Command::new("xdg-open").arg(url).spawn()
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            Err(std::io::Error::other(
                "opening a browser is only supported on macOS and Linux",
            ))
        }
    };
    if let Err(err) = result {
        eprintln!("Open {url} in your browser ({err})");
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("shutdown signal received");
}
