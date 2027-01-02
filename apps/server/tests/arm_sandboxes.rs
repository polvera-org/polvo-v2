//! The hub opens sandboxes on an arm. The arm runs the real server of Sandcrab with the settings it
//! always has. Only the sandboxes are stand-ins, which Sandcrab makes for tests: no Docker here.

mod support;

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use polvo::arms::{VERSION, run_arm_as};
use polvo::config::ArmConfig;
use polvo::types::ArmId;
use reqwest::Method;
use sandcrab_core::testing::{FakeBackend, FakeEvent, MockProcesses};
use sandcrab_sdk::core::{ProcessEvent, ProcessOutput, ProcessStdin};
use sandcrab_sdk::protocol::api::{
    ProcessSpawnParams, SandboxCreate, SandboxInfo, SandboxListParams,
};
use sandcrab_sdk::protocol::{ProcessOpenParams, StdinMode};
use sandcrab_sdk::server_client::ServerClient;
use sandcrab_sdk::{SandboxId, Sandcrab};
use serde_json::{Value, json};
use support::arms::{Computer, online};
#[cfg(target_os = "linux")]
use support::arms::{TEMPLATE, write_template};
use support::hub::{Hub, RunningArm, Way, arm_command, pass};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::time::{sleep, timeout};

/// A sandbox as the hub will ask for one.
fn workbench() -> SandboxCreate {
    SandboxCreate {
        user: Some("1000:1000".into()),
        ttl_secs: Some(None),
        ..SandboxCreate::new("general")
    }
}

async fn create(hub: &Hub, arm: &ArmId) -> SandboxInfo {
    let call = async |client: ServerClient| client.create(&workbench()).await;
    hub.services.arms.ask_sandcrab(arm, call).await.unwrap()
}

async fn list(hub: &Hub, arm: &ArmId) -> Vec<String> {
    let all = SandboxListParams::default();
    let listed = hub
        .services
        .arms
        .ask_sandcrab(arm, async |client| client.list(&all).await);
    let listed = listed.await.unwrap().into_iter();
    listed.map(|sandbox| sandbox.sandbox_id).collect()
}

/// Runs a program of the stand-in, such as `echo`, which repeats its input.
async fn run(
    hub: &Hub,
    arm: &ArmId,
    sandbox: &str,
    argv: &[&str],
) -> (ProcessStdin, ProcessOutput) {
    let argv = argv.iter().map(|arg| arg.to_string()).collect();
    let params = ProcessSpawnParams {
        sandbox_id: sandbox.to_string(),
        open: ProcessOpenParams {
            stdin: StdinMode::Pipe,
            ..ProcessOpenParams::new(uuid::Uuid::new_v4().to_string(), argv)
        },
    };
    let running = hub
        .services
        .arms
        .ask_sandcrab(arm, async |client| client.spawn(&params).await);
    running.await.unwrap()
}

/// A connection to the arm's Sandcrab without its client: it sends what a hub should not.
struct Raw(UnixStream);

impl Raw {
    async fn open(hub: &Hub, arm: &ArmId) -> Self {
        Self::open_after(hub, arm, 0).await
    }

    /// Its first bytes take this many seconds to the arm.
    async fn open_after(hub: &Hub, arm: &ArmId, seconds: u64) -> Self {
        let stream = hub.services.arms.open_stream(arm).await.unwrap();
        pass(seconds).await;
        let (ours, theirs) = UnixStream::pair().unwrap();
        tokio::spawn(stream.join(theirs));
        let mut raw = Self(ours);
        let hello = json!({ "client": "test", "api_version": "1.0" });
        let hello = raw.ask("server.hello", hello).await;
        assert!(hello["result"].is_object(), "{hello}");
        raw
    }

    async fn ask(&mut self, method: &str, params: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let request = request.to_string();
        self.0.write_u32(request.len() as u32).await.unwrap();
        self.0.write_all(request.as_bytes()).await.unwrap();
        let answer = async {
            let mut answer = vec![0; self.0.read_u32().await.unwrap() as usize];
            self.0.read_exact(&mut answer).await.unwrap();
            serde_json::from_slice(&answer).unwrap()
        };
        timeout(Duration::from_secs(10), answer).await.unwrap()
    }
}

