use std::future::{IntoFuture, pending};
use std::io::{self, IsTerminal};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use polvo::arms::{ArmEnd, START_AGAIN_EXIT_CODE, STOPPED_EXIT_CODE, answer_git, run_arm};
use polvo::auth::{AuthService, reset_password, reset_sign_in_wait};
use polvo::chat_folders::remove_idle_tmp;
use polvo::config::{
    ArmCommand, ArmConfig, Config, MORE_VARIABLES, RuntimeKind, default_data_dir, load_env_file,
    sandbox_limits,
};
use polvo::http::{AppState, build_router};
use polvo::oauth::finish_renewal;
use polvo::proposals::save_leftover_copies;
use polvo::runtime::crab::CrabRuntimeServices;
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, FallbackRuntime, RoutedRuntime, Runtime, ScriptedRuntime,
    ToolsBridge,
};
use polvo::spaces::push::pushes_folder;
use polvo::spaces::task_changes::note_tasks_of_space;
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;
use url::Url;

#[derive(Parser)]
#[command(
    name = "polvo",
    version,
    about = "Start the Polvo local server",
    after_help = MORE_VARIABLES,
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    #[command(flatten)]
    serve: Config,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the loopback HTTP + SSE server
    #[command(after_help = MORE_VARIABLES)]
    Serve(Box<Config>),
    /// Join this computer to a hub as an arm, and stay connected to that hub
    Arm(ArmConfig),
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

fn main() -> Result<()> {
    let mut cli = Cli::parse();
    if let None | Some(Commands::Serve(_)) = cli.command {
        let config = match &cli.command {
            Some(Commands::Serve(config)) => config.as_ref(),
            _ => &cli.serve,
        };
        load_env_file(&data_dir_or_default(config.data_dir.clone())?)?;
        // Again, now with the variables of the file.
        cli = Cli::parse();
        // A wrong value stops the start here, not each turn later.
        sandbox_limits()?;
    }
    let log = tracing_subscriber::fmt().with_env_filter(
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
    );
    match cli.command {
        // Git reads the stdout of `polvo arm git-credential` as the login.
        Some(Commands::Arm(_)) => log.with_writer(std::io::stderr).init(),
        _ => log.init(),
    }
    allow_open_files();
    run(cli)
}

/// Lets this process have more files open than a system often gives at first: 1024, or 256 on a
/// Mac. Each SSH connection to a workbench holds 4 on the hub and on the arm, so a few busy turns
/// would leave none for anything else.
fn allow_open_files() {
    /// As many as a Mac allows for a process.
    const ENOUGH: u64 = 10_240;
    let given = getrlimit(Resource::Nofile);
    let wanted = given.maximum.map_or(ENOUGH, |most| most.min(ENOUGH));
    if given.current.is_some_and(|now| now < wanted) {
        let more = Rlimit {
            current: Some(wanted),
            ..given
        };
        if let Err(err) = setrlimit(Resource::Nofile, more) {
            warn!(error = %err, "the limit of open files stays as it was");
        }
    }
}

fn data_dir_or_default(data_dir: Option<PathBuf>) -> Result<PathBuf> {
    data_dir.map_or_else(default_data_dir, Ok)
}

#[tokio::main]
async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Some(Commands::Serve(config)) => serve(*config, false).await,
        Some(Commands::Arm(ArmConfig {
            command:
                Some(ArmCommand::GitCredential {
                    operation,
                    data_dir,
                }),
            ..
        })) => answer_git(&operation, data_dir),
        Some(Commands::Arm(config)) => {
            // It tries again by itself after all that can pass, so what it returns is final.
            match run_arm(config).await {
                Ok(ArmEnd::Stopped) => Ok(()),
                Ok(ArmEnd::StartAgain) => std::process::exit(START_AGAIN_EXIT_CODE),
                Err(why) => {
                    eprintln!("Error: {why:#}");
                    std::process::exit(STOPPED_EXIT_CODE);
                }
            }
        }
        Some(Commands::ResetPassword { data_dir }) => {
            let data_dir = data_dir_or_default(data_dir)?;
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
            let data_dir = data_dir_or_default(data_dir)?;
            reset_sign_in_wait(&data_dir)?;
            println!("Ended the wait after wrong passwords. Sign in now.");
            Ok(())
        }
        None => serve(cli.serve, true).await,
    }
}

