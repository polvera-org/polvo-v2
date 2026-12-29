//! A turn of Claude Code with a token that cannot be renewed where the agent is.

use std::path::Path;

use anyhow::{Error, anyhow};
use tokio::sync::watch;

use super::client::{AcpTurn, SignInEnded};
use crate::oauth::{ClaudeToken, SIGN_IN_ENDED_TEXT, claude_token};
use crate::runtime::crab::cancelled;
use crate::types::RunError;

/// The error of a turn whose sign-in ended while the agent worked. Another try would start the turn
/// again, with the work that was done.
pub const SIGN_IN_ENDED: &str = "sign_in_ended";

/// How a turn continues after its first process failed.
pub enum AfterFailure {
    /// A new process goes on in the session with the new token.
    GoOn {
        session: String,
        token: ClaudeToken,
    },
    Stopped,
    Failed(RunError),
}

/// Gets a new token if the first one ended while the agent worked. Any other failure stays one.
pub async fn after_failure(
    data_dir: &Path,
    error: Error,
    token: &ClaudeToken,
    cancel: &mut watch::Receiver<bool>,
) -> AfterFailure {
    let Some(SignInEnded { session, .. }) = error.downcast_ref() else {
        return AfterFailure::Failed(failure("acp_unavailable", error, token));
    };
    let Some(session) = session.clone() else {
        return AfterFailure::Failed(failure(SIGN_IN_ENDED, error, token));
    };
    let renewed = tokio::select! {
        biased;
        () = cancelled(cancel) => return AfterFailure::Stopped,
        renewed = claude_token(data_dir) => renewed,
    };
    match renewed {
        Ok(renewed) if renewed != *token => AfterFailure::GoOn {
            session,
            token: renewed,
        },
        // The model refused a token that has time left, and would again.
        Ok(_) => AfterFailure::Failed(second_failure(anyhow!(SIGN_IN_ENDED_TEXT), token)),
        Err(error) => AfterFailure::Failed(second_failure(error, token)),
    }
}

/// The error of a turn that could not go on after its sign-in ended. It is not renewed twice.
pub fn second_failure(error: Error, token: &ClaudeToken) -> RunError {
    let error = match error.is::<SignInEnded>() {
        true => anyhow!(SIGN_IN_ENDED_TEXT),
        false => error,
    };
    failure(SIGN_IN_ENDED, error, token)
}

fn failure(code: &str, error: Error, token: &ClaudeToken) -> RunError {
    RunError {
        code: code.to_string(),
        message: token.hide_in(&format!("{error:#}")),
    }
}

impl<'a> AcpTurn<'a> {
    /// The rest of this turn, for a new process.
    pub fn go_on(&self, session: &'a str, token: &'a ClaudeToken) -> Self {
        Self {
            text: &|_| "Go on.".to_string(),
            resume_session: Some(session),
            must_resume: true,
            token: Some(token),
            ..*self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_turn_whose_agent_did_not_stop_does_not_go_on_and_says_why() {
        let data = tempfile::TempDir::new().unwrap();
        let folder = data.path().join("oauth/claude");
        std::fs::create_dir_all(&folder).unwrap();
        let login = r#"{"claudeAiOauth":{"accessToken":"made-up","expiresAt":4070908800000}}"#;
        std::fs::write(folder.join(".credentials.json"), login).unwrap();
        let token = claude_token(data.path()).await.unwrap();
        let ended = SignInEnded {
            session: None,
            text: "Authentication required, and the agent did not stop".to_string(),
        };
        let text = ended.text.clone();
        let (_cancel, mut never) = watch::channel(false);
        let after = after_failure(data.path(), ended.into(), &token, &mut never).await;
        let AfterFailure::Failed(error) = after else {
            panic!("it went on beside the first process");
        };
        assert_eq!((error.code.as_str(), error.message), (SIGN_IN_ENDED, text));
    }
}