#[tokio::test]
async fn the_hub_runs_a_program_in_a_sandbox_on_an_arm() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;

    let sandbox = create(&hub, &arm.id).await.sandbox_id;
    assert_eq!(list(&hub, &arm.id).await, std::slice::from_ref(&sandbox));
    let (mut input, mut output) = run(&hub, &arm.id, &sandbox, &["echo"]).await;
    // Every byte, so that a text or a line is not what passes.
    let sent: Vec<u8> = (0..=255).cycle().take(200_000).collect();
    let (_, (said, code)) = tokio::join!(
        async {
            input.write(&sent).await.unwrap();
            input.close().await.unwrap();
        },
        async {
            let (mut said, mut code) = (Vec::new(), None);
            while let Some(event) = output.next().await.unwrap() {
                match event {
                    ProcessEvent::Stdout(bytes) => said.extend_from_slice(&bytes),
                    ProcessEvent::Exit(exit) => code = exit.code,
                    ProcessEvent::Stderr(_) => {}
                }
            }
            (said, code)
        }
    );
    assert!(said == sent, "{} of {} bytes", said.len(), sent.len());
    assert_eq!(code, Some(0));

    let destroy = |client: ServerClient| {
        let sandbox = sandbox.clone();
        async move { client.destroy(&sandbox).await }
    };
    assert!(
        hub.services
            .arms
            .ask_sandcrab(&arm.id, destroy)
            .await
            .unwrap()
    );
    assert!(list(&hub, &arm.id).await.is_empty());
    assert_eq!((arm.started(), arm.ended()), (1, 1));
}

/// The arm passes on every request unread, so its server must refuse these by itself.
#[tokio::test]
async fn an_arm_refuses_a_mount_root_another_user_and_too_many_or_too_large_sandboxes() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let mut raw = Raw::open(&hub, &arm.id).await;
    let own = arm.folder.path().to_str().unwrap();
    let with = |field: &str, value: Value| {
        let mut create = json!({ "template": "general", "user": "1000:1000" });
        create[field] = value;
        create
    };

    for (create, why) in [
        (
            with("mounts", json!([{ "path": own, "mode": "ro" }])),
            "mount not allowed",
        ),
        (
            with("mounts", json!([{ "path": "/etc", "mode": "rw" }])),
            "mount not allowed",
        ),
        (
            with(
                "mounts",
                json!([{ "path": "/etc", "mode": "ro", "delivery": "synced" }]),
            ),
            "",
        ),
        (with("user", json!("0:0")), "has uid or gid 0"),
        (with("user", json!("0:1000")), "has uid or gid 0"),
        (with("user", json!("1000:0")), "has uid or gid 0"),
        (with("user", json!("4242:1000")), "uid 4242 is not"),
        (with("user", json!("1000:4242")), "gid 4242 is not"),
        (
            with("resources", json!({ "vcpu": 3 })),
            "at most 2 CPUs per sandbox",
        ),
        (
            with("resources", json!({ "memory_mb": 5120 })),
            "at most 4096 MB of memory per sandbox",
        ),
    ] {
        let answer = raw.ask("sandbox.create", create.clone()).await;
        let said = answer["error"]["message"].as_str().unwrap_or_default();
        assert!(!said.is_empty() && said.contains(why), "{create}: {answer}");
    }
    assert_eq!(arm.started(), 0);

    let largest = with("resources", json!({ "vcpu": 2, "memory_mb": 4096 }));
    for _ in 0..4 {
        let answer = raw.ask("sandbox.create", largest.clone()).await;
        assert!(answer["result"].is_object(), "{answer}");
    }
    let refused = hub
        .services
        .arms
        .ask_sandcrab(&arm.id, async |client| client.create(&workbench()).await);
    let refused = refused.await.unwrap_err().to_string();
    assert_eq!(
        refused,
        "the arm `Studio`: limit exceeded: at most 4 sandboxes"
    );
    assert_eq!(arm.started(), 4);
}

#[tokio::test]
async fn a_slow_link_does_not_fail_a_call() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    // Sandcrab itself waits 2 seconds for the first bytes of a connection.
    Raw::open_after(&hub, &arm.id, 8).await;
}

