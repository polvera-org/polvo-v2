//! `ssh` from a turn into its workbench. The hub, the arm and Sandcrab's server are real, and what
//! the hub sets up in a workbench really runs; the sandboxes are stand-ins.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::Ordering;
use std::time::Duration;

use polvo::runtime::ToolsBridge;
use polvo::sandbox::AnsweredPort;
use reqwest::Method;
use sandcrab_sdk::protocol::api::{SandboxCreate, SandboxListParams};
use sandcrab_sdk::server_client::ServerClient;
use serde_json::{Value, json};
use support::arms::{Computer, Space, Turn};
use support::hub::{Hub, pass};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, copy_bidirectional, duplex};
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::time::{sleep, timeout};

/// Says a line on the port, as `polvo_ssh.py` does, and reads the hub's line.
async fn knock(port: &AnsweredPort, line: &[u8]) -> (String, DuplexStream) {
    let (ours, mut theirs) = duplex(64 * 1024);
    (port.answer)(ours);
    // The hub may answer before it has read all of it.
    let _ = theirs.write_all(line).await;
    let answer = read_line(&mut theirs).await;
    (answer, theirs)
}

async fn read_line(stream: &mut DuplexStream) -> String {
    let mut line = Vec::new();
    let reading = async {
        while let Ok(byte) = stream.read_u8().await {
            if byte == b'\n' {
                return;
            }
            line.push(byte);
        }
    };
    timeout(Duration::from_secs(20), reading).await.unwrap();
    String::from_utf8(line).unwrap()
}

fn says(output: &Value) -> &str {
    output["message"].as_str().unwrap()
}

/// Opens a workbench and returns the host that the answer names.
async fn open(turn: &Turn, name: &str) -> String {
    let opened = turn.open("Studio", name).await;
    assert_eq!(opened["ok"], true, "{opened}");
    opened["host"].as_str().unwrap().to_string()
}

async fn nothing_runs(arm: &Computer) {
    for _ in 0..1000 {
        if arm.programs.running() == 0 {
            return;
        }
        sleep(Duration::from_millis(10)).await;
    }
    panic!("{} programs go on", arm.programs.running());
}

fn files(home: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(home.join(".ssh"))
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    files
}

fn mode(path: &Path) -> u32 {
    path.metadata().unwrap().permissions().mode() & 0o777
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

async fn oldest_first(hub: &Hub, arm: &Computer) -> Vec<String> {
    let all = SandboxListParams::default();
    let list = async |client: ServerClient| client.list(&all).await;
    let mut listed = hub.services.arms.ask_sandcrab(&arm.id, list).await.unwrap();
    listed.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    listed.into_iter().map(|made| made.sandbox_id).collect()
}

#[tokio::test]
async fn an_open_lets_ssh_in_and_a_remove_takes_the_keys_away() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let opened = turn.open("Studio", "build").await;
    let host = format!("build.{}.arm", arm.id);
    assert_eq!(opened["host"], json!(host), "{opened}");
    // On GitHub the tests run as another user than the one with id 1000.
    if rustix::process::getuid().as_raw() == 1000 {
        let commands = opened["commands"].to_string();
        let copies = format!("rsync -a ./ {host}:");
        assert!(commands.contains(&copies), "{commands}");
    } else {
        assert!(opened["no_ssh"].is_string(), "{opened}");
    }

    let ssh = space.home(&hub).join(".ssh");
    let (public, known) = (format!("{host}.pub"), format!("{host}.known_hosts"));
    let shared = ["config", "polvo_arms", "polvo_ssh.py"].map(String::from);
    let mut all = [
        shared.as_slice(),
        &[host.clone(), public.clone(), known.clone()],
    ]
    .concat();
    all.sort();
    assert_eq!(files(&space.home(&hub)), all);
    assert_eq!(mode(&ssh), 0o700);
    for file in &all {
        assert_eq!(mode(&ssh.join(file)), 0o600, "{file}");
    }
    // The private half is in no answer, and the space's folder has nothing of it.
    let private = read(ssh.join(&host));
    let secret = private.lines().nth(1).unwrap();
    assert!(!opened.to_string().contains(secret));
    let root = hub.data.path().join("spaces/a");
    let found = std::process::Command::new("grep")
        .arg("-rqF")
        .arg(secret)
        .arg(root)
        .status();
    assert_eq!(found.unwrap().code(), Some(1));

    let sandbox = oldest_first(&hub, &arm).await.remove(0);
    let keys = arm.programs.keys(&sandbox);
    assert_eq!((mode(&keys), mode(&keys.join("host_key"))), (0o700, 0o600));
    assert_eq!(read(keys.join("authorized_keys")), read(ssh.join(&public)));
    let host_key = read(keys.join("host_key.pub"));
    let host_key = host_key.rsplit_once(' ').unwrap().0;
    assert!(read(ssh.join(&known)).starts_with(&format!("workbench {host_key}")));

    let port = space.ssh_port(&hub, "polvo").await.unwrap();
    let (answer, mut sshd) = knock(&port, format!("{host}\n").as_bytes()).await;
    assert_eq!(answer, "");
    assert_eq!(read_line(&mut sshd).await, format!("in {sandbox}"));
    sshd.write_all(b"both ways\n").await.unwrap();
    assert_eq!(read_line(&mut sshd).await, "both ways");
    drop(sshd);
    nothing_runs(&arm).await;

    // All that keeps the key the only way in.
    let started = arm.programs.started.lock().unwrap()[0].clone();
    let argv = started["argv"].to_string();
    for option in [
        "DisableForwarding=yes",
        "PasswordAuthentication=no",
        "KbdInteractiveAuthentication=no",
        "PermitRootLogin=no",
        "PLAYWRIGHT_BROWSERS_PATH=/opt/ms-playwright",
    ] {
        assert!(argv.contains(option), "{argv}");
    }
    assert_eq!(argv.matches("SetEnv=").count(), 1);
    let variables = started["env"].as_object().unwrap().keys();
    assert_eq!(variables.collect::<Vec<_>>(), ["HOME", "PATH"]);

    assert_eq!(turn.remove("Studio", "build").await["removed"], true);
    assert_eq!(files(&space.home(&hub)), shared);
    let (answer, _) = knock(&port, format!("{host}\n").as_bytes()).await;
    assert!(
        answer.starts_with("The space has no such workbench."),
        "{answer}"
    );
}

