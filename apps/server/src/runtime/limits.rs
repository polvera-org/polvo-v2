//! How much of its limits a subscription has used. Claude Code says it during a turn. OpenCode Go
//! and Antigravity are asked after one, beside whatever runs next.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use chrono::{DateTime, Utc};
use sandcrab_agent::llm::opencode_go;
use sandcrab_agent::llm::provider::OPENCODE_GO_BASE_URL;
use serde_json::Value;
use tokio::time::{Instant, timeout};
use tracing::warn;

use crate::runtime::crab::CrabRuntimeServices;
use crate::sandbox::{JobSandbox, SandboxEnvironment};
use crate::types::{EventEnvelope, LimitPeriod, LimitWindow, SpaceId};
use crate::vendor::{GUEST_AGY, add_harness};

/// An account is asked at most this often, also when it does not answer.
const ASK_AGAIN_AFTER: Duration = Duration::from_secs(5 * 60);
/// Antigravity takes 6 to 17 seconds.
const ANTIGRAVITY_LIMIT: Duration = Duration::from_secs(90);

/// When each account was last asked, by its id.
#[derive(Clone, Default)]
pub struct LimitReads(Arc<Mutex<HashMap<String, Instant>>>);

impl LimitReads {
    fn may_ask(&self, account_id: String) -> bool {
        let mut asked = self.0.lock().expect("limit reads mutex poisoned");
        if asked
            .get(&account_id)
            .is_some_and(|at| at.elapsed() < ASK_AGAIN_AFTER)
        {
            return false;
        }
        asked.insert(account_id, Instant::now());
        true
    }
}

/// Asks for the limits of the account that a turn used, if it reports them only when asked. The
/// turn does not wait, and a failure keeps the last reading.
pub fn read_limits_after_turn(
    svc: &CrabRuntimeServices,
    space_id: &SpaceId,
    provider: &str,
    alias: &str,
) {
    if !matches!(provider, "opencode_go" | "antigravity") {
        return;
    }
    let (svc, space_id) = (svc.clone(), space_id.clone());
    let (provider, alias) = (provider.to_string(), alias.to_string());
    tokio::spawn(async move {
        if let Err(err) =
            read_limits(&svc, &space_id, &provider, &alias, OPENCODE_GO_BASE_URL).await
        {
            warn!(provider, error = %format!("{err:#}"), "the limits of an account were not read");
        }
    });
}

async fn read_limits(
    svc: &CrabRuntimeServices,
    space_id: &SpaceId,
    provider: &str,
    alias: &str,
    go_base_url: &str,
) -> Result<()> {
    let Some(account_id) = svc.storage.provider_account_id(provider, alias)? else {
        return Ok(());
    };
    if !svc.limit_reads.may_ask(account_id) {
        return Ok(());
    }
    let windows = if provider == "antigravity" {
        timeout(ANTIGRAVITY_LIMIT, ask_antigravity(svc))
            .await
            .context("agy did not answer in time")??
    } else {
        ask_opencode_go(svc, alias, go_base_url).await?
    };
    ensure!(!windows.is_empty(), "the answer names no limit");
    svc.storage.save_limits(provider, alias, &windows)?;
    let event = EventEnvelope::change(space_id, "limits.changed");
    svc.storage.event_streams.publish(event);
    Ok(())
}

async fn ask_opencode_go(
    svc: &CrabRuntimeServices,
    alias: &str,
    base_url: &str,
) -> Result<Vec<LimitWindow>> {
    let account = svc.storage.get_provider_account_secret(Some(alias))?;
    // The lookup is by alias, and the key of another provider must not go there.
    let account = account
        .filter(|account| account.provider == "opencode_go")
        .context("the account has no key of OpenCode Go")?;
    let key = svc.secrets.decrypt(&account.encrypted_secret)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;
    let response = client
        .get(opencode_go::usage_url(base_url))
        .bearer_auth(key.trim())
        .send()
        .await?
        .error_for_status()?;
    Ok(opencode_go_windows(&response.json().await?, Utc::now()))
}

/// Runs `agy usage` in a sandbox of its own, which holds only the program and its login. The
/// command looks for the login in the home folder and cannot be told another place.
async fn ask_antigravity(svc: &CrabRuntimeServices) -> Result<Vec<LimitWindow>> {
    let mut env = SandboxEnvironment::new(true);
    add_harness(&svc.data_dir, "antigravity", &mut env)?;
    env.set("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1");
    env.set("SSH_CONNECTION", "1");
    let script = format!(
        r#"HOME=$(mktemp -d) && export HOME && ln -s /auth/antigravity "$HOME/.gemini" && exec {GUEST_AGY} usage --json"#
    );
    let sandbox = JobSandbox::start(&svc.data_dir, env).await?;
    let mut answer = String::new();
    let ran = sandbox
        .run(&["sh", "-c", &script], |text| answer.push_str(text))
        .await;
    sandbox.stop().await;
    // Its own words can hold the address or the token of the owner.
    ran.map_err(|_| anyhow!("agy usage failed"))?;
    let answer = serde_json::from_str(&answer).context("agy usage did not answer with JSON")?;
    antigravity_windows(&answer, Utc::now())
}