#[tokio::test]
async fn a_sandbox_that_the_arm_fails_to_remove_is_an_error_with_the_arms_name() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let sandbox = create(&hub, &arm.id).await.sandbox_id;
    arm.sandboxes.fail_destroy.store(true, Ordering::SeqCst);
    let destroyed = hub
        .services
        .arms
        .ask_sandcrab(&arm.id, async |client| client.destroy(&sandbox).await);
    let why = destroyed.await.unwrap_err().to_string();
    assert!(why.starts_with("the arm `Studio`: "), "{why}");
    assert!(why.contains("injected destroy failure"), "{why}");
}

/// The methods that the client does not have.
#[tokio::test]
async fn the_other_requests_reach_nothing_but_sandboxes() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let mut raw = Raw::open(&hub, &arm.id).await;
    let create = json!({ "template": "general", "forwards": [{ "guest_port": 80 }] });
    let sandbox = raw.ask("sandbox.create", create).await["result"]["sandbox_id"].clone();
    assert!(sandbox.is_string());

    // It has no synced folder, so nothing is written on the computer.
    let sync = json!({ "sandbox_id": sandbox, "on_conflict": "overwrite" });
    let synced = raw.ask("sandbox.sync", sync).await;
    assert_eq!(synced["result"]["mounts"], json!([]), "{synced}");
    // A test of the isolation would mount a folder and start two sandboxes past the limit.
    let tested = raw
        .ask("server.selftest", json!({ "template": "general" }))
        .await;
    assert_eq!(tested["result"]["ok"], false, "{tested}");
    // A port of the sandbox leads to who asked, which is the hub.
    let served = raw
        .ask("forward.serve", json!({ "sandbox_id": sandbox }))
        .await;
    assert_eq!(served["result"]["ports"], json!([80]), "{served}");
    let unknown = raw.ask("host.exec", json!({ "argv": ["id"] })).await;
    assert!(unknown["error"].is_object(), "{unknown}");
    assert_eq!(arm.started(), 1);

    let labels = json!({ "labels": { "no": "such" } });
    raw.ask("sandbox.destroy_by_label", labels).await;
    assert_eq!(arm.ended(), 0);
}

#[tokio::test]
async fn only_the_owner_of_the_computer_can_open_the_socket_and_the_state_is_the_arms_own() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let folder = arm.folder.path().join("polvo-arm");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&folder.join("run")), 0o700);
    assert_eq!(mode(&folder.join("run/sandcrab.sock")), 0o600);
    assert!(folder.join("sandcrab").is_dir());
}

#[tokio::test]
async fn an_offline_arm_fails_at_once_and_its_sandbox_outlives_the_connection() {
    let (mut way, hub) = Way::open().await;
    let arm = Computer::join(&hub, &way.url).await;
    let sandbox = create(&hub, &arm.id).await.sandbox_id;
    let (_input, mut output) = run(&hub, &arm.id, &sandbox, &["sleep"]).await;

    way.cut().await;
    let ended = timeout(Duration::from_secs(5), output.next()).await;
    assert!(!matches!(ended.unwrap(), Ok(Some(_))), "the output goes on");
    for _ in 0..500 {
        if hub.arms().await[0]["state"] == "offline" {
            break;
        }
        sleep(Duration::from_millis(10)).await;
    }
    let asked = Instant::now();
    let refused = hub
        .services
        .arms
        .ask_sandcrab(&arm.id, async |client| client.create(&workbench()).await);
    let refused = refused.await.unwrap_err().to_string();
    assert_eq!(refused, "the arm `Studio` is offline");
    assert!(asked.elapsed() < Duration::from_secs(1));

    way.restore().await;
    online(&hub).await;
    assert_eq!(list(&hub, &arm.id).await, std::slice::from_ref(&sandbox));
    // The program ended with its stream.
    let processes = program_of(&arm, &sandbox);
    until(|| processes.live() == 0).await;
}

fn program_of(arm: &Computer, sandbox: &str) -> Arc<MockProcesses> {
    let id = SandboxId(sandbox.parse().unwrap());
    arm.sandboxes.mock_of(id).unwrap().processes
}

async fn until(done: impl Fn() -> bool) {
    let waiting = async {
        while !done() {
            sleep(Duration::from_millis(10)).await;
        }
    };
    let waited = timeout(Duration::from_secs(20), waiting).await;
    waited.expect("it did not happen in 20 seconds");
}