#[tokio::test]
async fn an_open_repairs_what_is_missing_and_a_new_workbench_has_new_keys() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let host = open(&turn, "build").await;
    let ssh = space.home(&hub).join(".ssh");
    let both = || {
        let known = read(ssh.join(format!("{host}.known_hosts")));
        (read(ssh.join(&host)), known)
    };
    let first = both();
    open(&turn, "build").await;
    assert_eq!(
        both(),
        first,
        "another open changes nothing for who is connected"
    );

    let sandbox = oldest_first(&hub, &arm).await.remove(0);
    let keys = arm.programs.keys(&sandbox);
    // A public half that is no longer the one of the key would keep `ssh` out.
    let public = ssh.join(format!("{host}.pub"));
    let whole = read(public.clone());
    std::fs::write(&public, "ssh-ed25519 garbled\n").unwrap();
    open(&turn, "build").await;
    assert_eq!((both(), read(public)), (first.clone(), whole.clone()));
    assert_eq!(read(keys.join("authorized_keys")), whole);

    std::fs::remove_file(ssh.join(&host)).unwrap();
    open(&turn, "build").await;
    let second = both();
    assert_ne!(second.0, first.0);
    assert_eq!(second.1, first.1);
    let public = read(ssh.join(format!("{host}.pub")));
    assert_eq!(read(keys.join("authorized_keys")), public);

    std::fs::remove_dir_all(&keys).unwrap();
    open(&turn, "build").await;
    let third = both();
    assert_eq!(third.0, second.0);
    assert_ne!(third.1, second.1);

    // It is lost, and the space knows only when it opens the name again.
    let destroy = async |client: ServerClient| client.destroy(&sandbox).await;
    (hub.services.arms.ask_sandcrab(&arm.id, destroy).await).unwrap();
    assert_eq!(turn.open("Studio", "build").await["new"], true);
    let fourth = both();
    assert_ne!(fourth.0, third.0);
    assert_ne!(fourth.1, third.1);

    // An agent of the space made its `.ssh` a link to somewhere on the hub.
    let elsewhere = tempfile::TempDir::new().unwrap();
    std::fs::remove_dir_all(&ssh).unwrap();
    std::os::unix::fs::symlink(elsewhere.path(), &ssh).unwrap();
    let refused = turn.open("Studio", "build").await;
    assert!(
        says(&refused).contains("must be a folder, not a link"),
        "{refused}"
    );
    assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

