//! An agent's turn reaches its workbench with `ssh`, `rsync` and `scp`, with real Docker on both
//! sides: the sandbox of the turn, and the workbench on an arm that runs as its own program. It
//! needs `crabd` and the `general` template, and no account. Run it as uid 1000: a turn's sandbox
//! has the hub's uid, and `ssh` refuses a user that the image does not know.

mod support;

use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::time::Duration;

use polvo::runtime::{CrabRuntime, CrabRuntimeConfig, ToolsBridge, TurnRequest};
use polvo::sandbox::SandcrabInstall;
use sandcrab_agent::engine::SandboxSpawner;
use sandcrab_sdk::{ProcessSpec, Sandbox};
use support::arms::{Space, online};
use support::hub::{Hub, RunningArm, arm_with_sandcrab};
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::time::sleep;

/// For a call that must have a connection of its own.
const ALONE: &str = "-o ControlPath=none";

/// A turn's sandbox, as every harness gets it.
struct InTurn {
    sandbox: Sandbox,
    variables: Vec<(String, String)>,
    _spawner: Box<dyn SandboxSpawner>,
}

impl InTurn {
    async fn start(hub: &Hub, space: &Space) -> Self {
        let config = CrabRuntimeConfig {
            data_dir: hub.data.path().to_path_buf(),
            model: "subq/test".to_string(),
            sandcrab: SandcrabInstall::detect(),
            api_key: String::new(),
        };
        let crab = CrabRuntime::new(config).unwrap();
        let crab = crab.with_services(hub.services.clone());
        let turn = TurnRequest {
            space_id: space.id.clone(),
            agent_id: "polvo".into(),
            thread_id: space.chat.clone(),
            run_id: "run".into(),
            ..Default::default()
        };
        let env = crab.prepare_turn(&turn).await.unwrap().env;
        let (_turn, cancel) = watch::channel(false);
        let spawner = crab.sandbox_spawner(&env, &cancel).await.unwrap();
        Self {
            sandbox: spawner.spawn().await.unwrap(),
            variables: env.sandbox.variables.into_iter().collect(),
            _spawner: Box::new(spawner),
        }
    }

    /// The exit code of a script, and all that it printed.
    async fn run(&self, script: &str) -> (Option<i32>, String) {
        let ended = self.sandbox.exec(self.program(script)).await.unwrap();
        let printed = String::from_utf8_lossy(&ended.stdout).trim().to_string();
        (ended.outcome.code(), printed)
    }

    fn program(&self, script: &str) -> ProcessSpec {
        let mut spec = ProcessSpec::new(["bash", "-c", &format!("exec 2>&1; {script}")])
            .timeout(Duration::from_secs(240));
        for (name, value) in &self.variables {
            spec = spec.env(name, value);
        }
        spec
    }

    async fn succeeds(&self, script: &str) -> String {
        let (code, printed) = self.run(script).await;
        assert_eq!(code, Some(0), "{script}: {printed}");
        printed
    }

    async fn fails(&self, script: &str, why: &str) {
        let (code, printed) = self.run(script).await;
        assert_ne!(code, Some(0), "{script}: {printed}");
        assert!(printed.contains(why), "{script}: {printed}");
    }
}

fn docker(args: &[&str]) -> String {
    let ran = Command::new("docker").args(args).output().unwrap();
    assert!(ran.status.success(), "{args:?}: {ran:?}");
    String::from_utf8(ran.stdout).unwrap().trim().to_string()
}

/// The memory that this process holds, the hub in it, in MB.
fn memory() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|line| line.starts_with("VmRSS:"));
    let kb = line.unwrap().split_whitespace().nth(1).unwrap();
    kb.parse::<u64>().unwrap() / 1024
}

/// The files that this process, with the hub in it, and the arm's have open.
fn open_files(arm: &RunningArm) -> [usize; 2] {
    [std::process::id(), arm.child.id().unwrap()]
        .map(|id| std::fs::read_dir(format!("/proc/{id}/fd")).unwrap().count())
}

/// What runs in the workbench besides the look itself.
async fn programs(turn: &InTurn, host: &str) -> (Option<i32>, String) {
    let look = "pgrep -af '[s]shd|[s]leep' | cut -d' ' -f2-";
    turn.run(&format!("ssh {host} {}", quoted(look))).await
}

