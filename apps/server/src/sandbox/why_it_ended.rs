//! Says why a program in a sandbox ended: its own last words, or a sentence.

use sandcrab_sdk::ProcessOutcome;
use sandcrab_sdk::protocol::SpawnTarget;

/// The last of the program's stderr, or a sentence for why it has none.
///
/// The sentences hold nothing but the program's name and its working folder, which Polvo or an
/// extension's manifest chose: no argument, variable or input, so no secret. What Sandcrab says
/// in its own words could quote any of those, so it goes to the log only.
pub(super) fn why_it_ended(outcome: &ProcessOutcome, program: &str, cwd: &str) -> String {
    let said = |reason: &dyn std::fmt::Display, sentence: &str| {
        tracing::warn!(%program, %reason, "a program did not run to its end");
        sentence.to_string()
    };
    match outcome {
        ProcessOutcome::Exited(exit)
        | ProcessOutcome::TimedOut(exit)
        | ProcessOutcome::Overflow(exit)
        | ProcessOutcome::Cancelled(Some(exit)) => exit.stderr_tail.clone(),
        ProcessOutcome::Cancelled(None) => {
            format!("the program `{program}` was stopped before it started")
        }
        ProcessOutcome::SpawnFailed { errno, what } => match what {
            SpawnTarget::Program => program_not_started(program, errno),
            SpawnTarget::Cwd => folder_not_opened(cwd, errno),
        },
        ProcessOutcome::Rejected(err) => said(
            err,
            &format!(
                "the sandbox could not start the program `{program}`. The server log says why"
            ),
        ),
        ProcessOutcome::Unavailable(reason) => said(
            reason,
            &format!(
                "the program `{program}` did not run: the sandbox could not be reached. Trying \
                 again may work"
            ),
        ),
        ProcessOutcome::Lost(reason) => said(
            reason,
            &format!(
                "the connection to the sandbox was lost. The program `{program}` may have run and \
                 had its effect"
            ),
        ),
    }
}

fn program_not_started(program: &str, errno: &str) -> String {
    match errno {
        // Linux says the same when the program is there and its interpreter or loader is not.
        "ENOENT" => format!(
            "the program `{program}`, or something it needs to start, was not found in the sandbox"
        ),
        "ENOTDIR" => format!(
            "the program `{program}` was not found in the sandbox: a part of its path is a file, \
             not a folder"
        ),
        "EACCES" | "EPERM" => format!(
            "the sandbox may not run `{program}`: permission denied. Is it a file that is marked \
             as executable?"
        ),
        "ENOEXEC" => format!("`{program}` is not a program that the sandbox can run"),
        "EISDIR" => format!("`{program}` is a folder, not a program"),
        "ENOMEM" | "EAGAIN" | "EMFILE" | "ENFILE" => format!(
            "the program `{program}` could not start: the sandbox is out of memory, processes or \
             open files"
        ),
        other => format!(
            "the program `{program}` could not be started (system error {})",
            error_code(other)
        ),
    }
}

fn folder_not_opened(cwd: &str, errno: &str) -> String {
    match errno {
        "ENOENT" => format!("the working folder `{cwd}` was not found in the sandbox"),
        "ENOTDIR" => format!("the working folder `{cwd}` is not a folder"),
        "EACCES" | "EPERM" => {
            format!("the sandbox may not open the working folder `{cwd}`: permission denied")
        }
        other => format!(
            "the working folder `{cwd}` could not be opened (system error {})",
            error_code(other)
        ),
    }
}

/// Sandcrab sends `errno 117` for an error that it has no name for.
fn error_code(errno: &str) -> &str {
    errno.strip_prefix("errno ").unwrap_or(errno)
}

#[cfg(test)]
mod tests {
    use sandcrab_sdk::SandboxError;

    use super::*;

    fn sentence(outcome: ProcessOutcome) -> String {
        why_it_ended(&outcome, "no-such-program", "/extension")
    }