/// The limits in a `usage_update` of Claude Code. It names only those of the model in use, and
/// most updates name none.
pub fn claude_windows(update: &Value, now: DateTime<Utc>) -> Vec<LimitWindow> {
    let windows = update["_meta"]["_claude/rateLimit"]["unifiedWindows"].as_object();
    let windows = windows.into_iter().flatten();
    windows
        .filter_map(|(key, window)| {
            let (models, period) = match key.as_str() {
                "five_hour" => (None, LimitPeriod::FiveHours),
                "seven_day" => (None, LimitPeriod::Week),
                "seven_day_opus" => (Some("Opus"), LimitPeriod::Week),
                "seven_day_sonnet" => (Some("Sonnet"), LimitPeriod::Week),
                // Claude Code calls it the Fable limit.
                "seven_day_overage_included" => (Some("Fable"), LimitPeriod::Week),
                _ => return None,
            };
            let used = window["utilization"].as_f64()? * 100.0;
            let resets_at = window["resetsAt"].as_i64().and_then(from_unix);
            Some(limit(models, period, used, resets_at, now))
        })
        .collect()
}

fn opencode_go_windows(answer: &Value, now: DateTime<Utc>) -> Vec<LimitWindow> {
    let usage = opencode_go::parse_usage(answer);
    [
        (usage.rolling, LimitPeriod::FiveHours),
        (usage.weekly, LimitPeriod::Week),
        (usage.monthly, LimitPeriod::Month),
    ]
    .into_iter()
    .filter_map(|(meter, period)| {
        let meter = meter?;
        let resets_at = meter.resets_at.as_deref().and_then(parse_time);
        Some(limit(None, period, meter.percent?, resets_at, now))
    })
    .collect()
}

fn antigravity_windows(answer: &Value, now: DateTime<Utc>) -> Result<Vec<LimitWindow>> {
    let id = answer["conversation_id"].as_str().unwrap_or_default();
    if answer["num_turns"].as_u64().unwrap_or(0) > 0 || !id.is_empty() {
        bail!("agy took the command for a prompt");
    }
    let groups = answer["command"]["data"]["groups"].as_array();
    let buckets = groups
        .into_iter()
        .flatten()
        .filter_map(|group| group["buckets"].as_array())
        .flatten();
    Ok(buckets
        .filter(|bucket| bucket["disabled"] != true)
        .filter_map(|bucket| {
            let models = match bucket["id"].as_str()?.split('-').next()? {
                "gemini" => "Gemini",
                "3p" => "Claude and GPT",
                _ => return None,
            };
            let period = match bucket["window"].as_str()? {
                "5h" => LimitPeriod::FiveHours,
                "weekly" => LimitPeriod::Week,
                _ => return None,
            };
            let used = (1.0 - bucket["remaining_fraction"].as_f64()?) * 100.0;
            let resets_at = bucket["reset_time"].as_str().and_then(parse_time);
            Some(limit(Some(models), period, used, resets_at, now))
        })
        .collect())
}

fn limit(
    models: Option<&str>,
    period: LimitPeriod,
    used_percent: f64,
    resets_at: Option<DateTime<Utc>>,
    read_at: DateTime<Utc>,
) -> LimitWindow {
    LimitWindow {
        models: models.map(ToOwned::to_owned),
        period,
        // Shares such as 0.29 are not exact in binary.
        used_percent: (used_percent.clamp(0.0, 100.0) * 100.0).round() / 100.0,
        resets_at,
        read_at,
    }
}

fn parse_time(text: &str) -> Option<DateTime<Utc>> {
    match text.parse::<i64>() {
        Ok(unix) => from_unix(unix),
        Err(_) => from_unix(DateTime::parse_from_rfc3339(text).ok()?.timestamp()),
    }
}

