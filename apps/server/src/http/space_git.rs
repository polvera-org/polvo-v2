//! `git clone`, `git pull` and `git push` of a space from an arm, at `/git/<space id>`. The arm's
//! token is the only way in. Git's own `http-backend` answers: it unpacks a request and knows the
//! protocol. This file checks who asks, for what, and for how long. What a push may change is
//! decided in `spaces/push.rs`.

use std::convert::Infallible;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, bail};
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header, response};
use axum::response::Response;
use futures_util::stream;
use rustix::process::{Pid, Signal, kill_process_group};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdout, Command};
use tokio::sync::{Semaphore, SemaphorePermit, mpsc};
use tokio::time::timeout;

use crate::auth::{AuthService, sha256_hex};
use crate::http::attachments::save_upload;
use crate::http::helpers::{Space, blocking};
use crate::http::{ApiError, AppState};
use crate::spaces::git::is_on_main;
use crate::spaces::push::{commit_before_push, pushes_folder, take_push};
use crate::spaces::serve_git::{GitRequest, serve_git};
use crate::spaces::task_changes::note_task_changes;
use crate::types::{RetryPolicy, SpaceId};

/// The longest body of a request: the ids of some 20,000 commits that the clone has.
const MAX_REQUEST_BYTES: usize = 1024 * 1024;
/// How long a client may take to send its request, or to read the next part of the answer.
const PATIENCE: Duration = Duration::from_secs(60);
/// Git packs a space with every core, so only a few fetches run at once and the others wait.
static FETCHES: Semaphore = Semaphore::const_new(4);

const MAX_PUSH_BYTES: usize = 100 * 1024 * 1024;
/// How long a push may take to arrive: the largest one at 1.5 megabits a second.
const PUSH_PATIENCE: Duration = Duration::from_secs(600);
/// Each push that arrives fills the disk, so only a few run at once and the others wait.
static PUSHES: Semaphore = Semaphore::const_new(4);

/// Every answer that is not Git's own is plain text: `git` shows it to its user.
pub(super) async fn space_git_handler(State(state): State<AppState>, req: Request) -> Response {
    serve(&state, req).await.unwrap_or_else(|refusal| {
        let mut response = refusal.into_plain_text();
        if response.status() == StatusCode::UNAUTHORIZED {
            // Without it `git` does not ask for the token.
            let basic = HeaderValue::from_static("Basic realm=\"Polvo\"");
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, basic);
        }
        response
    })
}

async fn serve(state: &AppState, req: Request) -> Result<Response, ApiError> {
    let (mut parts, body) = req.into_parts();
    // First of all, so that nobody else learns which spaces there are.
    check_token(state, &parts.headers)?;
    let space = Space::from_request_parts(&mut parts, state).await?;
    let service = parts.uri.path().splitn(4, '/').nth(3).unwrap_or("");
    let (request, body) = match (&parts.method, service, parts.uri.query()) {
        (&Method::GET, "info/refs", Some("service=git-upload-pack")) => {
            (GitRequest::FetchRefs, Bytes::new())
        }
        (&Method::POST, "git-upload-pack", None) => {
            let body = read_request(body).await?;
            let encoding = parts.headers.get(header::CONTENT_ENCODING);
            let request = GitRequest::Fetch {
                length: body.len(),
                gzip: encoding.is_some_and(|encoding| encoding == "gzip"),
            };
            (request, body)
        }
        (&Method::GET, "info/refs", Some("service=git-receive-pack")) => {
            (GitRequest::PushRefs, Bytes::new())
        }
        (&Method::POST, "git-receive-pack", None) => {
            return serve_push(state, &parts.headers, space, body).await;
        }
        _ => {
            return Err(ApiError::not_found(
                "not_found",
                "Only git clone, git pull and git push work at this address.",
            ));
        }
    };

    let slot = wait_for_slot(&FETCHES).await?;
    let root = space.root.clone();
    let pushes = matches!(request, GitRequest::PushRefs);
    blocking(move || {
        check_branch(&root)?;
        // Here, and not when the push has arrived, so that `git` compares with this commit.
        let refused = if pushes { commit_before_push(&root) } else { Ok(None) };
        match refused {
            Ok(None) => Ok(()),
            Ok(Some(reason)) => Err(ApiError::conflict("space_not_ready", reason)),
            Err(err) => {
                tracing::error!(error = %format!("{err:#}"), "a space was not committed before a push");
                Err(ApiError::internal(
                    "The hub could not commit what is in this space, so it takes no push. Its log says why.",
                ))
            }
        }
    })
    .await?;
    let command = serve_git(&space.root, &request).into();
    run_git(command, &body, space.id, slot)
        .await
        .map_err(|err| {
            tracing::error!(error = %format!("{err:#}"), "failed to serve a space to git");
            ApiError::internal("The hub could not read this space with Git. Its log says why.")
        })
}

