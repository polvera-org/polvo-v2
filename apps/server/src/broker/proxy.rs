use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::types::{AgentId, RunId, SpaceId};
use anyhow::{Context, Result, bail};
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use uuid::Uuid;

/// A short-lived, run-scoped credential broker grant bound to one exact upstream origin.
#[derive(Clone)]
pub struct BrokerGrant {
    pub handle: String,
    pub space_id: SpaceId,
    pub agent_id: AgentId,
    pub run_id: RunId,
    pub alias: String,
    pub upstream_origin: String, // e.g. "https://api.linear.app" or "http://127.0.0.1:9999"
    pub scheme: String,          // "bearer" | "api_key_header" | "basic"
    pub header_name: String,
    secret: String,
    pub expires_at: Instant,
}

impl std::fmt::Debug for BrokerGrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrokerGrant")
            .field("handle", &self.handle)
            .field("space_id", &self.space_id)
            .field("agent_id", &self.agent_id)
            .field("run_id", &self.run_id)
            .field("alias", &self.alias)
            .field("upstream_origin", &self.upstream_origin)
            .field("scheme", &self.scheme)
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

/// Scoped HTTP credential broker completely separate from the UI control API.
/// Injects real secrets ONLY at the exact configured upstream origin, never follows redirects
/// (preventing credential forwarding on 3xx), and revokes live handles immediately.
#[derive(Clone)]
pub struct CredentialBroker {
    grants: Arc<RwLock<HashMap<String, BrokerGrant>>>,
    client: reqwest::Client,
    addr: SocketAddr,
}

impl CredentialBroker {
    /// Start the credential broker on an ephemeral loopback port (`127.0.0.1:0`).
    pub async fn start() -> Result<Self> {
        let grants: Arc<RwLock<HashMap<String, BrokerGrant>>> =
            Arc::new(RwLock::new(HashMap::new()));

        // CRITICAL: redirect::Policy::none() ensures credentials are NEVER forwarded on 3xx redirects.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .build()
            .context("failed to build broker reqwest client")?;

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .context("failed to bind credential broker listener")?;
        let addr = listener.local_addr()?;

        let broker = Self {
            grants,
            client,
            addr,
        };

        let app = Router::new()
            .route("/{handle}/{*rest}", any(proxy_handler))
            .route("/{handle}", any(proxy_root_handler))
            .with_state(broker.clone());

        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        Ok(broker)
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Validate that an upstream origin is a well-formed HTTPS origin (or loopback HTTP for local tests).
    pub fn validate_upstream_origin(origin: &str) -> Result<String> {
        let parsed = url::Url::parse(origin.trim()).context("invalid upstream_origin URL")?;
        let host = parsed
            .host_str()
            .ok_or_else(|| anyhow::anyhow!("upstream_origin must include a host"))?;
        let is_https = parsed.scheme() == "https";
        let is_loopback_http =
            parsed.scheme() == "http" && (host == "127.0.0.1" || host == "localhost");
        if !is_https && !is_loopback_http {
            bail!("upstream_origin must use https:// (or loopback http:// for local testing)");
        }
        if !parsed.username().is_empty() || parsed.password().is_some() {
            bail!("upstream_origin must not contain embedded credentials");
        }
        if parsed.path() != "/" && !parsed.path().is_empty() {
            bail!("upstream_origin must be an origin without a path");
        }
        let port_part = parsed.port().map(|p| format!(":{p}")).unwrap_or_default();
        Ok(format!("{}://{}{}", parsed.scheme(), host, port_part))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn mint_handle(
        &self,
        space_id: &SpaceId,
        agent_id: &AgentId,
        run_id: &RunId,
        alias: &str,
        upstream_origin: &str,
        scheme: &str,
        header_name: &str,
        secret: String,
        ttl: Duration,
    ) -> Result<String> {
        let normalized_origin = Self::validate_upstream_origin(upstream_origin)?;
        let handle = format!("brk_{}", Uuid::new_v4().simple());
        let grant = BrokerGrant {
            handle: handle.clone(),
            space_id: space_id.clone(),
            agent_id: agent_id.clone(),
            run_id: run_id.clone(),
            alias: alias.to_string(),
            upstream_origin: normalized_origin,
            scheme: scheme.to_string(),
            header_name: header_name.to_string(),
            secret,
            expires_at: Instant::now() + ttl,
        };
        self.grants.write().await.insert(handle.clone(), grant);
        Ok(handle)
    }

    /// Immediately revoke all active broker handles for a run (on cancel or teardown).
    pub async fn revoke_run(&self, run_id: &RunId) {
        self.grants.write().await.retain(|_, g| g.run_id != *run_id);
    }

    /// Immediately revoke all active broker handles for a credential alias in a space.
    pub async fn revoke_credential(&self, space_id: &SpaceId, alias: &str) {
        self.grants
            .write()
            .await
            .retain(|_, g| !(g.space_id == *space_id && g.alias == alias));
    }

    /// Immediately revoke one specific handle.
    pub async fn revoke_handle(&self, handle: &str) {
        self.grants.write().await.remove(handle);
    }

    async fn lookup_active(&self, handle: &str) -> Option<BrokerGrant> {
        let now = Instant::now();
        let map = self.grants.read().await;
        let grant = map.get(handle)?;
        if grant.expires_at <= now {
            return None;
        }
        Some(grant.clone())
    }
}

async fn proxy_root_handler(
    State(broker): State<CredentialBroker>,
    Path(handle): Path<String>,
    req: Request<Body>,
) -> Response {
    forward_request(broker, handle, String::new(), req).await
}

async fn proxy_handler(
    State(broker): State<CredentialBroker>,
    Path((handle, rest)): Path<(String, String)>,
    req: Request<Body>,
) -> Response {
    forward_request(broker, handle, rest, req).await
}

async fn forward_request(
    broker: CredentialBroker,
    handle: String,
    rest: String,
    req: Request<Body>,
) -> Response {
    let Some(grant) = broker.lookup_active(&handle).await else {
        return (
            StatusCode::UNAUTHORIZED,
            "Credential handle is invalid, expired, or revoked",
        )
            .into_response();
    };

    // Reject path attempts that try to override origin/host (e.g. `//evil.com` or `https://...`)
    if rest.starts_with('/') || rest.contains("://") || rest.contains("..") {
        return (
            StatusCode::BAD_REQUEST,
            "Target path must be relative to the bound upstream origin",
        )
            .into_response();
    }

    let query = req
        .uri()
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let target_url = if rest.is_empty() {
        format!("{}/{query}", grant.upstream_origin)
    } else {
        format!("{}/{rest}{query}", grant.upstream_origin)
    };

    // Verify the final parsed URL still matches the exact bound upstream origin
    let Ok(parsed_target) = url::Url::parse(&target_url) else {
        return (StatusCode::BAD_REQUEST, "Malformed target URL").into_response();
    };
    let Ok(parsed_origin) = url::Url::parse(&grant.upstream_origin) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Invalid bound origin").into_response();
    };
    if parsed_target.origin() != parsed_origin.origin() {
        return (
            StatusCode::FORBIDDEN,
            "Target origin mismatch; broker rejects arbitrary targets",
        )
            .into_response();
    }

    let method = reqwest::Method::from_bytes(req.method().as_str().as_bytes())
        .unwrap_or(reqwest::Method::GET);
    let headers = req.headers().clone();
    let body_bytes = match axum::body::to_bytes(req.into_body(), 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::PAYLOAD_TOO_LARGE, "Request body too large").into_response(),
    };