/// Sandcrab before 0.5.5 built an image that has `ssh-keygen` and no `sshd`.
#[tokio::test]
async fn an_arm_with_an_old_image_says_so_and_keeps_no_workbench_of_it() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let old_image = |old| arm.programs.old_image.store(old, Ordering::SeqCst);
    let says_so = |answer: &Value| {
        assert_eq!(answer["error"], "workbench_failed", "{answer}");
        assert!(says(answer).contains("has no SSH server"), "{answer}");
        let build = "\"${SANDCRAB_HOME:-$HOME/.sandcrab}/dist/current/templates/build.sh\" base";
        assert!(says(answer).contains(build), "{answer}");
        assert!(answer["commands"].is_null(), "{answer}");
        assert_eq!(answer["workbenches"], json!([]));
    };
    old_image(true);
    says_so(&turn.open("Studio", "build").await);
    assert!(oldest_first(&hub, &arm).await.is_empty());
    let shared = ["config", "polvo_arms", "polvo_ssh.py"];
    let left = files(&space.home(&hub));
    assert!(left.iter().all(|file| shared.contains(&file.as_str())));

    // One that is there already is not in the way of the next either.
    old_image(false);
    open(&turn, "build").await;
    old_image(true);
    says_so(&turn.open("Studio", "build").await);

    old_image(false);
    assert_eq!(turn.open("Studio", "build").await["new"], true);
}

/// Agents have files in it, so only a missing SSH server may cost a workbench.
#[tokio::test]
async fn a_set_up_that_fails_leaves_the_workbench() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    open(&turn, "build").await;
    let made = oldest_first(&hub, &arm).await;

    // The set-up writes the key to a file of this name, and cannot.
    let in_the_way = arm.programs.keys(&made[0]).join("new");
    std::fs::create_dir(&in_the_way).unwrap();
    let failed = turn.open("Studio", "build").await;
    assert!(says(&failed).contains("could not be set up"), "{failed}");
    assert_eq!(failed["workbenches"], json!(["build"]));
    assert_eq!(oldest_first(&hub, &arm).await, made);

    std::fs::remove_dir(&in_the_way).unwrap();
    assert_eq!(turn.open("Studio", "build").await["new"], false);
}

