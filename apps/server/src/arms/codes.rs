use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use tokio::time::Instant;

use crate::auth::{constant_time_eq, generate_pairing_code};

pub const CODE_MINUTES: u32 = 10;
const LIFETIME: Duration = Duration::from_secs(60 * CODE_MINUTES as u64);

/// Why a code joins no computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeRefusal {
    Unknown,
    Used,
    Expired,
}

struct JoinCode {
    text: String,
    made_at: Instant,
    used: bool,
}

/// The one-time codes the owner made since the hub started. Only in memory, so a restart ends them.
/// A used or expired one stays, to tell it from a wrong one.
#[derive(Clone, Default)]
pub struct JoinCodes(Arc<Mutex<Vec<JoinCode>>>);

impl JoinCodes {
    pub fn make(&self) -> String {
        let text = generate_pairing_code();
        let mut codes = self.0.lock().expect("join codes mutex poisoned");
        codes.push(JoinCode {
            text: text.clone(),
            made_at: Instant::now(),
            used: false,
        });
        text
    }

    /// Ends every code, so that none made by someone who is now signed out still works.
    pub fn end_all(&self) {
        self.0.lock().expect("join codes mutex poisoned").clear();
    }

    /// Runs `join` if the code still works, and then the code is used. When `join` fails, it is not.
    pub fn trade(
        &self,
        code: &str,
        join: impl FnOnce() -> Result<()>,
    ) -> Result<Result<(), CodeRefusal>> {
        let code = code.trim().to_ascii_uppercase();
        let mut codes = self.0.lock().expect("join codes mutex poisoned");
        // Compares with every code, so the time it takes says nothing about a match.
        let mut found = None;
        for known in codes.iter_mut() {
            if constant_time_eq(code.as_bytes(), known.text.as_bytes()) {
                found = Some(known);
            }
        }
        let Some(known) = found else {
            return Ok(Err(CodeRefusal::Unknown));
        };
        if known.used {
            return Ok(Err(CodeRefusal::Used));
        }
        if known.made_at.elapsed() >= LIFETIME {
            return Ok(Err(CodeRefusal::Expired));
        }
        join()?;
        known.used = true;
        Ok(Ok(()))
    }
}