    let mut outbound = broker.client.request(method, target_url);

    // Forward safe headers, stripping host & any inbound auth headers
    for (k, v) in &headers {
        let name = k.as_str().to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "host" | "authorization" | "proxy-authorization" | "connection" | "content-length"
        ) || name == grant.header_name.to_ascii_lowercase()
        {
            continue;
        }
        if let Ok(val) = v.to_str() {
            outbound = outbound.header(k.as_str(), val);
        }
    }

    // Inject the real secret ONLY for this exact upstream origin
    match grant.scheme.as_str() {
        "bearer" => {
            outbound = outbound.header("Authorization", format!("Bearer {}", grant.secret));
        }
        "api_key_header" => {
            let hdr = if grant.header_name.trim().is_empty() {
                "X-API-Key"
            } else {
                grant.header_name.as_str()
            };
            outbound = outbound.header(hdr, grant.secret.as_str());
        }
        "basic" => {
            let encoded = B64.encode(grant.secret.as_bytes());
            outbound = outbound.header("Authorization", format!("Basic {encoded}"));
        }
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                "Unsupported credential injection scheme",
            )
                .into_response();
        }
    }

    if !body_bytes.is_empty() {
        outbound = outbound.body(body_bytes);
    }

    let upstream_resp = match outbound.send().await {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("Upstream request failed: {e}"),
            )
                .into_response();
        }
    };

    let status =
        StatusCode::from_u16(upstream_resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);

    // Never follow redirects and never leak secret headers back
    if status.is_redirection() {
        return (
            StatusCode::BAD_GATEWAY,
            "Upstream redirect blocked by credential broker (no credential forwarding)",
        )
            .into_response();
    }

    let resp_headers = upstream_resp.headers().clone();
    let resp_bytes = upstream_resp.bytes().await.unwrap_or_default();

    let mut out = (status, resp_bytes).into_response();
    for (k, v) in &resp_headers {
        let name = k.as_str().to_ascii_lowercase();
        if matches!(name.as_str(), "content-type" | "x-request-id")
            && let (Ok(hn), Ok(hv)) = (
                HeaderName::from_bytes(k.as_str().as_bytes()),
                HeaderValue::from_bytes(v.as_bytes()),
            )
        {
            out.headers_mut().insert(hn, hv);
        }
    }
    out
}

/// Generate an isolated sandbox Git credential helper script bound to one fixed host.
/// Never embeds the PAT in `.git/config`, remote URLs, or guest environment variables.
pub fn build_git_credential_helper_script(
    provider_host: &str,
    broker_port: u16,
    git_handle: &str,
) -> String {
    format!(
        r#"#!/bin/sh
# Polvo isolated Git credential helper (fixed host: {provider_host})
if [ "$1" != "get" ]; then exit 0; fi
host=""
while IFS='=' read -r k v; do
  [ -z "$k" ] && break
  if [ "$k" = "host" ]; then host="$v"; fi
done
if [ "$host" = "{provider_host}" ]; then
  curl -fsS "http://127.0.0.1:{broker_port}/{git_handle}" || exit 1
fi
"#
    )
}
