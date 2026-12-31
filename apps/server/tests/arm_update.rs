//! An arm that updates itself because the owner asked for it on the hub.
//!
//! The hub's side is a real hub. The arm's side is the real program and a stand-in for its hub: two
//! programs of one build have one version, so a real hub would take the arm. The releases come from
//! a stand-in too, a `curl` in the arm's `PATH` that serves a folder.

mod support;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use polvo::arms::{START_AGAIN_EXIT_CODE, STOPPED_EXIT_CODE, VERSION};
use polvo::types::SpaceId;
use reqwest::{Client, Method, Response};
use serde_json::{Value, json};
use support::hub::{Hub, arm_command};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::process::Command;
use tokio::time::timeout;

const NEW: &str = "999.0.0";

/// Asks a real hub for a connection as an arm does, and returns what the hub answers of an update.
async fn asks(hub: &Hub, token: &str, version: &str, said: Option<&str>) -> Option<String> {
    let answer = connect(hub, token, version, said).await;
    assert_eq!(answer.status(), StatusCode::CONFLICT);
    let wanted = answer.headers().get("x-polvo-update");
    wanted.map(|version| version.to_str().unwrap().to_string())
}

async fn connect(hub: &Hub, token: &str, version: &str, said: Option<&str>) -> Response {
    let mut request = Client::new()
        .get(format!("{}/api/v1/arms/connect", hub.url))
        .bearer_auth(token)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==")
        .header("x-polvo-version", version);
    if let Some(said) = said {
        request = request.header("x-polvo-update", said);
    }
    request.send().await.unwrap()
}

/// The owner presses Update for the only arm.
async fn press(hub: &Hub) -> (StatusCode, Value) {
    let id = hub.arms().await[0]["id"].as_str().unwrap().to_string();
    hub.owner(Method::POST, &format!("/arms/{id}/update")).await
}

async fn shown(hub: &Hub) -> Value {
    let update = &hub.arms().await[0]["update"];
    json!([update["state"], update["message"]])
}

#[tokio::test]
async fn one_click_is_one_update_and_the_page_hears_of_each_step() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    let mut page = hub.storage.event_streams.subscribe(&SpaceId::from("first"));
    let mut news = || {
        let mut count = 0;
        while page.try_recv().is_ok() {
            count += 1;
        }
        count
    };

    let ask = async |said: &str| asks(&hub, &token, "0.0.1", Some(said)).await;
    let wanted = Some(VERSION.to_string());
    assert_eq!(ask("ready").await, None);
    assert_eq!(shown(&hub).await, json!(["ready", null]));
    assert_eq!(news(), 1);

    assert_eq!(press(&hub).await.0, StatusCode::ACCEPTED);
    assert_eq!(shown(&hub).await, json!(["asked", null]));
    // A second click changes nothing.
    assert_eq!(press(&hub).await.0, StatusCode::ACCEPTED);
    assert_eq!(news(), 1);

    for (said, state) in [
        ("ready", "asked"),
        ("installing", "installing"),
        ("waiting_for_package", "waiting_for_package"),
        ("waiting_for_package", "waiting_for_package"),
    ] {
        assert_eq!(ask(said).await, wanted, "{said}");
        assert_eq!(shown(&hub).await, json!([state, null]));
    }
    assert_eq!(news(), 2);

    // It failed: the wish is gone, and why it failed stays.
    let failed = json!(["failed", "The disk is full."]);
    for said in ["failed The disk is full.", "ready"] {
        assert_eq!(ask(said).await, None, "{said}");
        assert_eq!(shown(&hub).await, failed);
    }
    assert_eq!(news(), 1);

    // Asked once more, and done: the arm connects with the version of the hub.
    assert_eq!(press(&hub).await.0, StatusCode::ACCEPTED);
    assert_eq!(ask("ready").await, wanted);
    let taken = connect(&hub, &token, VERSION, Some("ready")).await;
    let connection = taken.upgrade().await.unwrap();
    while hub.arms().await[0]["state"] != "online" {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(hub.arms().await[0].get("update"), None);
    let (status, body) = press(&hub).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "arm_cannot_update");
    drop(connection);
    assert_eq!(ask("ready").await, None, "the wish came back");
}