/// No lock is held and no program runs until the push is here.
async fn serve_push(
    state: &AppState,
    headers: &HeaderMap,
    space: Space,
    body: Body,
) -> Result<Response, ApiError> {
    let slot = wait_for_slot(&PUSHES).await?;
    let pushes = pushes_folder(&state.data_dir);
    let folder = std::fs::create_dir_all(&pushes)
        .and_then(|()| tempfile::tempdir_in(&pushes))
        .map_err(ApiError::internal)?;
    let upload = save_upload(folder.path(), "push", body, Some(MAX_PUSH_BYTES));
    let name = timeout(PUSH_PATIENCE, upload).await.map_err(|_| {
        ApiError::new(
            StatusCode::REQUEST_TIMEOUT,
            "request_not_read",
            "The push took longer than ten minutes to arrive.",
            RetryPolicy::Safe,
        )
    })??;
    // The arm can be removed by now.
    check_token(state, headers)?;
    let state = state.clone();
    // It goes on when the client is gone: a push is made whole or not at all.
    let answer = blocking(move || {
        let _slot = slot;
        check_branch(&space.root)?;
        let trial = folder.path().join("trial");
        std::fs::create_dir(&trial).map_err(ApiError::internal)?;
        let request = folder.path().join(name);
        let note =
            |by_owner: &_| note_task_changes(&state.storage, &space.id, &space.root, by_owner);
        let raise = |done: &_| state.turns.tasks_done(&space.id, done);
        take_push(&space.root, &request, &trial, note, raise).map_err(|err| {
            tracing::error!(space_id = %space.id, error = %format!("{err:#}"), "a push failed");
            ApiError::internal("The hub could not take the push. Its log says why, and names any file of the push that is left in the space.")
        })
    })
    .await?;
    let mut answer = &answer[..];
    let response = read_head(&mut answer).await.map_err(ApiError::internal)?;
    let body = Body::from(answer.to_vec());
    response.body(body).map_err(ApiError::internal)
}

async fn wait_for_slot(slots: &'static Semaphore) -> Result<SemaphorePermit<'static>, ApiError> {
    let slot = timeout(PATIENCE, slots.acquire()).await.map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "too_many_git_requests",
            "The hub is busy with other clones, pulls and pushes. Try again in a minute.",
            RetryPolicy::Safe,
        )
    })?;
    slot.map_err(ApiError::internal)
}

fn check_branch(space: &Path) -> Result<(), ApiError> {
    if is_on_main(space) {
        return Ok(());
    }
    Err(ApiError::conflict(
        "space_not_on_main",
        "The folder of this space is not on its branch main, and only main is served. Switch it back on the hub.",
    ))
}

/// The same answer for no token, a wrong one and the one of a removed arm.
fn check_token(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    if let Some(token) = AuthService::extract_basic_password(headers) {
        let arm = state.storage.arm_with_token(&sha256_hex(&token));
        if arm.map_err(ApiError::internal)?.is_some() {
            return Ok(());
        }
    }
    Err(ApiError::new(
        StatusCode::UNAUTHORIZED,
        "arm_unknown",
        "Only an arm of this hub can reach its spaces, with its token as the password.",
        RetryPolicy::AfterChange,
    ))
}