/// Seconds, or milliseconds when it is too large for them. A time in 1970 stands for none.
fn from_unix(time: i64) -> Option<DateTime<Utc>> {
    let seconds = if time > 100_000_000_000 {
        time / 1000
    } else {
        time
    };
    DateTime::from_timestamp(seconds, 0).filter(|_| seconds > 366 * 24 * 60 * 60)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::http::{HeaderMap, StatusCode};
    use axum::{Json, Router, routing::get};
    use serde_json::json;

    use super::*;

    /// Models, period, percent and reset time of each limit.
    fn lines(windows: &[LimitWindow]) -> Vec<String> {
        let line = |w: &LimitWindow| {
            let models = w.models.as_deref().unwrap_or("all");
            let reset = w.resets_at.map_or("never".into(), |at| at.to_rfc3339());
            format!("{models} {:?} {} {reset}", w.period, w.used_percent)
        };
        windows.iter().map(line).collect()
    }

    #[test]
    fn claude_code_names_its_limits_and_unknown_ones_are_left_out() {
        let update = json!({ "_meta": { "_claude/rateLimit": { "unifiedWindows": {
            "five_hour": { "utilization": 1.04, "resetsAt": 1_798_351_200 },
            "seven_day": { "utilization": 0.29, "resetsAt": 1_798_351_200 },
            "seven_day_overage_included": { "utilization": 0.004 },
            "seven_day_something": { "utilization": 0.5 },
            "seven_day_opus": { "status": "allowed" },
        }}}});
        assert_eq!(
            lines(&claude_windows(&update, Utc::now())),
            [
                "all FiveHours 100 2026-12-27T06:00:00+00:00",
                "all Week 29 2026-12-27T06:00:00+00:00",
                "Fable Week 0.4 never",
            ]
        );
        assert!(claude_windows(&json!({ "used": 1 }), Utc::now()).is_empty());
    }

    #[test]
    fn antigravity_says_what_is_left_of_each_group() {
        let mut answer = json!({ "num_turns": 0, "conversation_id": "", "command": { "data": { "groups": [
            { "buckets": [
                { "id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.996, "reset_time": "2026-12-29T09:00:00Z" },
                { "id": "gemini-5h", "window": "5h", "remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z" },
            ]},
            { "buckets": [
                { "id": "3p-weekly", "window": "weekly", "remaining_fraction": 0.25 },
                { "id": "3p-5h", "window": "5h", "remaining_fraction": 0.5, "disabled": true },
            ]},
        ]}}});
        assert_eq!(
            lines(&antigravity_windows(&answer, Utc::now()).unwrap()),
            [
                "Gemini Week 0.4 2026-12-29T09:00:00+00:00",
                "Gemini FiveHours 0 never",
                "Claude and GPT Week 75 never",
            ]
        );
        answer["num_turns"] = json!(1);
        assert!(antigravity_windows(&answer, Utc::now()).is_err());
    }

    /// Answers the first request with limits, and every later one with an error that holds the key.
    async fn go_server(asked: Arc<AtomicUsize>) -> String {
        let answer = move |headers: HeaderMap| async move {
            assert_eq!(headers["authorization"], "Bearer go-key");
            if asked.fetch_add(1, Ordering::SeqCst) > 0 {
                let error = json!({ "error": "go-key is not valid" });
                return (StatusCode::UNAUTHORIZED, Json(error));
            }
            let usage = json!({ "usage": {
                "rolling": { "status": "ok", "percent": 0, "resetsAt": "2099-01-01T05:00:00Z" },
                "weekly": { "status": "ok" },
                "monthly": { "status": "ok", "percent": 23, "resetsAt": "2099-01-17T00:00:00Z" },
            }});
            (StatusCode::OK, Json(usage))
        };
        let app = Router::new().route("/v1/usage", get(answer));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn opencode_go_is_asked_every_five_minutes_and_a_failure_keeps_the_last_answer() {
        let data = tempfile::TempDir::new().unwrap();
        let mut svc = CrabRuntimeServices::open(data.path().join("data")).unwrap();
        let key = svc.secrets.encrypt("go-key").unwrap();
        svc.storage
            .upsert_provider_account("opencode_go", "Go", &key, None, 1000, "USD", None)
            .unwrap();
        let space = SpaceId::from("space");
        let mut events = svc.storage.event_streams.subscribe(&space);
        let asked = Arc::new(AtomicUsize::new(0));
        let url = go_server(asked.clone()).await;
        let saved = |svc: &CrabRuntimeServices| {
            let summary = svc.storage.get_space_usage_summary(&space).unwrap();
            lines(&summary.limits[0].windows)
        };

        let both = tokio::join!(
            read_limits(&svc, &space, "opencode_go", "Go", &url),
            read_limits(&svc, &space, "opencode_go", "Go", &url),
        );
        assert!(both.0.is_ok() && both.1.is_ok());
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        assert_eq!(events.try_recv().unwrap().kind, "limits.changed");
        let first = [
            "all FiveHours 0 2099-01-01T05:00:00+00:00",
            "all Month 23 2099-01-17T00:00:00+00:00",
        ];
        assert_eq!(saved(&svc), first);

        svc.limit_reads = LimitReads::default();
        let failed = read_limits(&svc, &space, "opencode_go", "Go", &url).await;
        let error = format!("{:#}", failed.unwrap_err());
        assert!(
            error.contains("401") && !error.contains("go-key"),
            "{error}"
        );
        assert_eq!(saved(&svc), first);
        // The key of another provider does not go there.
        svc.storage
            .upsert_provider_account("openrouter", "Router", &key, None, 0, "USD", None)
            .unwrap();
        assert!(ask_opencode_go(&svc, "Router", &url).await.is_err());
        assert_eq!(asked.load(Ordering::SeqCst), 2);
        // A failure counts too.
        assert!(
            read_limits(&svc, &space, "opencode_go", "Go", &url)
                .await
                .is_ok()
        );
        assert_eq!(asked.load(Ordering::SeqCst), 2);
        assert!(events.try_recv().is_err());
    }
}
