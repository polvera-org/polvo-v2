//! Git's own server for a space: how the hub answers a clone, a pull and a push from another
//! computer, and the settings that hold Git to `main`.

use std::path::Path;
use std::process::Command;

use super::git::add_safe_settings;

/// What a fetch may take: `main` and the commits behind it. The last value of a setting counts, so
/// the config of the space cannot allow more.
const SERVE_ONLY_MAIN: [&str; 5] = [
    "uploadpack.hideRefs=refs/",
    "uploadpack.hideRefs=!refs/heads/main",
    "uploadpack.allowAnySHA1InWant=false",
    "uploadpack.allowFilter=false",
    PACK_ONLY_MAIN,
];

/// Git starts this in place of `pack-objects`, with the command of that as its arguments and the
/// wanted ids on its input, up to the line `--not`. The settings above do not stop a request for a
/// file or a folder by its id, or for what is behind a hidden commit (`shallow` with `deepen`). So
/// nothing is sent unless every id is a commit of `main`: `rev-list` then has nothing to list. It
/// also takes out the option with which Git adds each tag of a commit it sends, also a hidden one.
const PACK_ONLY_MAIN: &str = r#"uploadpack.packObjectsHook=pack() {
    for a; do shift; [ "$a" = --include-tag ] || set -- "$@" "$a"; done
    request=$(cat)
    hidden=$(printf '%s\n' "$request" | sed -e '/^--not$/,$d' -e '/^--shallow /d' |
        git --no-replace-objects rev-list --objects --stdin ^refs/heads/main --) && [ -z "$hidden" ] ||
        { echo 'The hub gives out only what is on main.' >&2; exit 1; }
    printf '%s\n\n' "$request" | "$@"
}; pack"#;

/// How the hub takes a push: only to `main`, only what continues from its last commit, and the
/// files follow. Git checks each object and refuses a path in `.git`.
const TAKE_ONLY_MAIN: [&str; 9] = [
    "http.receivepack=true",
    "receive.hideRefs=refs/",
    "receive.hideRefs=!refs/heads/main",
    "receive.denyDeletes=true",
    "receive.denyNonFastForwards=true",
    "receive.denyCurrentBranch=updateInstead",
    "receive.fsckObjects=true",
    // A commit of Polvo starts it too.
    "receive.autogc=false",
    // Git starts this program while it checks a push. This one says nothing.
    "core.alternateRefsCommand=true",
];

/// One request of a `git fetch` or a `git push`. A body goes to Git's standard input.
pub enum GitRequest {
    /// Asks what there is.
    FetchRefs,
    /// Asks for commits.
    Fetch { length: usize, gzip: bool },
    /// Asks what there is to push to.
    PushRefs,
    /// Brings commits.
    Push { length: u64 },
}

/// Git's own server for one request from another computer to a space. It answers as a CGI program
/// does. Nothing of the request is in the command, and it gets no variable and no config of the user
/// who runs Polvo. It is not told the protocol version that the client asks for, and so speaks the
/// first one, which every client knows: in version 2 Git gives out each commit whose id it is
/// asked for, also of a hidden branch.
pub fn serve_git(space: &Path, request: &GitRequest) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(space)
        .env_clear()
        .envs(std::env::var_os("PATH").map(|path| ("PATH", path)))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        // With `.git`, Git does not look for a repository beside the folder, such as `<space>.git`.
        .env("GIT_PROJECT_ROOT", space.join(".git"))
        .env("GIT_HTTP_EXPORT_ALL", "1");
    let service = match request {
        GitRequest::FetchRefs | GitRequest::Fetch { .. } => "git-upload-pack",
        GitRequest::PushRefs | GitRequest::Push { .. } => "git-receive-pack",
    };
    let body = match request {
        GitRequest::FetchRefs | GitRequest::PushRefs => None,
        GitRequest::Fetch { length, gzip } => Some((length.to_string(), *gzip)),
        GitRequest::Push { length } => Some((length.to_string(), false)),
    };
    match body {
        None => command
            .env("REQUEST_METHOD", "GET")
            .env("PATH_INFO", "/info/refs")
            .env("QUERY_STRING", format!("service={service}")),
        Some((length, gzip)) => command
            .env("REQUEST_METHOD", "POST")
            .env("PATH_INFO", format!("/{service}"))
            .env("CONTENT_TYPE", format!("application/x-{service}-request"))
            .env("CONTENT_LENGTH", length)
            .envs(gzip.then_some(("HTTP_CONTENT_ENCODING", "gzip"))),
    };
    add_safe_settings(&mut command);
    for setting in SERVE_ONLY_MAIN.iter().chain(&TAKE_ONLY_MAIN) {
        command.args(["-c", setting]);
    }
    command.arg("http-backend");
    command
}
