use std::fmt::Display;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::proposals::ApplyError;
use crate::spaces::fs::SpaceFsError;
use crate::spaces::profiles::ProfileError;
use crate::storage::StorageError;
use crate::types::{
    API_VERSION, ApiErrorBody, ApiErrorEnvelope, RetryPolicy, RevisionConflictEnvelope, ThreadId,
};

pub type ApiResult<T> = Result<Json<T>, ApiError>;

/// Every error the API answers with.
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    /// Boxed, like `current`: every handler returns this type by value.
    body: Box<ApiErrorBody>,
    /// The file as it is now, when a save was based on an older one.
    current: Option<Box<CurrentFile>>,
}

#[derive(Debug)]
struct CurrentFile {
    revision: String,
    text: Option<String>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &str, message: impl Display, retry: RetryPolicy) -> Self {
        Self {
            status,
            body: Box::new(ApiErrorBody {
                code: code.to_string(),
                message: message.to_string(),
                retry,
                repair: None,
                run_id: None,
                thread_id: None,
            }),
            current: None,
        }
    }

    /// The request is wrong and will stay wrong.
    pub fn invalid(code: &str, message: impl Display) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code, message, RetryPolicy::Never)
    }

    /// The request can work once the user fixes something.
    pub fn fixable(code: &str, message: impl Display) -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            code,
            message,
            RetryPolicy::AfterChange,
        )
    }

    pub fn not_found(code: &str, message: impl Display) -> Self {
        Self::new(StatusCode::NOT_FOUND, code, message, RetryPolicy::Never)
    }

    pub fn conflict(code: &str, message: impl Display) -> Self {
        Self::new(
            StatusCode::CONFLICT,
            code,
            message,
            RetryPolicy::AfterChange,
        )
    }

    /// The server failed; the same request may work later.
    pub fn failed(code: &str, message: impl Display) -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            code,
            message,
            RetryPolicy::Safe,
        )
    }

    pub fn internal(message: impl Display) -> Self {
        Self::failed("internal_error", message)
    }

    /// Hides an unexpected storage error behind `fallback`.
    pub fn storage(err: StorageError, fallback: &str) -> Self {
        match err {
            StorageError::ThreadNotFound => {
                Self::not_found("thread_not_found", "Thread not found in this space")
            }
            StorageError::RunNotFound => {
                Self::not_found("run_not_found", "Run not found in this space")
            }
            StorageError::RequestConflict => Self::new(
                StatusCode::CONFLICT,
                "request_conflict",
                "request_id was already used with a different payload",
                RetryPolicy::Never,
            ),
            StorageError::RunActive { run_id } => {
                let mut err =
                    Self::conflict("run_active", "A run is already active on this thread");
                err.body.run_id = Some(run_id);
                err
            }
            StorageError::WorkflowActive => Self::conflict(
                "workflow_run_active",
                "This chat has a workflow that is still running. Stop it first.",
            ),
            StorageError::MainChat => {
                Self::conflict("main_chat_protected", "The main chat can't be deleted")
            }
            StorageError::QueuedMessageNotFound => Self::not_found(
                "queued_message_not_found",
                "This message does not wait any more: it was sent or removed",
            ),
            StorageError::QueuedMessageOffered => Self::conflict(
                "queued_message_offered",
                "The agent is taking this message now. Stop the agent to take the message back",
            ),
            StorageError::Other(_) => Self::internal(fallback),
        }
    }

    /// The message alone, which `git` shows to its user.
    pub fn into_plain_text(self) -> Response {
        (self.status, format!("{}\n", self.body.message)).into_response()
    }

    pub fn in_chat(mut self, thread_id: ThreadId) -> Self {
        self.body.thread_id = Some(thread_id);
        self
    }

    pub fn with_repair(mut self, repair: &str) -> Self {
        self.body.repair = Some(repair.to_string());
        self
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (v, error) = (API_VERSION, *self.body);
        match self.current {
            None => (self.status, Json(ApiErrorEnvelope { v, error })).into_response(),
            Some(current) => {
                let body = RevisionConflictEnvelope {
                    v,
                    error,
                    current_revision: current.revision,
                    current_text: current.text,
                };
                (self.status, Json(body)).into_response()
            }
        }
    }
}

impl From<std::io::Error> for ApiError {
    fn from(err: std::io::Error) -> Self {
        Self::failed("io_error", err)
    }
}

impl From<SpaceFsError> for ApiError {
    fn from(err: SpaceFsError) -> Self {
        match err {
            SpaceFsError::InvalidPath => Self::invalid(
                "invalid_path",
                "Path must be relative and confined to a registered root",
            ),
            SpaceFsError::SymlinkEscape => Self::new(
                StatusCode::FORBIDDEN,
                "symlink_escape",
                "Symlink escapes the registered root boundary",
                RetryPolicy::Never,
            ),
            SpaceFsError::NotFound => Self::not_found("not_found", "Requested file not found"),
            SpaceFsError::AlreadyExists => {
                Self::conflict("already_exists", "A file already exists at that path")
            }
            SpaceFsError::RevisionConflict {
                current_revision,
                current_text,
            } => Self {
                current: Some(Box::new(CurrentFile {
                    revision: current_revision,
                    text: current_text,
                })),
                ..Self::conflict(
                    "revision_conflict",
                    "File was modified externally since the revision you loaded",
                )
                .with_repair("Reload or compare with the latest revision before saving again.")
            },
            SpaceFsError::MainAgentProtected => Self::conflict(
                "main_agent_protected",
                "Cannot delete the current main agent; promote another agent first",
            ),
            SpaceFsError::NotText => Self::conflict(
                "not_text",
                "This file is binary or larger than 2 MiB, so it cannot be saved as text",
            ),
            SpaceFsError::InvalidConfig(msg) => Self::fixable("invalid_config", msg),
            SpaceFsError::Io(e) => e.into(),
        }
    }
}

impl From<ProfileError> for ApiError {
    fn from(err: ProfileError) -> Self {
        match err {
            ProfileError::MainProtected(msg) => Self::conflict("main_agent_protected", msg),
            ProfileError::Diverged(msg) => Self::conflict("profile_diverged", msg),
            ProfileError::Busy(msg) => Self::conflict("agent_busy", msg),
            ProfileError::Invalid(msg) => Self::fixable("invalid_membership", msg),
        }
    }
}

impl From<ApplyError> for ApiError {
    fn from(err: ApplyError) -> Self {
        match err {
            ApplyError::NotFound => Self::not_found("proposal_not_found", "Proposal not found"),
            ApplyError::StaleBase {
                path,
                current_revision,
            } => Self::conflict(
                "stale_base",
                format!(
                    "Stale base for {path} (current {current_revision}); owner edits were preserved"
                ),
            )
            .with_repair("Compare the current file with the proposal and regenerate if needed."),
            ApplyError::InvalidSchema(msg) => Self::fixable("invalid_schema", msg),
            ApplyError::NotPending(state) => Self::new(
                StatusCode::CONFLICT,
                "proposal_not_pending",
                format!("Proposal is {}", state.as_str()),
                RetryPolicy::Never,
            ),
            ApplyError::Other(e) => Self::internal(e),
        }
    }
}