#[tokio::test]
async fn removing_an_arm_ends_its_streams_and_its_sandboxes() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let sandbox = create(&hub, &arm.id).await.sandbox_id;
    let (_input, mut output) = run(&hub, &arm.id, &sandbox, &["sleep"]).await;

    let (status, _) = hub
        .owner(Method::DELETE, &format!("/arms/{}", arm.id))
        .await;
    assert!(status.is_success());
    let ended = timeout(Duration::from_secs(5), output.next()).await;
    assert!(!matches!(ended.unwrap(), Ok(Some(_))), "the output goes on");
    let stopped = timeout(Duration::from_secs(20), arm.program).await;
    let why = stopped.unwrap().unwrap().unwrap_err().to_string();
    assert_eq!(why, "The hub removed this arm.");
    let events = arm.sandboxes.events();
    assert!(matches!(
        events[..],
        [FakeEvent::Spawned(_), FakeEvent::Destroyed(_)]
    ));
}

/// The most that the ends, the two sockets and the connections between them may hold.
const HELD_AT_MOST: u64 = 24 * 1024 * 1024;

#[tokio::test]
async fn a_slow_reader_makes_the_program_wait_and_loses_nothing() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let sandbox = create(&hub, &arm.id).await.sandbox_id;
    let size: usize = 64 * 1024 * 1024;
    let argv = ["emit", &size.to_string()];
    let (_input, mut output) = run(&hub, &arm.id, &sandbox, &argv).await;

    let processes = program_of(&arm, &sandbox);
    let written = || processes.stdout_written.load(Ordering::SeqCst);
    let mut before = 0;
    while written() > before || before == 0 {
        before = written();
        sleep(Duration::from_millis(500)).await;
    }
    assert!(before < HELD_AT_MOST, "{before} bytes are on their way");

    let (mut read, mut exit) = (0, None);
    while let Some(event) = output.next().await.unwrap() {
        match event {
            ProcessEvent::Stdout(bytes) => {
                let whole = bytes
                    .iter()
                    .zip(read..)
                    .all(|(byte, at)| *byte == (at % 251) as u8);
                assert!(whole, "wrong bytes after {read}");
                read += bytes.len();
            }
            ProcessEvent::Exit(ended) => exit = ended.code,
            ProcessEvent::Stderr(_) => {}
        }
    }
    assert_eq!((read, exit), (size, Some(0)));
}

#[tokio::test]
async fn a_program_that_takes_no_more_input_stops_when_its_caller_is_gone() {
    let hub = Hub::start().await;
    let arm = Computer::join(&hub, &hub.url).await;
    let sandbox = create(&hub, &arm.id).await.sandbox_id;
    let (mut input, output) = run(&hub, &arm.id, &sandbox, &["echo"]).await;
    // Nobody reads what it repeats, so in the end it reads no more either.
    let chunk = vec![7; 64 * 1024];
    let mut written = 0;
    while let Ok(taken) = timeout(Duration::from_millis(500), input.write(&chunk)).await {
        taken.unwrap();
        written += chunk.len() as u64;
        assert!(written < 2 * HELD_AT_MOST, "nothing makes the caller wait");
    }
    let processes = program_of(&arm, &sandbox);
    assert_eq!(processes.live(), 1);
    drop((input, output));
    until(|| processes.live() == 0).await;
}

#[tokio::test]
async fn an_arm_without_sandcrab_says_what_is_missing_and_stays_an_arm() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let code = hub.make_code().await;
    let args = ["--hub", &hub.url, "--code", &code, "--name", "Studio"];
    let running = RunningArm::start(&mut arm_command(computer.path(), &args)).await;
    let missing = "This computer cannot run sandboxes: Sandcrab is not installed. The arm looks \
                   again when it starts.";
    assert!(running.said.contains(missing), "{}", running.said);

    let id = online(&hub).await;
    let refused = hub
        .services
        .arms
        .ask_sandcrab(&id, async |client| client.create(&workbench()).await);
    let refused = refused.await.unwrap_err().to_string();
    assert_eq!(refused, format!("the arm `Studio` says: {missing}"));
    assert_eq!(online(&hub).await, id);
    // The page says it in the same words.
    let workbenches = hub.arms().await[0]["workbenches"].take();
    assert_eq!(workbenches, json!({ "missing": missing }));
}