#[tokio::test]
async fn the_port_leads_only_to_a_workbench_of_the_turns_own_space() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let (ours, theirs) = (Space::add(&hub, "a").await, Space::add(&hub, "b").await);
    let host = open(&ours.turn(&bridge, "polvo").await, "build").await;
    open(&theirs.turn(&bridge, "polvo").await, "check").await;

    // With the key of the first space in its home, the second still has no such workbench.
    let own = ours.ssh_port(&hub, "polvo").await.unwrap();
    let other = theirs.ssh_port(&hub, "polvo").await.unwrap();
    let key = |space: &Space| space.home(&hub).join(".ssh").join(&host);
    std::fs::copy(key(&ours), key(&theirs)).unwrap();
    let (answer, _) = knock(&other, format!("{host}\n").as_bytes()).await;
    assert!(
        answer.starts_with("The space has no such workbench."),
        "{answer}"
    );

    let no_host = "This is no host of a workbench.";
    let id = arm.id.as_str();
    for (line, why) in [
        (
            format!("check.{id}.arm"),
            "The space has no such workbench.",
        ),
        ("build.other.arm".to_string(), "the hub has no such arm"),
        ("build..arm".to_string(), "the hub has no such arm"),
        (format!("../build.{id}.arm"), no_host),
        (format!("...{id}.arm"), no_host),
        (format!(".{id}.arm"), no_host),
        (format!("build.{id}"), no_host),
        (format!("BUILD.{id}.arm"), no_host),
        (String::new(), no_host),
        ("..".to_string(), no_host),
        ("\u{1b}[2J".to_string(), no_host),
        ("a".repeat(10_000), no_host),
    ] {
        let (answer, _) = knock(&own, format!("{line}\n").as_bytes()).await;
        assert!(answer.starts_with(why), "{line:?}: {answer}");
    }
    let (answer, _) = knock(&own, b"\xff\n").await;
    assert_eq!(answer, no_host);

    // One that says nothing is not kept.
    let (hub_end, mut silent) = duplex(1024);
    (own.answer)(hub_end);
    pass(11).await;
    assert_eq!(read_line(&mut silent).await, "No host was named.");
    let (hub_end, gone) = duplex(1024);
    (own.answer)(hub_end);
    drop(gone);
    assert!(arm.programs.started.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_turn_has_the_port_only_when_the_hub_has_an_arm() {
    let hub = Hub::start().await;
    let space = Space::add(&hub, "a").await;
    assert!(space.ssh_port(&hub, "polvo").await.is_none());
    let mut arm = Computer::join(&hub, &hub.url).await;
    assert!(space.ssh_port(&hub, "polvo").await.is_some());
    // It can come back while the turn runs.
    arm.program.abort();
    let _ = (&mut arm.program).await;
    assert!(space.ssh_port(&hub, "polvo").await.is_some());
}

#[tokio::test]
async fn a_chat_from_outside_and_a_space_without_network_have_no_way_in() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let host = open(&turn, "build").await;

    let path = format!("/spaces/{}", space.id);
    let network = async |on: bool| {
        let body = json!({ "network": on });
        let (status, body) = hub.owner_sends(Method::PATCH, &path, Some(body)).await;
        assert!(status.is_success(), "{body}");
    };
    network(false).await;
    assert!(space.ssh_port(&hub, "polvo").await.is_none());
    let refused = turn.open("Studio", "check").await;
    assert_eq!(refused["error"], "network_off", "{refused}");
    network(true).await;

    // Nobody knows if the network is on in a file that cannot be read.
    let file = hub.data.path().join("spaces/a/space.yaml");
    let whole = read(file.clone());
    std::fs::write(&file, "network: [").unwrap();
    let refused = turn.open("Studio", "check").await;
    assert_eq!(refused["error"], "invalid_space", "{refused}");
    assert!(says(&refused).contains("space.yaml"), "{refused}");
    std::fs::write(&file, whole).unwrap();

    // The message comes while the turn runs, which had the port from its start.
    let port = space.ssh_port(&hub, "polvo").await.unwrap();
    space.hear_from_outside(&hub);
    let (answer, _) = knock(&port, format!("{host}\n").as_bytes()).await;
    assert_eq!(
        answer,
        "A chat with a message from outside has no way to a workbench."
    );
    assert!(space.ssh_port(&hub, "polvo").await.is_none());
    assert_eq!(arm.started(), 1);
    assert!(arm.programs.started.lock().unwrap().is_empty());
}

#[tokio::test]
async fn of_two_workbenches_of_one_name_every_open_and_every_ssh_reach_the_oldest() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let host = open(&turn, "build").await;
    let line = format!("{host}\n");
    let port = space.ssh_port(&hub, "polvo").await.unwrap();
    // As a connection that broke at the wrong moment leaves them.
    let labels = [
        ("polvo.space", space.id.as_str()),
        ("polvo.workbench", "build"),
    ];
    let twin = SandboxCreate {
        labels: labels.map(|(key, value)| (key.into(), value.into())).into(),
        user: Some("1000:1000".into()),
        ..SandboxCreate::new("general")
    };
    for _ in 0..2 {
        sleep(Duration::from_millis(5)).await;
        let create = async |client: ServerClient| client.create(&twin).await;
        (hub.services.arms.ask_sandcrab(&arm.id, create).await).unwrap();
    }
    let made = oldest_first(&hub, &arm).await;
    for _ in 0..3 {
        let opened = turn.open("Studio", "build").await;
        assert_eq!(
            (&opened["new"], &opened["workbenches"]),
            (&json!(false), &json!(["build"]))
        );
        let (_, mut sshd) = knock(&port, line.as_bytes()).await;
        assert_eq!(read_line(&mut sshd).await, format!("in {}", made[0]));
    }
    assert!(!arm.programs.keys(&made[1]).exists());

    // An image without an SSH server costs only the one that was looked at.
    arm.programs.old_image.store(true, Ordering::SeqCst);
    let refused = turn.open("Studio", "build").await;
    assert!(says(&refused).contains("has no SSH server"), "{refused}");
    assert_eq!(oldest_first(&hub, &arm).await, made[1..]);
    arm.programs.old_image.store(false, Ordering::SeqCst);

    // Without the oldest, an open lets the agents into the next.
    open(&turn, "build").await;
    let (_, mut sshd) = knock(&port, line.as_bytes()).await;
    assert_eq!(read_line(&mut sshd).await, format!("in {}", made[1]));
    assert_eq!(turn.remove("Studio", "build").await["removed"], true);
    assert!(oldest_first(&hub, &arm).await.is_empty());
}