#[tokio::test]
async fn a_hub_that_restarted_learns_the_owners_wish_from_the_arm() {
    for state in ["installing", "waiting_for_package"] {
        // It knows no more of an update than one that has just restarted.
        let hub = Hub::start().await;
        let token = hub.token().await;
        let wanted = asks(&hub, &token, "0.0.1", Some(state)).await;
        assert_eq!(wanted.as_deref(), Some(VERSION), "{state}");
        assert_eq!(shown(&hub).await, json!([state, null]));
    }
}

#[tokio::test]
async fn only_an_older_arm_that_can_do_it_is_asked() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    let (status, _) = hub.owner(Method::POST, "/arms/nobody/update").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // It has not asked yet.
    assert_eq!(press(&hub).await.0, StatusCode::CONFLICT);
    for (version, said) in [
        // From before an arm could update itself.
        ("0.0.1", None),
        // A downgrade, and no release.
        (NEW, Some("ready")),
        ("0.0.1-dev", Some("ready")),
        // The owner asks, not the arm.
        ("0.0.1", Some("asked")),
    ] {
        assert_eq!(asks(&hub, &token, version, said).await, None);
        assert_eq!(shown(&hub).await, json!([null, null]), "{version} {said:?}");
        assert_eq!(press(&hub).await.0, StatusCode::CONFLICT);
        assert_eq!(asks(&hub, &token, version, said).await, None);
    }
}