/// `quiet` is what `programs` says when nobody else is there. A full workbench refuses the look
/// until the first of its connections has ended.
async fn becomes_quiet(turn: &InTurn, host: &str, quiet: &str) {
    let mut left = String::new();
    for _ in 0..30 {
        left = programs(turn, host).await.1;
        if left == quiet {
            return;
        }
        sleep(Duration::from_secs(1)).await;
    }
    panic!("this is left in the workbench:\n{left}\nquiet is:\n{quiet}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Docker, crabd, the general template and uid 1000"]
async fn an_agent_works_in_its_workbench_over_ssh() {
    let uid = rustix::process::geteuid().as_raw();
    assert_eq!(
        uid, 1000,
        "`ssh` in the turn's sandbox needs a user of the image"
    );
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let args = ["--hub", &hub.url, "--code", &code, "--name", "Studio"];
    let arm = RunningArm::start(&mut arm_with_sandcrab(computer.path(), &args)).await;
    assert!(arm.said.contains("Sandcrab is ready"), "{}", arm.said);
    online(&hub).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let tools = space.turn(&bridge, "polvo").await;
    let turn = InTurn::start(&hub, &space).await;
    // The workbench is opened while the turn runs, as an agent does it.
    let opened = tools.open("Studio", "build").await;
    assert_eq!(opened["new"], true, "{opened}");
    let host = opened["host"].as_str().unwrap();

    // The user, the home, and every variable of the image, but none of Polvo.
    let who = turn.succeeds(&format!("ssh {host} 'id -un; pwd'")).await;
    assert_eq!(who, "sandcrab\n/home/sandcrab");
    let session = turn.succeeds(&format!("ssh {host} env")).await;
    let image = docker(&[
        "image",
        "inspect",
        "-f",
        "{{json .Config.Env}}",
        "sandcrab/general:0.1.0",
    ]);
    let image: Vec<String> = serde_json::from_str(&image).unwrap();
    for variable in &image {
        assert!(
            session.lines().any(|line| line == variable),
            "{variable} is not in\n{session}"
        );
    }
    let of_ssh = [
        "USER",
        "LOGNAME",
        "MAIL",
        "SHELL",
        "SSH_CLIENT",
        "SSH_CONNECTION",
        "PWD",
        "SHLVL",
        "_",
        "OLDPWD",
    ];
    for line in session.lines() {
        let name = line.split('=').next().unwrap();
        let known = image
            .iter()
            .any(|variable| variable.starts_with(&format!("{name}=")));
        assert!(known || of_ssh.contains(&name), "{line}");
    }
    let browser = "node -e \"console.log(require('fs').existsSync(require('playwright').chromium.executablePath()))\"";
    let found = turn
        .succeeds(&format!("ssh {host} {}", quoted(browser)))
        .await;
    assert_eq!(found, "true");

    let (code, quiet) = programs(&turn, host).await;
    assert!(code == Some(0) && quiet.contains("sshd"), "{quiet}");

    // 300 MB each way.
    let before = memory();
    turn.succeeds("mkdir -p /tmp/src && head -c 300000000 /dev/urandom > /tmp/src/big")
        .await;
    let sum = turn.succeeds("sha256sum < /tmp/src/big").await;
    let copied = turn
        .succeeds(&format!("time rsync -a /tmp/src/ {host}:project/"))
        .await;
    println!("300 MB in: {copied}");
    let inside = turn
        .succeeds(&format!("ssh {host} 'sha256sum < project/big'"))
        .await;
    assert_eq!(inside, sum);
    let copied = turn
        .succeeds(&format!("time rsync -a {host}:project/ /tmp/back/"))
        .await;
    println!("300 MB back: {copied}");
    assert_eq!(turn.succeeds("sha256sum < /tmp/back/big").await, sum);
    println!(
        "memory of the hub: {before} MB before, {} MB after",
        memory()
    );
    assert!(memory() < before + 64);
    turn.succeeds(&format!(
        "echo small > /tmp/a && scp /tmp/a {host}:b && scp {host}:b /tmp/c && cmp /tmp/a /tmp/c"
    ))
    .await;

    // The key gives a session and nothing else.
    turn.fails(
        &format!("ssh {ALONE} -W 127.0.0.1:22 {host}"),
        "administratively prohibited",
    )
    .await;
    let forwards = "-o ExitOnForwardFailure=yes";
    turn.fails(
        &format!("ssh {ALONE} {forwards} -R 7000:127.0.0.1:22 {host} true"),
        "forwarding failed",
    )
    .await;
    for forward in ["-L 7001:127.0.0.1:22", "-D 7001"] {
        let through = if forward.starts_with("-D") {
            "--socks5 127.0.0.1:7001"
        } else {
            ""
        };
        let port = if forward.starts_with("-D") { 22 } else { 7001 };
        turn.fails(
            &format!("ssh {ALONE} {forward} {host} 'sleep 5' & sleep 3; curl -sS -m 2 {through} http://127.0.0.1:{port}/"),
            "administratively prohibited",
        )
        .await;
    }
    let agent = format!("ssh-agent ssh {ALONE} -A {host} 'echo ${{SSH_AUTH_SOCK-none}}'");
    assert_eq!(turn.succeeds(&agent).await, "none");
    turn.fails(
        &format!("ssh {ALONE} -o PubkeyAuthentication=no {host} id"),
        "Permission denied (publickey)",
    )
    .await;
    turn.fails(&format!("ssh -l root {host} id"), "Permission denied")
        .await;
    let known = format!("~/.ssh/{host}.known_hosts");
    turn.fails(
        &format!("cp {known} /tmp/known && ssh-keygen -q -t ed25519 -N '' -f /tmp/other && echo \"workbench $(cut -d' ' -f1,2 /tmp/other.pub)\" > {known}; ssh {ALONE} {host} id"),
        "Host key verification failed",
    )
    .await;
    turn.succeeds(&format!("cp /tmp/known {known} && ssh {ALONE} {host} true"))
        .await;

    // Calls share a connection, more at once than `sshd` takes by itself. A command whose `ssh` was
    // killed goes on until the connection ends, as the tool says. All in one script: an `exec`
    // leaves no program behind, and so ends the connection too, which the shell of an agent does
    // not.
    let shared = format!(
        "ssh {host} true; for n in $(seq 30); do ssh {host} 'sleep 3; echo up' & done > /tmp/shared; wait
         grep -c up /tmp/shared; timeout 2 ssh {host} 'exec sleep 299'
         left() {{ ssh {host} 'pgrep -fxc \"sleep 299\"'; }}
         left; ssh -O check {host} | tr -d '\\r'; ssh -O exit {host} 2> /dev/null
         for n in $(seq 20); do [ \"$(left)\" = 0 ] && echo gone && break; sleep 0.5; done"
    );
    let said = turn.succeeds(&shared).await;
    assert!(said.starts_with("30\n1\nMaster running"), "{said}");
    assert!(said.ends_with("\ngone"), "{said}");

    // A burst that connects at once, more than the 32 that can wait for the hub: none is lost.
    let burst = format!(
        "for n in $(seq 50); do ssh {ALONE} {host} 'echo up' & done > /tmp/burst; wait; grep -c up /tmp/burst"
    );
    assert_eq!(turn.succeeds(&burst).await, "50");

    // Each connection is one of 64 processes. They are held open by what they run.
    let filled = format!(
        "for n in $(seq 64); do ssh {ALONE} {host} 'echo up; exec sleep 300' > /tmp/up.$n < /dev/null & sleep 0.1; done
         for i in $(seq 100); do [ $(cat /tmp/up.* | grep -c up) = 64 ] && break; sleep 0.5; done
         cat /tmp/up.* | grep -c up; ssh {host} true; echo $?; pkill -9 -x ssh; wait 2>/dev/null"
    );
    let before = open_files(&arm);
    let mut most = before;
    let said = {
        let filling = turn.succeeds(&filled);
        tokio::pin!(filling);
        loop {
            tokio::select! {
                said = &mut filling => break said,
                () = sleep(Duration::from_millis(50)) => {
                    let now = open_files(&arm);
                    most = [most[0].max(now[0]), most[1].max(now[1])];
                }
            }
        }
    };
    println!("open files of the hub and the arm: {before:?} before, {most:?} with 64 connections");
    // The docs say 4 for each. The rest is what this look itself takes.
    for (most, before) in most.into_iter().zip(before) {
        assert!(most <= before + 4 * 64 + 16);
    }
    assert!(said.starts_with("64\n"), "{said}");
    assert!(
        said.contains("A turn has at most 64 SSH connections"),
        "{said}"
    );
    assert!(said.contains("\n255"), "{said}");
    becomes_quiet(&turn, host, &quiet).await;

    reaches_no_loopback_service_and_no_cloud_metadata(&turn, host).await;
    print_what_else_a_workbench_reaches(&turn, host).await;

    // The turn ends while a command runs in the workbench.
    let long = turn.program(&format!("ssh {host} 'echo up; exec sleep 300' > /tmp/long"));
    let _long = turn.sandbox.spawn(long).unwrap();
    turn.succeeds("until grep -q up /tmp/long; do sleep 0.1; done")
        .await;
    turn.sandbox.destroy().await.unwrap();
    let next = InTurn::start(&hub, &space).await;
    becomes_quiet(&next, host, &quiet).await;

    // After a remove there is nothing to reach, and no key.
    assert_eq!(tools.remove("Studio", "build").await["removed"], true);
    next.fails(
        &format!("ssh {host} id"),
        "The space has no such workbench.",
    )
    .await;
    let left = next.succeeds("ls ~/.ssh").await;
    assert_eq!(left, "config\npolvo_arms\npolvo_ssh.py");
    next.sandbox.destroy().await.unwrap();

    // The same home and the same chat, after a message from outside: no port.
    space.hear_from_outside(&hub);
    let outside = InTurn::start(&hub, &space).await;
    outside
        .fails(
            &format!("ssh {host} id"),
            "This turn has no way to a workbench.",
        )
        .await;
    outside.sandbox.destroy().await.unwrap();
}

/// A quoted word for a shell.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The addresses of the arm's computer, as a workbench on it may try them.
fn addresses_of_the_computer() -> Vec<String> {
    let own = Command::new("hostname").arg("-I").output().unwrap();
    let own = String::from_utf8(own.stdout).unwrap();
    ["127.0.0.1", "host.docker.internal"]
        .into_iter()
        .chain(own.split_whitespace())
        .map(str::to_string)
        .collect()
}

/// Connects from the workbench to each `address/port`. A line for each: the target, and "reached"
/// or the error.
async fn connects(turn: &InTurn, host: &str, targets: &[String]) -> String {
    let look = "import socket, sys
for target in sys.argv[1:]:
    address, port = target.split('/')
    try:
        socket.create_connection((address, int(port)), 2).close()
        print(target, 'reached')
    except OSError as error:
        print(target, error)";
    let look = format!("python3 -c {} {}", quoted(look), targets.join(" "));
    let seen = turn
        .succeeds(&format!("ssh {host} {}", quoted(&look)))
        .await;
    assert_eq!(seen.lines().count(), targets.len(), "{seen}");
    seen
}

/// A service that listens on the loopback of the arm's computer only, and the metadata of a cloud,
/// must not be reached.
async fn reaches_no_loopback_service_and_no_cloud_metadata(turn: &InTurn, host: &str) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut targets = vec!["169.254.169.254/80".to_string()];
    targets.extend(
        addresses_of_the_computer()
            .iter()
            .map(|address| format!("{address}/{port}")),
    );
    let seen = connects(turn, host, &targets).await;
    assert!(
        seen.lines()
            .all(|line| !line.ends_with("reached") && !line.ends_with("timed out")),
        "{seen}"
    );
    let metadata = seen.lines().next().unwrap();
    assert!(metadata.ends_with("No route to host"), "{seen}");
}

/// Prints whether a workbench reaches another container in Docker's default network, and a service
/// of the arm's computer that listens on every address. Not asserted: whether it should is not
/// decided. `docs/install.md` says what this showed.
async fn print_what_else_a_workbench_reaches(turn: &InTurn, host: &str) {
    let listener = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut targets = vec![neighbour().await];
    targets.extend(
        addresses_of_the_computer()
            .iter()
            .map(|address| format!("{address}/{port}")),
    );
    let seen = connects(turn, host, &targets).await;
    println!(
        "NOT ASSERTED, what else a workbench reaches (first another container, then a service on every address of the computer):\n{seen}"
    );
}

/// The `address/port` of another container that listens in Docker's default network. It ends by
/// itself.
async fn neighbour() -> String {
    let container = docker(&[
        "run",
        "-d",
        "--rm",
        "--entrypoint",
        "timeout",
        "sandcrab/general:0.1.0",
        "120",
        "python3",
        "-m",
        "http.server",
        "7000",
    ]);
    let address = "{{.NetworkSettings.Networks.bridge.IPAddress}}";
    let target = format!("{}:7000", docker(&["inspect", "-f", address, &container]));
    // Without this, "refused" could mean that nothing listens.
    for _ in 0..100 {
        if TcpStream::connect(&target).is_ok() {
            return target.replace(':', "/");
        }
        sleep(Duration::from_millis(100)).await;
    }
    panic!("the other container does not answer at {target}");
}