#[tokio::test]
async fn the_65th_connection_is_refused_in_words_and_each_ends_with_its_ssh() {
    let hub = Hub::start().await;
    let mut arm = Computer::join(&hub, &hub.url).await;
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let host = format!("{}\n", open(&turn, "build").await);
    let port = space.ssh_port(&hub, "polvo").await.unwrap();
    let mut connections = Vec::new();
    for _ in 0..64 {
        let (answer, sshd) = knock(&port, host.as_bytes()).await;
        assert_eq!(answer, "");
        connections.push(sshd);
    }
    let why =
        "The workbench has 64 SSH connections, as many as it can have. End one of them first.";
    assert_eq!(knock(&port, host.as_bytes()).await.0, why);
    // The arm still answers: another workbench can be opened.
    assert_eq!(says(&turn.open("Studio", "build").await), why);
    let other = format!("{}\n", open(&turn, "check").await);
    assert_eq!(knock(&port, other.as_bytes()).await.0, "");

    connections.clear();
    nothing_runs(&arm).await;
    assert_eq!(knock(&port, host.as_bytes()).await.0, "");

    // One that reads nothing is ended with the arm's connection too.
    let (_, mut sshd) = knock(&port, host.as_bytes()).await;
    let flood = vec![b'x'; 64 * 1024];
    let mut taken = 0;
    while timeout(Duration::from_millis(500), sshd.write_all(&flood))
        .await
        .is_ok()
    {
        taken += flood.len();
        assert!(taken < 16 * 1024 * 1024, "nothing holds the sender back");
    }
    arm.program.abort();
    let _ = (&mut arm.program).await;
    let mut rest = Vec::new();
    let ending = timeout(Duration::from_secs(40), sshd.read_to_end(&mut rest)).await;
    ending.expect("the connection goes on").unwrap();
}

/// `ssh build.arm`, which `polvo_ssh.py` connects to this port. It keeps the connection, as in a
/// turn, and then `ssh` hides what the script itself prints.
fn through_the_script(listener: &TcpListener) -> Command {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/arms/polvo_ssh.py");
    let port = listener.local_addr().unwrap().port();
    let mut ssh = Command::new("ssh");
    ssh.args(["-F", "/dev/null", "-o", "ProxyUseFdpass=yes"])
        .args(["-o", "ControlMaster=auto", "-o", "ControlPersist=yes"])
        .args(["-o", &format!("ControlPath=/tmp/polvo-test-{port}")])
        .args(["-o", &format!("ProxyCommand=python3 {script} %n {port}")])
        .args(["build.arm", "true"])
        .stdin(Stdio::null());
    ssh
}

/// Takes a connection of `polvo_ssh.py` to `build.arm` and closes it without a word. What was sent
/// and not read makes that a reset.
async fn close_the_next(listener: &TcpListener, reads_the_host: bool) {
    let (mut connection, _) = listener.accept().await.unwrap();
    connection.readable().await.unwrap();
    if reads_the_host {
        let mut host = [0; 10];
        connection.read_exact(&mut host).await.unwrap();
    }
}

/// A sandbox also closes what comes while 32 connections wait for the hub, which is over at once.
#[tokio::test]
async fn a_connection_that_a_burst_closed_is_tried_again() {
    if installed("ssh").is_none() {
        eprintln!("not tried: it needs ssh here");
        return;
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut ssh = through_the_script(&listener);
    let ran = ssh.output();
    let answers = async {
        close_the_next(&listener, true).await;
        close_the_next(&listener, false).await;
        let (mut connection, _) = listener.accept().await.unwrap();
        connection
            .write_all(b"The hub's own words.\n")
            .await
            .unwrap();
        let _ = connection.read_to_end(&mut Vec::new()).await;
    };
    let answered = timeout(Duration::from_secs(20), async {
        tokio::join!(ran, answers)
    });
    let (ran, ()) = answered.await.unwrap();
    let why = text(&ran.unwrap().stderr);
    assert!(why.contains(": The hub's own words."), "{why}");
}

/// A sandbox closes the 65th connection of a turn itself, so no hub is there to say why.
#[tokio::test]
async fn a_connection_that_is_closed_without_a_word_gets_a_sentence() {
    if installed("ssh").is_none() {
        eprintln!("not tried: it needs ssh here");
        return;
    }
    for reads_the_host in [false, true] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut ssh = through_the_script(&listener);
        let ran = ssh.output();
        let ran = tokio::select! {
            ran = ran => ran.unwrap(),
            () = async { loop { close_the_next(&listener, reads_the_host).await } } => unreachable!(),
        };
        let why = text(&ran.stderr);
        assert!(!ran.status.success(), "{ran:?}");
        assert!(
            why.contains("A turn has at most 64 SSH connections"),
            "{why}"
        );
    }
}

