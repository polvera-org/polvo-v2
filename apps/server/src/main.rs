use std::io::{self, IsTerminal};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use directories::ProjectDirs;
use polvo::auth::{AuthService, parse_public_url, reset_password, reset_sign_in_wait};
use polvo::chat_folders::remove_idle_tmp;
use polvo::http::{AppState, build_router};
use polvo::plans;
use polvo::proposals::save_leftover_copies;
use polvo::runtime::crab::CrabRuntimeServices;
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, FallbackRuntime, RoutedRuntime, Runtime, ScriptedRuntime,
    ToolsBridge,
};
use polvo::spaces::task_changes::note_tasks_of_space;
use tokio::net::TcpListener;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;
use url::Url;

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
    /// Delete the owner password. The next start signs every browser out and prints a pairing code
    ResetPassword {
        /// Data directory (defaults to platform ProjectDirs for Polvo)
        #[arg(long)]
        data_dir: Option<PathBuf>,
    },
    /// End the wait after wrong passwords. Polvo keeps running
    ResetSignInWait {
        /// Data directory (defaults to platform ProjectDirs for Polvo)
        #[arg(long)]
        data_dir: Option<PathBuf>,
    },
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

    /// The address people open Polvo at, through a reverse proxy, such as https://polvo.example.com
    #[arg(long, env = "POLVO_PUBLIC_URL", value_parser = parse_public_url)]
    public_url: Option<Url>,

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

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Some(Commands::Serve(args)) => serve(args, false).await,
        Some(Commands::ResetPassword { data_dir }) => {
            let data_dir = match data_dir {
                Some(dir) => dir,
                None => default_data_dir()?,
            };
            if reset_password(&data_dir)? {
                println!("Deleted the Polvo password in {}.", data_dir.display());
            } else {
                println!("Polvo has no password in {}.", data_dir.display());
            }
            println!(
                "Restart Polvo. It signs every browser out and prints a pairing code to set a new password."
            );
            Ok(())
        }
        Some(Commands::ResetSignInWait { data_dir }) => {
            let data_dir = match data_dir {
                Some(dir) => dir,
                None => default_data_dir()?,
            };
            reset_sign_in_wait(&data_dir)?;
            println!("Ended the wait after wrong passwords. Sign in now.");
            Ok(())
        }
        None => serve(cli.serve, true).await,
    }
}

async fn serve(args: ServeArgs, launched_bare: bool) -> Result<()> {
    if args.projects.len() > args.dev_spaces.len() || args.readonlys.len() > args.dev_spaces.len() {
        bail!("--project and --readonly flags must be paired with --dev-space flags");
    }

    let data_dir = match args.data_dir.clone() {
        Some(dir) => dir,
        None => default_data_dir()?,
    };

    let auth = AuthService::initialize(&data_dir, args.port, args.dev)?
        .with_public_url(args.public_url.clone());
    let pairing_code = auth.pairing_code().map(str::to_string);
    let mut services = CrabRuntimeServices::open(data_dir.clone())?;
    let storage = services.storage.clone();

    // Before anything touches the turns of the last process: if it still runs, this fails here.
    let addr = SocketAddr::from(([127, 0, 0, 1], args.port));
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;

    // While the runs of the last process still count as active.
    for space in storage.list_spaces()? {
        note_tasks_of_space(&storage, &space.id);
    }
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
        let (space, thread_id) = storage.upsert_dev_space(
            name,
            &project_dir.to_string_lossy(),
            &readonly_dir.to_string_lossy(),
        )?;
        info!(space_id = %space.id, name = %space.name, thread_id = %thread_id, "dev space ready");
    }

    services.tools_bridge = ToolsBridge::start(storage.clone(), services.wiki_index.clone())
        .await
        .ok();

    let (runtime, runtime_mode): (Arc<dyn Runtime>, &str) = match args.runtime {
        RuntimeKind::Scripted => (
            Arc::new(ScriptedRuntime::new(args.scripted_delay_ms)),
            "scripted",
        ),
        RuntimeKind::Live => {
            let cfg = CrabRuntimeConfig::from_env_or_store(data_dir.clone())?;
            let live = CrabRuntime::new(cfg)?.with_services(services.clone());
            // An agent whose sandbox outlived the last process could still write its files.
            match live.remove_leftover_sandboxes().await {
                Ok(()) => save_leftover_copies(&storage, &services.workcopies_dir)?,
                Err(err) => {
                    warn!(error = %err, "agent files left by a crash are saved at the next start, when sandboxes are available")
                }
            }
            info!(model = %live.model(), "live runtime ready");
            (
                Arc::new(FallbackRuntime::new(
                    Arc::new(RoutedRuntime::new(live)),
                    storage.clone(),
                )),
                "live",
            )
        }
    };
    let hub = storage.hub.clone();
    let state = AppState::new(auth, services, runtime, runtime_mode);
    plans::schedule_spaces_after_restart(&state.turns)?;
    plans::resume_parents_after_restart(&state.turns)?;
    // A teammate's turn that ended, or that the restart cut off, still owes its result.
    for space in storage.list_spaces()? {
        polvo::delegation::deliver_results(&state.turns, &space.id);
    }

    std::thread::spawn({
        let (data_dir, storage) = (data_dir.clone(), storage.clone());
        move || {
            loop {
                remove_idle_tmp(&data_dir, &storage);
                std::thread::sleep(Duration::from_secs(60));
            }
        }
    });
    let app = build_router(state);
    let url = format!("http://{addr}");
    println!("Polvo server listening on {url}");
    if let Some(public) = &args.public_url {
        println!("Public address: {public}");
    }
    println!("Data directory: {}", data_dir.display());
    // The code rides in the fragment, which the browser never sends to the server.
    let open_url = match &pairing_code {
        Some(code) => {
            let base = args.public_url.as_ref().map_or(url.clone(), Url::to_string);
            let link = format!("{}/#code={code}", base.trim_end_matches('/'));
            println!("Open this link to set your password: {link}");
            println!("Pairing code: {code}");
            link
        }
        None => url.clone(),
    };

    if should_open_browser(&args, launched_bare) {
        open_browser(&open_url);
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            hub.close();
        })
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