/// Read whole before Git starts, so a slow request keeps no process.
async fn read_request(body: Body) -> Result<Bytes, ApiError> {
    let refused =
        |status, message| ApiError::new(status, "request_not_read", message, RetryPolicy::Safe);
    match timeout(PATIENCE, to_bytes(body, MAX_REQUEST_BYTES)).await {
        Ok(Ok(body)) => Ok(body),
        Ok(Err(_)) => Err(refused(
            StatusCode::PAYLOAD_TOO_LARGE,
            "The request was cut off, or is larger than 1 MiB.",
        )),
        Err(_) => Err(refused(
            StatusCode::REQUEST_TIMEOUT,
            "The request took longer than a minute to arrive.",
        )),
    }
}

/// Git and every program it started: they are one process group. Dropping it ends them all, and only
/// then is the slot free.
struct RunningGit {
    process: Child,
    _slot: SemaphorePermit<'static>,
}

impl Drop for RunningGit {
    fn drop(&mut self) {
        // Nothing waited for the process, so its id still belongs to it.
        let id = self.process.id().and_then(|id| i32::try_from(id).ok());
        if let Some(group) = id.and_then(Pid::from_raw) {
            // It fails when all have ended.
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
}

/// Starts Git and answers with what it says. Git ends when the client is gone or stops reading.
async fn run_git(
    mut command: Command,
    body: &[u8],
    space: SpaceId,
    slot: SemaphorePermit<'static>,
) -> anyhow::Result<Response> {
    let process = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .context("failed to start git")?;
    let mut git = RunningGit {
        process,
        _slot: slot,
    };
    let mut stdin = git.process.stdin.take().context("git has no input")?;
    let stderr = git
        .process
        .stderr
        .take()
        .context("git has no error output")?;
    let mut stdout = BufReader::new(git.process.stdout.take().context("git has no output")?);
    tokio::spawn(log_errors(stderr, space));
    // It fails when Git stopped early, and then Git says why.
    let _ = stdin.write_all(body).await;
    drop(stdin);

    let response = read_head(&mut stdout).await?;
    let (sender, receiver) = mpsc::channel(1);
    tokio::spawn(pass_on(git, stdout, sender));
    let body = stream::unfold(receiver, |mut receiver| async {
        let part = receiver.recv().await?;
        Some((Ok::<_, Infallible>(part), receiver))
    });
    Ok(response.body(Body::from_stream(body))?)
}

/// The headers that Git writes as a CGI program. What follows is the answer.
async fn read_head(output: &mut (impl AsyncBufRead + Unpin)) -> anyhow::Result<response::Builder> {
    let mut response = Response::builder();
    loop {
        let mut line = String::new();
        output.read_line(&mut line).await?;
        match line.trim_end().split_once(": ") {
            // Git names a status only when it fails.
            Some(("Status", status)) => bail!("git http-backend answered {status}"),
            Some((name, value)) => response = response.header(name, value),
            None if line == "\r\n" => return Ok(response),
            None => bail!("git http-backend stopped before it answered"),
        }
    }
}

/// Passes on what Git writes. When it returns, Git is killed if it still runs. An answer that
/// was cut off needs no mark: `git` sees that the pack is not whole.
async fn pass_on(
    _git: RunningGit,
    mut stdout: BufReader<ChildStdout>,
    sender: mpsc::Sender<Bytes>,
) {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = tokio::select! {
            () = sender.closed() => return,
            read = stdout.read(&mut buffer) => read,
        };
        let Ok(length @ 1..) = read else { return };
        let part = Bytes::copy_from_slice(&buffer[..length]);
        if !matches!(timeout(PATIENCE, sender.send(part)).await, Ok(Ok(()))) {
            return;
        }
    }
}

/// Git never gets the token, so it cannot be in here.
async fn log_errors(stderr: ChildStderr, space: SpaceId) {
    let mut errors = Vec::new();
    let _ = stderr.take(4096).read_to_end(&mut errors).await;
    if !errors.is_empty() {
        let errors = String::from_utf8_lossy(&errors);
        tracing::warn!(space_id = %space, errors = %errors.trim(), "git had a problem with a request");
    }
}