    fn spawn_failed(errno: &str, what: SpawnTarget) -> String {
        sentence(ProcessOutcome::SpawnFailed {
            errno: errno.to_string(),
            what,
        })
    }

    #[test]
    fn a_program_that_is_not_there_is_named() {
        assert_eq!(
            spawn_failed("ENOENT", SpawnTarget::Program),
            "the program `no-such-program`, or something it needs to start, was not found in the \
             sandbox"
        );
        assert_eq!(
            spawn_failed("ENOTDIR", SpawnTarget::Program),
            "the program `no-such-program` was not found in the sandbox: a part of its path is a \
             file, not a folder"
        );
    }

    #[test]
    fn a_program_that_may_not_run_or_is_none_says_so() {
        for errno in ["EACCES", "EPERM"] {
            assert_eq!(
                spawn_failed(errno, SpawnTarget::Program),
                "the sandbox may not run `no-such-program`: permission denied. Is it a file that \
                 is marked as executable?"
            );
        }
        assert_eq!(
            spawn_failed("ENOEXEC", SpawnTarget::Program),
            "`no-such-program` is not a program that the sandbox can run"
        );
        assert_eq!(
            spawn_failed("EISDIR", SpawnTarget::Program),
            "`no-such-program` is a folder, not a program"
        );
    }

    #[test]
    fn a_program_that_cannot_start_for_another_reason_says_so() {
        for errno in ["ENOMEM", "EAGAIN", "EMFILE", "ENFILE"] {
            assert_eq!(
                spawn_failed(errno, SpawnTarget::Program),
                "the program `no-such-program` could not start: the sandbox is out of memory, \
                 processes or open files"
            );
        }
        assert_eq!(
            spawn_failed("ELOOP", SpawnTarget::Program),
            "the program `no-such-program` could not be started (system error ELOOP)"
        );
        assert_eq!(
            spawn_failed("errno 117", SpawnTarget::Program),
            "the program `no-such-program` could not be started (system error 117)"
        );
    }

    #[test]
    fn a_working_folder_that_cannot_be_opened_is_named() {
        let cases = [
            (
                "ENOENT",
                "the working folder `/extension` was not found in the sandbox",
            ),
            ("ENOTDIR", "the working folder `/extension` is not a folder"),
            (
                "EACCES",
                "the sandbox may not open the working folder `/extension`: permission denied",
            ),
            (
                "EIO",
                "the working folder `/extension` could not be opened (system error EIO)",
            ),
            (
                "errno 117",
                "the working folder `/extension` could not be opened (system error 117)",
            ),
        ];
        for (errno, expected) in cases {
            assert_eq!(spawn_failed(errno, SpawnTarget::Cwd), expected);
        }
    }

    #[test]
    fn a_program_stopped_before_it_started_says_so() {
        assert_eq!(
            sentence(ProcessOutcome::Cancelled(None)),
            "the program `no-such-program` was stopped before it started"
        );
    }

    #[test]
    fn a_rejected_program_leaves_what_sandcrab_said_out() {
        let rejected = SandboxError::InvalidConfig("TOKEN=hunter2".to_string());
        assert_eq!(
            sentence(ProcessOutcome::Rejected(rejected)),
            "the sandbox could not start the program `no-such-program`. The server log says why"
        );
    }

    #[test]
    fn an_unreachable_sandbox_leaves_what_sandcrab_said_out() {
        assert_eq!(
            sentence(ProcessOutcome::Unavailable("TOKEN=hunter2".to_string())),
            "the program `no-such-program` did not run: the sandbox could not be reached. Trying \
             again may work"
        );
    }

    #[test]
    fn a_lost_program_may_have_had_its_effect() {
        assert_eq!(
            sentence(ProcessOutcome::Lost("TOKEN=hunter2".to_string())),
            "the connection to the sandbox was lost. The program `no-such-program` may have run \
             and had its effect"
        );
    }
}