/// What `ssh` and `sshd` say to each other, on a computer that has both.
struct Client {
    config: PathBuf,
    host: String,
}

/// For a call that must have a connection of its own.
const ALONE: [&str; 2] = ["-o", "ControlPath=none"];

impl Client {
    /// In a sandbox `~` is the space's home, `/tmp` is the chat's, and the port is there. Here none
    /// of it is.
    async fn start(hub: &Hub, space: &Space, host: &str) -> Self {
        let port = space.ssh_port(hub, "polvo").await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let here = listener.local_addr().unwrap().port();
        let of_the_turn = format!(" {}\n", port.port);
        tokio::spawn(async move {
            loop {
                let (mut ssh, _) = listener.accept().await.unwrap();
                let (ours, mut theirs) = duplex(64 * 1024);
                (port.answer)(ours);
                tokio::spawn(async move { copy_bidirectional(&mut ssh, &mut theirs).await });
            }
        });
        let ssh = space.home(hub).join(".ssh");
        let data = hub.data.path();
        let config = read(ssh.join("polvo_arms"))
            .replace("/tmp/", &format!("{}/", data.display()))
            .replace("~/.ssh", ssh.to_str().unwrap())
            .replace(&of_the_turn, &format!(" {here}\n"))
            .replace("  User sandcrab\n", "");
        // What an agent may have in its own config, which comes second.
        let own = "Host *\n  ControlPath ~/.ssh/shared\n  ControlPersist no\n";
        let client = Self {
            config: data.join("ssh_config"),
            host: host.to_string(),
        };
        std::fs::write(&client.config, config + own).unwrap();
        client
    }

    async fn ssh(&self, options: &[&str], command: &str) -> Output {
        let mut ssh = Command::new("ssh");
        ssh.arg("-F").arg(&self.config).args(options);
        let running = ssh
            .arg(&self.host)
            .arg(command)
            .stdin(Stdio::null())
            .output();
        timeout(Duration::from_secs(20), running)
            .await
            .unwrap()
            .unwrap()
    }
}

fn installed(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap();
    std::env::split_paths(&path)
        .chain(["/usr/sbin".into()])
        .map(|folder| folder.join(name))
        .find(|file| file.is_file())
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_string()
}

#[tokio::test]
async fn a_real_ssh_trusts_only_the_host_key_and_gets_nothing_but_a_session() {
    let (Some(sshd), Some(_)) = (installed("sshd"), installed("ssh")) else {
        eprintln!("not tried: it needs ssh and sshd here");
        return;
    };
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    *arm.programs.sshd.lock().unwrap() = Some(sshd);
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let turn = space.turn(&bridge, "polvo").await;
    let host = open(&turn, "build").await;

    let client = Client::start(&hub, &space, &host).await;
    let ssh = space.home(&hub).join(".ssh");

    let shown = "printf '%s ' $PLAYWRIGHT_BROWSERS_PATH ${POLVO_TOOLS_URL-none} ${SSH_AUTH_SOCK-none}; echo err >&2; exit 7";
    let ran = client.ssh(&[&ALONE[..], &["-A"]].concat(), shown).await;
    assert_eq!(text(&ran.stdout), "/opt/ms-playwright none none", "{ran:?}");
    assert_eq!(
        (text(&ran.stderr), ran.status.code()),
        ("err".into(), Some(7))
    );

    let to = [&ALONE[..], &["-W", "127.0.0.1:22"]].concat();
    let refused = client.ssh(&to, "").await;
    let why = text(&refused.stderr);
    assert!(why.contains("administratively prohibited"), "{why}");
    let refused = client
        .ssh(
            &[&ALONE[..], &["-o", "PubkeyAuthentication=no"]].concat(),
            "id",
        )
        .await;
    let why = text(&refused.stderr);
    assert!(why.ends_with("Permission denied (publickey)."), "{why}");

    // `ssh` is killed while its command runs.
    let mut long = Command::new("ssh");
    long.arg("-F")
        .arg(&client.config)
        .args(ALONE)
        .arg(&client.host)
        .arg("sleep 300");
    let mut long = long
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    while arm.programs.running() == 0 {
        sleep(Duration::from_millis(10)).await;
    }
    long.kill().await.unwrap();
    nothing_runs(&arm).await;

    // Another host key in the workbench: `ssh` says so and does not go in.
    let sandbox = oldest_first(&hub, &arm).await.remove(0);
    std::fs::remove_dir_all(arm.programs.keys(&sandbox)).unwrap();
    let known = ssh.join(format!("{}.known_hosts", client.host));
    let trusted = read(known.clone());
    open(&turn, "build").await;
    std::fs::write(&known, trusted).unwrap();
    let refused = client.ssh(&ALONE, "id").await;
    let why = text(&refused.stderr);
    assert!(why.contains("Host key verification failed."), "{why}");
    assert_eq!(text(&refused.stdout), "");

    turn.remove("Studio", "build").await;
    let refused = client.ssh(&[], "id").await;
    let why = text(&refused.stderr);
    assert!(why.contains("The space has no such workbench."), "{why}");
}