#[tokio::test]
async fn an_arm_without_the_template_of_the_sandboxes_says_so() {
    let hub = Hub::start().await;
    let folder = TempDir::new().unwrap();
    let config = ArmConfig {
        command: None,
        hub: Some(hub.url.parse().unwrap()),
        code: Some(hub.make_code().await),
        name: Some("Studio".into()),
        data_dir: Some(folder.path().to_path_buf()),
    };
    tokio::spawn(run_arm_as(config, VERSION, |_| {
        Ok(Sandcrab::builder().backend(FakeBackend::shared_kernel()))
    }));
    let id = online(&hub).await;
    let refused = hub
        .services
        .arms
        .ask_sandcrab(&id, async |client| client.create(&workbench()).await);
    let refused = refused.await.unwrap_err().to_string();
    let missing = "the arm `Studio` says: This computer cannot run sandboxes: Sandcrab has no \
                   template `general`.";
    assert!(refused.starts_with(missing), "{refused}");
    let listed = hub.arms().await[0]["workbenches"]["missing"].take();
    let said = refused.strip_prefix("the arm `Studio` says: ").unwrap();
    assert_eq!(listed, said);
}

#[tokio::test]
async fn an_arm_connects_whatever_its_sandcrab_said() {
    let hub = Hub::start().await;
    let folder = TempDir::new().unwrap();
    let config = ArmConfig {
        command: None,
        hub: Some(hub.url.parse().unwrap()),
        code: Some(hub.make_code().await),
        name: Some("Studio".into()),
        data_dir: Some(folder.path().to_path_buf()),
    };
    tokio::spawn(run_arm_as(config, VERSION, |_| {
        let long = "é".repeat(100_000);
        anyhow::bail!("could not create /home/josé/.polvo:\r\n“denied” {long}")
    }));
    online(&hub).await;
    let listed = hub.arms().await[0]["workbenches"]["missing"].take();
    let listed = listed.as_str().unwrap();
    let start = "This computer cannot run sandboxes: could not create /home/josé/.polvo:“denied” é";
    assert!(listed.starts_with(start), "{listed}");
    let end = "é. The arm looks again when it starts.";
    assert!(listed.ends_with(end), "{listed}");
}

#[cfg(target_os = "linux")]
const NO_IMAGE: &str = "This computer cannot run sandboxes: the image of the sandboxes is missing \
    or is not the one that was built here. Build it with \
    `\"${SANDCRAB_HOME:-$HOME/.sandcrab}/dist/current/templates/build.sh\" base ts-dev general`. The \
    arm looks again when it starts.";

/// A Docker daemon that has this image, or none, and refuses to make anything. Returns what it was
/// asked to make.
#[cfg(target_os = "linux")]
fn stand_in_docker(socket: &Path, image_id: Option<&str>) -> Arc<std::sync::Mutex<Vec<Value>>> {
    use axum::Json;
    use axum::http::{StatusCode, Uri};

    let asked = Arc::<std::sync::Mutex<Vec<Value>>>::default();
    let (made, image) = (asked.clone(), image_id.map(|id| json!({ "Id": id })));
    let app = axum::Router::new().fallback(async move |uri: Uri, body: String| {
        let path = uri.path();
        if path.ends_with("/create") {
            let body = serde_json::from_str(&body).unwrap();
            made.lock().unwrap().push(body);
            let why = json!({ "message": "the stand-in makes nothing" });
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(why));
        }
        match path.rsplit_once('/').unwrap().1 {
            "version" => (StatusCode::OK, Json(json!({ "Version": "29.0.0" }))),
            "volumes" => (StatusCode::OK, Json(json!({ "Volumes": [] }))),
            "json" if path.ends_with("/containers/json") => (StatusCode::OK, Json(json!([]))),
            "json" if path.contains("/images/") && image.is_some() => {
                (StatusCode::OK, Json(image.clone().unwrap()))
            }
            _ => (
                StatusCode::NOT_FOUND,
                Json(json!({ "message": "not here" })),
            ),
        }
    });
    let listener = tokio::net::UnixListener::bind(socket).unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    asked
}