async fn serve(config: Config, launched_bare: bool) -> Result<()> {
    if config.projects.len() > config.dev_spaces.len()
        || config.readonlys.len() > config.dev_spaces.len()
    {
        bail!("--project and --readonly flags must be paired with --dev-space flags");
    }

    let data_dir = data_dir_or_default(config.data_dir.clone())?;

    let auth = AuthService::initialize(&data_dir, config.port, config.dev)?
        .with_public_url(config.public_url.clone());
    let pairing_code = auth.pairing_code().map(str::to_string);
    let mut services = CrabRuntimeServices::open(data_dir.clone())?;
    services.claude_command_limit_minutes = config.claude_command_limit_minutes;
    let storage = services.storage.clone();

    // Before anything touches the turns of the last process: if it still runs, this fails here.
    let addr = SocketAddr::from(([127, 0, 0, 1], config.port));
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind {addr}"))?;

    let _ = std::fs::remove_dir_all(pushes_folder(&data_dir));

    // While the runs of the last process still count as active.
    for space in storage.list_spaces()? {
        let done = note_tasks_of_space(&storage, &space.id);
        polvo::workflows::save_tasks_done(&storage, &space.id, &done);
    }
    let interrupted = storage.mark_interrupted_on_startup()?;
    if !interrupted.is_empty() {
        info!(
            count = interrupted.len(),
            "marked previously active runs as interrupted (server_restarted)"
        );
    }
    for path in polvo::spaces::leftover_checkouts::find_leftover_checkouts(&storage) {
        warn!(
            path = %path.display(),
            "found a working copy left by an earlier version; it may hold unmerged commits on a polvo/... branch. Polvo will not merge or delete it"
        );
    }

    for (idx, name) in config.dev_spaces.iter().enumerate() {
        let project_dir = match config.projects.get(idx) {
            Some(p) => p.clone(),
            None => {
                let p = data_dir.join("dev-spaces").join(name).join("project");
                std::fs::create_dir_all(&p)?;
                p
            }
        };
        let readonly_dir = match config.readonlys.get(idx) {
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

    services.tools_bridge = ToolsBridge::start(&services).await.ok();

    let (runtime, runtime_mode): (Arc<dyn Runtime>, &str) = match config.runtime {
        RuntimeKind::Scripted => (
            Arc::new(ScriptedRuntime::new(config.scripted_delay_ms)),
            "scripted",
        ),
        RuntimeKind::Live => {
            let cfg = CrabRuntimeConfig::new(data_dir.clone(), config.model.clone());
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
    // After the bind and the leftover sandboxes, so that no action runs in these folders: not of
    // another process, and not of the last one. Polvo works without them, so a data folder that
    // refuses this does not stop the start.
    if let Err(err) = polvo::extensions::write_built_in(&data_dir) {
        warn!(error = %format!("{err:#}"), "the extensions that come with Polvo were not written");
    }
    let event_streams = storage.event_streams.clone();
    let state = AppState::new(auth, services, runtime, runtime_mode)?;
    // What the owner queued before a turn ended goes first. A teammate's turn that ended, or that
    // the restart cut off, still owes its result.
    for space in storage.list_spaces()? {
        polvo::message_queue::deliver(&state.turns, &space.id);
        polvo::delegation::deliver_results(&state.turns, &space.id);
    }
    // A workflow run that ended unheard is told; one that was going is taken up again.
    polvo::workflows::resume(&state.turns).await?;
    // After it: a run that goes on keeps its conversation busy. This must stay the only such worker:
    // two would start the same runs twice.
    tokio::spawn(polvo::workflows::dispatch_events(state.turns.clone()));
    tokio::spawn(polvo::workflows::run_schedules(state.turns.clone()));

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
    if let Some(public) = &config.public_url {
        println!("Public address: {public}");
    }
    println!("Data directory: {}", data_dir.display());
    // The code rides in the fragment, which the browser never sends to the server.
    let open_url = match &pairing_code {
        Some(code) => {
            let base = config
                .public_url
                .as_ref()
                .map_or(url.clone(), Url::to_string);
            let link = format!("{}/#code={code}", base.trim_end_matches('/'));
            println!("Open this link to set your password: {link}");
            println!("Pairing code: {code}");
            link
        }
        None => url.clone(),
    };

    if should_open_browser(&config, launched_bare) {
        open_browser(&open_url);
    }

    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown_signal().await;
        event_streams.close();
    });
    let served = tokio::select! {
        served = server.into_future() => Some(served),
        () = told_to_terminate() => None,
    };
    finish_renewal().await;
    match served {
        Some(served) => served.context("server error"),
        // A service manager waits for this, so requests and turns that still run are cut off.
        None => std::process::exit(0),
    }
}

fn should_open_browser(config: &Config, launched_bare: bool) -> bool {
    if config.no_open {
        return false;
    }
    if config.open {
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

/// How a service manager stops a program.
async fn told_to_terminate() {
    let Ok(mut terminate) = signal(SignalKind::terminate()) else {
        return pending().await;
    };
    terminate.recv().await;
}