#[tokio::test]
async fn the_wish_ends_with_the_arm_and_is_the_owners() {
    let hub = Hub::start().await;
    let token = hub.token().await;
    asks(&hub, &token, "0.0.1", Some("ready")).await;
    let id = hub.arms().await[0]["id"].as_str().unwrap().to_string();
    // The token of an arm is no login.
    let url = format!("{}/api/v1/arms/{id}/update", hub.url);
    let refused = Client::new().post(url).bearer_auth(&token).send().await;
    assert_eq!(refused.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(shown(&hub).await, json!(["ready", null]));

    press(&hub).await;
    hub.owner(Method::DELETE, &format!("/arms/{id}")).await;
    let gone = connect(&hub, &token, "0.0.1", Some("ready")).await;
    assert_eq!(gone.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(gone.headers().get("x-polvo-update"), None);
}

/// A computer with Polvo installed, whose arm belongs to a stand-in for a hub.
struct Computer {
    folder: TempDir,
    /// What the arm said of an update each time it asked the hub.
    heard: Arc<Mutex<Vec<String>>>,
    hub: tokio::task::JoinHandle<()>,
}

impl Computer {
    /// The hub refuses the arm, and wants `named` until the arm says that it failed.
    async fn with_hub_that_names(named: &'static str) -> Self {
        let folder = TempDir::new().unwrap();
        let heard: Arc<Mutex<Vec<String>>> = Arc::default();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let hears = heard.clone();
        let answer = async move |headers: HeaderMap| {
            let said = headers.get("x-polvo-update");
            let said = said.map_or("nothing", |said| said.to_str().unwrap());
            hears.lock().unwrap().push(said.to_string());
            let failed = hears
                .lock()
                .unwrap()
                .iter()
                .any(|s| s.starts_with("failed"));
            let body = r#"{"v":1,"error":{"code":"arm_needs_update","message":"Update.","retry":"after_change"}}"#;
            let mut answer = (StatusCode::CONFLICT, body).into_response();
            if !failed {
                let named = named.parse().unwrap();
                answer.headers_mut().insert("x-polvo-update", named);
            }
            answer
        };
        let app = Router::new().route("/api/v1/arms/connect", get(answer));
        let hub = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let computer = Self { folder, heard, hub };
        let saved = json!({ "hub": url, "token": "secret" });
        for made in ["polvo-arm", "bin", "tools", "releases"] {
            fs::create_dir(computer.path(made)).unwrap();
        }
        fs::write(computer.path("polvo-arm/hub.json"), saved.to_string()).unwrap();
        put_program(&computer.program());
        // The stand-in for the release address. It writes down what it was asked for.
        let curl = format!(
            r#"#!/bin/sh
while [ "$#" -gt 0 ]; do
  case "$1" in
    https://*) url="$1" ;;
    -o) shift; dest="$1" ;;
    -w) shift; [ "$1" = '%{{http_code}}' ] && prints=1 ;;
  esac
  shift
done
cd '{}' || exit 1
echo "$url" >> asked
answered() {{ [ -z "$prints" ] || printf %s "$1"; }}
if [ -e fails ]; then
  echo half > "$dest"
  cat fails >&2
  answered "$(cat status)"
  exit "$(cat code)"
fi
file="releases/$(basename "$(dirname "$url")").tar.gz"
if [ ! -e "$file" ]; then
  echo "curl: (22) The requested URL returned error: 404" >&2
  answered 404
  exit 22
fi
cp "$file" "$dest"
answered 200
"#,
            computer.folder.path().display()
        );
        script(&computer.path("tools/curl"), &curl);
        computer
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn program(&self) -> PathBuf {
        self.path("bin/polvo")
    }

    /// Puts a release there, made of the real installer files and this program.
    fn publish(&self, version: &str, program: &str) {
        let package = self.path("package/polvo");
        fs::create_dir_all(&package).unwrap();
        script(&package.join("polvo"), program);
        for file in ["install.sh", "service.sh"] {
            let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts");
            fs::copy(from.join(file), package.join(file)).unwrap();
        }
        let packed = std::process::Command::new("tar")
            .arg("-czf")
            .arg(self.path(&format!("releases/v{version}.tar.gz")))
            .arg("-C")
            .arg(self.path("package"))
            .arg("polvo")
            .status();
        assert!(packed.unwrap().success());
    }

    /// `polvo arm` as its service starts it.
    fn command(&self) -> Command {
        let mut command = Command::new(self.program());
        let like = arm_command(self.folder.path(), &[]);
        command.args(like.as_std().get_args());
        let tools = self.path("tools").display().to_string();
        let path = std::env::var("PATH").unwrap();
        command
            .env("HOME", self.folder.path())
            .env_remove("SANDCRAB_HOME")
            .env_remove("SANDCRAB_CRABD")
            .env("PATH", format!("{tools}:{path}"))
            .env("POLVO_ARM_SERVICE", "1")
            // None of these may lead the arm to another package or to a service.
            .env("POLVO_REPO", "someone/else")
            .env("POLVO_TARBALL", "/etc/hostname")
            .env("POLVO_BIN", "/bin/true")
            .env("POLVO_INSTALL_SERVICE", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        command
    }

    async fn runs_to_its_end(&self) -> ExitStatus {
        let mut arm = self.command().spawn().unwrap();
        let ended = timeout(Duration::from_secs(60), arm.wait()).await;
        ended.expect("the arm goes on").unwrap()
    }

    /// Runs the arm until it has told the hub that the update failed. Returns the sentence.
    async fn fails(&self) -> String {
        let mut arm = self.command().spawn().unwrap();
        let said = self.says("failed ").await;
        assert!(arm.try_wait().unwrap().is_none(), "the arm stopped");
        said.trim_start_matches("failed ").to_string()
    }

    async fn says(&self, start: &str) -> String {
        for _ in 0..600 {
            let heard = self.heard.lock().unwrap().clone();
            if let Some(said) = heard.iter().find(|said| said.starts_with(start)) {
                return said.clone();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the arm said only {:?}", self.heard.lock().unwrap());
    }

    fn asked_for(&self) -> String {
        fs::read_to_string(self.path("asked")).unwrap_or_default()
    }

    /// The program of before is in its place, and nothing half done is beside it.
    fn is_as_before(&self) {
        let real = fs::metadata(env!("CARGO_BIN_EXE_polvo")).unwrap().len();
        assert_eq!(fs::metadata(self.program()).unwrap().len(), real);
        let names = fs::read_dir(self.path("bin")).unwrap();
        let names: Vec<_> = names.map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, ["polvo"]);
        assert!(!self.path("polvo-arm/update.json").exists());
    }
}

/// Puts this program there. Another process writes it, as in `script`: a file that this one has open
/// is also open in a child that another test starts at that moment, and Linux does not run a program
/// that is open for writing.
fn put_program(path: &Path) {
    let copied = std::process::Command::new("cp")
        .arg(env!("CARGO_BIN_EXE_polvo"))
        .arg(path)
        .status();
    assert!(copied.unwrap().success());
}

fn script(path: &Path, text: &str) {
    let written = std::process::Command::new("sh")
        .args(["-c", r#"printf %s "$2" > "$1" && chmod 755 "$1""#, "sh"])
        .arg(path)
        .arg(text)
        .status();
    assert!(written.unwrap().success());
}

/// A new version that says so and then does `then`.
fn version(version: &str, then: &str) -> String {
    format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'polvo {version}' && exit\n{then}\n")
}

#[tokio::test]
async fn the_arm_takes_the_release_of_the_hubs_version_and_asks_to_be_started_again() {
    let computer = Computer::with_hub_that_names(NEW).await;
    computer.publish(NEW, &version(NEW, "exit 7"));
    let before = fs::metadata(computer.program()).unwrap().ino();

    let ended = computer.runs_to_its_end().await;
    assert_eq!(ended.code(), Some(START_AGAIN_EXIT_CODE));
    assert_eq!(*computer.heard.lock().unwrap(), ["ready", "installing"]);
    let asked = computer.asked_for();
    let release = format!("https://github.com/polvera-org/polvo-v2/releases/download/v{NEW}/");
    assert!(asked.starts_with(&release), "{asked}");
    assert_eq!(asked.lines().count(), 1, "{asked}");

    // The new one is there, and the old file was moved, not written over.
    assert_eq!(computer.runs_to_its_end().await.code(), Some(7));
    let kept = fs::metadata(computer.path("bin/polvo.old")).unwrap();
    assert_eq!(kept.ino(), before);
    assert!(!computer.path("bin/.polvo-update").exists());
    // The installer did only that.
    assert!(!computer.path(".config").exists());
    assert!(!computer.path("Library").exists());
}

/// The real program in the place of a new version, which it takes itself for.
fn put_on_trial(computer: &Computer, starts: u32) {
    script(&computer.path("bin/polvo.old"), &version("0.0.1", "exit 7"));
    let trial = json!({ "version": VERSION, "starts": starts });
    let file = computer.path("polvo-arm/update.json");
    fs::write(file, trial.to_string()).unwrap();
}

#[tokio::test]
async fn a_new_version_that_ends_again_and_again_gives_its_place_back() {
    let computer = Computer::with_hub_that_names(NEW).await;
    // Nobody answers there now.
    computer.hub.abort();
    put_on_trial(&computer, 0);
    for start in 1..=3 {
        let mut arm = computer.command().spawn().unwrap();
        let counted = format!("\"starts\":{start}");
        let trial = computer.path("polvo-arm/update.json");
        while !fs::read_to_string(&trial).unwrap().contains(&counted) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(arm.try_wait().unwrap().is_none(), "it went back too early");
        arm.kill().await.unwrap();
    }
    let ended = computer.runs_to_its_end().await;
    assert_eq!(ended.code(), Some(START_AGAIN_EXIT_CODE));
    assert_eq!(computer.runs_to_its_end().await.code(), Some(7));
}

#[tokio::test]
async fn a_new_version_that_cannot_run_as_an_arm_gives_its_place_back() {
    let computer = Computer::with_hub_that_names(NEW).await;
    put_on_trial(&computer, 0);
    fs::write(computer.path("polvo-arm/hub.json"), "not for this version").unwrap();
    let ended = computer.runs_to_its_end().await;
    assert_eq!(ended.code(), Some(START_AGAIN_EXIT_CODE));
    assert_eq!(computer.runs_to_its_end().await.code(), Some(7));

    // Not on trial, it stops for good.
    put_program(&computer.program());
    fs::remove_file(computer.path("polvo-arm/update.json")).unwrap();
    let ended = computer.runs_to_its_end().await;
    assert_eq!(ended.code(), Some(STOPPED_EXIT_CODE));
}

#[tokio::test]
async fn a_refusal_ends_the_trial() {
    // The version in place is no older than the one that the hub names, so nothing is installed.
    let computer = Computer::with_hub_that_names("0.0.2").await;
    put_on_trial(&computer, 2);
    let why = computer.fails().await;
    assert!(why.contains("not newer than"), "{why}");
    assert_eq!(computer.heard.lock().unwrap()[0], "ready");
    assert!(!computer.path("polvo-arm/update.json").exists());
    assert!(computer.path("bin/polvo.old").exists());
    assert_eq!(computer.asked_for(), "");
}

#[tokio::test]
async fn an_arm_that_went_back_tells_its_hub() {
    let computer = Computer::with_hub_that_names(NEW).await;
    let trial = json!({ "version": NEW, "starts": 1 });
    fs::write(computer.path("polvo-arm/update.json"), trial.to_string()).unwrap();
    let why = computer.fails().await;
    assert!(why.contains(&format!("back to Polvo {VERSION}")), "{why}");
    // It does not try again by itself.
    assert_eq!(*computer.heard.lock().unwrap(), [format!("failed {why}")]);
    assert_eq!(computer.asked_for(), "");
    // It forgets the trial once it has the hub's answer.
    let forgets = async {
        while computer.path("polvo-arm/update.json").exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(Duration::from_secs(20), forgets).await.unwrap();
    computer.is_as_before();
}

#[tokio::test]
async fn a_name_that_is_no_release_goes_nowhere() {
    for named in ["1.0.0/../../../evil", "$(touch evil)", "v999.0.0", "latest"] {
        let computer = Computer::with_hub_that_names(named).await;
        let why = computer.fails().await;
        assert_eq!(why, "The hub named no release of Polvo.", "{named}");
        assert_eq!(computer.asked_for(), "", "{named}");
        computer.is_as_before();
    }
}

#[tokio::test]
async fn an_arm_without_its_service_offers_no_update_and_takes_none() {
    let computer = Computer::with_hub_that_names(NEW).await;
    computer.publish(NEW, &version(NEW, ""));
    let mut command = computer.command();
    let mut arm = command.env_remove("POLVO_ARM_SERVICE").spawn().unwrap();
    // The hub then shows no button. This one names a version all the same.
    computer.says("nothing").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(arm.try_wait().unwrap().is_none(), "the arm stopped");
    assert_eq!(*computer.heard.lock().unwrap(), ["nothing"]);
    assert_eq!(computer.asked_for(), "");
    computer.is_as_before();
}

const RESTART_BY_HAND: &str = "If the arm was running, it may still be the old version. Restart it with: systemctl --user daemon-reload && systemctl --user restart polvo-arm\n";

/// The real installer with a stand-in for systemd, where a service that runs already goes on with
/// its program when it is only enabled, as under the real one.
#[test]
fn the_installer_starts_the_arm_again_on_linux_and_leaves_polvo_alone() {
    let home = TempDir::new().unwrap();
    let path = |name: &str| home.path().join(name);
    fs::create_dir(path("tools")).unwrap();
    script(&path("tools/uname"), "#!/bin/sh\necho Linux\n");
    let systemctl = r#"#!/bin/sh
cd "$HOME" || exit 1
[ ! -e "fails-$2" ] || exit 1
for unit in "$@"; do :; done
case "$*" in
  *" daemon-reload") touch reloaded ;;
  *" try-restart "*) [ ! -e "$unit" ] || [ ! -e reloaded ] || echo new > "$unit" ;;
  *" --now "*) [ -e "$unit" ] || echo new > "$unit" ;;
esac
"#;
    script(&path("tools/systemctl"), systemctl);
    let install = || {
        let tools = path("tools").display().to_string();
        let ended = std::process::Command::new("bash")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install.sh"))
            .env("HOME", home.path())
            .env("PREFIX", path("local"))
            .env(
                "PATH",
                format!("{tools}:{}", std::env::var("PATH").unwrap()),
            )
            .env("POLVO_BIN", env!("CARGO_BIN_EXE_polvo"))
            .env("POLVO_INSTALL_ARM_SERVICE", "1")
            .env_remove("POLVO_INSTALL_SERVICE")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_DATA_HOME")
            .output()
            .unwrap();
        assert!(ended.status.success(), "{ended:?}");
        let said = String::from_utf8(ended.stdout).unwrap();
        let runs = fs::read_to_string(path("polvo-arm.service")).unwrap();
        (runs, said.contains(RESTART_BY_HAND))
    };
    assert_eq!(install(), ("new\n".into(), false), "the first time");
    fs::remove_file(path("reloaded")).unwrap();
    for unit in ["polvo-arm.service", "polvo.service"] {
        fs::write(path(unit), "old\n").unwrap();
    }
    assert_eq!(install(), ("new\n".into(), false));
    let polvo = fs::read_to_string(path("polvo.service")).unwrap();
    assert_eq!(polvo, "old\n");

    // An arm that systemd did not start again stays on its old program, and the installer says so.
    for step in ["daemon-reload", "try-restart"] {
        fs::write(path("polvo-arm.service"), "old\n").unwrap();
        let fails = path(&format!("fails-{step}"));
        fs::write(&fails, "").unwrap();
        assert_eq!(install(), ("old\n".into(), true), "{step}");
        fs::remove_file(&fails).unwrap();
    }
}

#[tokio::test]
async fn a_download_that_fails_changes_nothing_and_says_why() {
    for (code, status, said) in [
        // Only a 404 is a package that is not there yet.
        (
            "22",
            "403",
            "curl: (22) The requested URL returned error: 403",
        ),
        (
            "22",
            "503",
            "curl: (22) The requested URL returned error: 503",
        ),
        (
            "18",
            "200",
            "curl: (18) transfer closed with 900 bytes remaining to read",
        ),
        (
            "23",
            "200",
            "curl: (23) Failure writing output to destination",
        ),
    ] {
        let computer = Computer::with_hub_that_names(NEW).await;
        fs::write(computer.path("fails"), said).unwrap();
        fs::write(computer.path("code"), code).unwrap();
        fs::write(computer.path("status"), status).unwrap();
        let why = computer.fails().await;
        assert!(why.contains(said), "{why}");
        computer.is_as_before();
    }
}

#[tokio::test]
async fn a_folder_that_cannot_be_written_changes_nothing() {
    let computer = Computer::with_hub_that_names(NEW).await;
    computer.publish(NEW, &version(NEW, ""));
    let mode = |mode| fs::set_permissions(computer.path("bin"), fs::Permissions::from_mode(mode));
    mode(0o555).unwrap();
    let why = computer.fails().await;
    mode(0o755).unwrap();
    assert!(why.contains("cannot write"), "{why}");
    computer.is_as_before();
}

#[tokio::test]
async fn a_new_version_that_does_not_start_here_or_is_another_one_is_not_taken() {
    for program in [
        "#!/bin/sh\necho 'wrong system' >&2\nexit 1\n".to_string(),
        version("998.0.0", ""),
    ] {
        let computer = Computer::with_hub_that_names(NEW).await;
        computer.publish(NEW, &program);
        let why = computer.fails().await;
        assert!(why.contains("does not start on this computer"), "{why}");
        computer.is_as_before();
    }
}

/// It takes up to a minute: that long the arm waits before it asks again.
#[tokio::test]
async fn a_package_that_is_not_there_yet_is_waited_for() {
    let computer = Computer::with_hub_that_names(NEW).await;
    // Another release is there, and is not taken.
    computer.publish("998.0.0", &version("998.0.0", ""));
    // The place of the program can be a link, as some people have it.
    fs::create_dir(computer.path("links")).unwrap();
    symlink(computer.program(), computer.path("links/polvo")).unwrap();
    let mut command = computer.command();
    let mut linked = Command::new(computer.path("links/polvo"));
    linked.args(command.as_std().get_args());
    for (name, value) in command.as_std().get_envs() {
        match value {
            Some(value) => linked.env(name, value),
            None => linked.env_remove(name),
        };
    }
    command = linked;
    let mut arm = command.kill_on_drop(true).spawn().unwrap();
    // The hub hears of it at once, and not at the next ask.
    let waits = computer.says("waiting_for_package");
    timeout(Duration::from_secs(20), waits).await.unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(arm.try_wait().unwrap().is_none());
    computer.publish(NEW, &version(NEW, "exit 7"));
    let ended = timeout(Duration::from_secs(90), arm.wait()).await;
    let ended = ended.expect("the arm did not try again").unwrap();
    assert_eq!(ended.code(), Some(START_AGAIN_EXIT_CODE));
    let heard = computer.heard.lock().unwrap().clone();
    let waited = "waiting_for_package";
    assert_eq!(heard, ["ready", "installing", waited, waited]);
    assert!(!computer.asked_for().contains("998.0.0"));
    assert!(
        fs::symlink_metadata(computer.path("links/polvo"))
            .unwrap()
            .is_symlink()
    );
}