#[tokio::test]
async fn the_calls_of_a_turn_share_a_connection_and_none_fails_when_it_is_full() {
    let (Some(sshd), Some(_)) = (installed("sshd"), installed("ssh")) else {
        eprintln!("not tried: it needs ssh and sshd here");
        return;
    };
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    *arm.programs.sshd.lock().unwrap() = Some(sshd);
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let space = Space::add(&hub, "a").await;
    let host = open(&space.turn(&bridge, "polvo").await, "build").await;
    let client = Client::start(&hub, &space, &host).await;
    let connections = || arm.programs.started.lock().unwrap().len();

    for _ in 0..3 {
        let ran = client.ssh(&[], "echo in; exit 7").await;
        assert_eq!(
            (text(&ran.stdout), ran.status.code()),
            ("in".into(), Some(7))
        );
    }
    // More than the 10 that `sshd` takes by itself.
    let at_once = async |calls: usize| {
        let calls = (0..calls).map(|_| client.ssh(&[], "echo in; sleep 2"));
        let ended = futures_util::future::join_all(calls).await;
        for ran in &ended {
            assert_eq!(text(&ran.stdout), "in", "{ran:?}");
            assert!(ran.status.success(), "{ran:?}");
        }
        ended
    };
    for ran in at_once(30).await {
        assert_eq!(text(&ran.stderr), "");
    }
    assert_eq!(connections(), 1);
    // The rest get connections of their own.
    at_once(70).await;
    assert!(connections() > 1);
}

#[tokio::test]
async fn a_shared_connection_ends_with_its_arm_and_with_a_message_from_outside() {
    let (Some(sshd), Some(_)) = (installed("sshd"), installed("ssh")) else {
        eprintln!("not tried: it needs ssh and sshd here");
        return;
    };
    let hub = Hub::start().await;
    let mut arm = Computer::join(&hub, &hub.url).await;
    *arm.programs.sshd.lock().unwrap() = Some(sshd);
    let bridge = ToolsBridge::start(&hub.services).await.unwrap();
    let (space, other) = (Space::add(&hub, "a").await, Space::add(&hub, "b").await);
    let turn = space.turn(&bridge, "polvo").await;
    let host = open(&turn, "build").await;
    let client = Client::start(&hub, &space, &host).await;
    let works = async |client: &Client| {
        let ran = client.ssh(&[], "echo in").await;
        assert_eq!(text(&ran.stdout), "in", "{ran:?}");
    };
    // `ssh` waits 20 seconds at most, or this fails.
    let refused = async |client: &Client, why: &str| {
        let ran = client.ssh(&[], "echo in").await;
        assert_eq!(text(&ran.stdout), "", "{ran:?}");
        assert!(text(&ran.stderr).contains(why), "{ran:?}");
    };

    works(&client).await;
    // The message comes while the turn runs and has a connection.
    space.hear_from_outside(&hub);
    nothing_runs(&arm).await;
    refused(&client, "A chat with a message from outside").await;

    let host = open(&other.turn(&bridge, "polvo").await, "build").await;
    let client = Client::start(&hub, &other, &host).await;
    works(&client).await;
    arm.program.abort();
    let _ = (&mut arm.program).await;
    refused(&client, "is offline").await;
}