/// `polvo arm` on a computer with this image in its Docker and this pin of it. Returns also what
/// its Docker was asked to make.
#[cfg(target_os = "linux")]
async fn arm_on_docker(
    hub: &Hub,
    computer: &Path,
    image_id: Option<&str>,
    pin: Option<&str>,
) -> (RunningArm, Arc<std::sync::Mutex<Vec<Value>>>) {
    use std::os::unix::fs::PermissionsExt;

    use sandcrab_core::pins::PinStore;
    use sandcrab_core::{TemplateManifest, template::ImageArch};

    let sandcrab = computer.join("sandcrab");
    write_template(&sandcrab.join("templates"));
    let pins = sandcrab.join("template-pins");
    std::fs::create_dir(&pins).unwrap();
    if let Some(pin) = pin {
        let template = TemplateManifest::from_toml_str(TEMPLATE).unwrap();
        let adopted = PinStore::open(pins).adopt(&template, ImageArch::host().unwrap(), pin);
        adopted.unwrap();
    }
    // The first bytes of a static program, which is all that is read of it here.
    let crabd = sandcrab.join("dist/current/crabd");
    std::fs::create_dir_all(crabd.parent().unwrap()).unwrap();
    let mut program = [0; 64];
    program[..6].copy_from_slice(b"\x7fELF\x02\x01");
    program[16] = 2;
    program[54] = 56;
    program[18] = if cfg!(target_arch = "x86_64") {
        62
    } else {
        183
    };
    std::fs::write(&crabd, program).unwrap();
    std::fs::set_permissions(&crabd, std::fs::Permissions::from_mode(0o755)).unwrap();
    let docker = computer.join("docker.sock");
    let asked = stand_in_docker(&docker, image_id);

    let folder = computer.join("the-home-folder-of-alexandra");
    let code = hub.make_code().await;
    let args = ["--hub", &hub.url, "--code", &code, "--name", "Studio"];
    let mut command = arm_command(&folder, &args);
    command.env("SANDCRAB_HOME", &sandcrab);
    command.env("DOCKER_HOST", format!("unix://{}", docker.display()));
    (RunningArm::start(&mut command).await, asked)
}

/// GitHub runs this as uid 1001, which could not open a socket of user 1000.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_arm_asks_docker_for_the_hubs_user_whoever_runs_it_and_however_long_its_folder_is() {
    let hub = Hub::start().await;
    let computer = TempDir::new().unwrap();
    let image = format!("sha256:{}", "a".repeat(64));
    let (running, asked) = arm_on_docker(&hub, computer.path(), Some(&image), Some(&image)).await;
    assert!(
        running.said.contains("Sandcrab is ready"),
        "{}",
        running.said
    );

    let id = online(&hub).await;
    assert_eq!(hub.arms().await[0]["workbenches"], "ready");
    let refused = hub
        .services
        .arms
        .ask_sandcrab(&id, async |client| client.create(&workbench()).await);
    let refused = refused.await.unwrap_err().to_string();
    assert!(refused.contains("the stand-in makes nothing"), "{refused}");
    let asked = asked.lock().unwrap();
    let options = asked[0]["DriverOpts"]["o"].as_str().unwrap();
    assert!(options.contains("uid=1000,gid=1000"), "{options}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_arm_whose_image_was_not_built_there_says_how_to_build_it() {
    let (built, other) = ("a".repeat(64), "b".repeat(64));
    let (built, other) = (format!("sha256:{built}"), format!("sha256:{other}"));
    for (image, pin) in [
        (None, None),
        (None, Some(&*built)),
        (Some(&*built), None),
        (Some(&*other), Some(&*built)),
    ] {
        let hub = Hub::start().await;
        let computer = TempDir::new().unwrap();
        let (running, _) = arm_on_docker(&hub, computer.path(), image, pin).await;
        assert!(running.said.contains(NO_IMAGE), "{}", running.said);
        let id = online(&hub).await;
        let listed = hub.arms().await[0]["workbenches"].take();
        assert_eq!(listed, json!({ "missing": NO_IMAGE }), "{image:?} {pin:?}");
        // A tool call says it in the same words.
        let refused = hub
            .services
            .arms
            .ask_sandcrab(&id, async |client| client.create(&workbench()).await);
        let refused = refused.await.unwrap_err().to_string();
        assert_eq!(refused, format!("the arm `Studio` says: {NO_IMAGE}"));
    }
}
