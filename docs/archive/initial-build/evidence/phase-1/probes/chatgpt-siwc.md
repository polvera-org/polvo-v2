> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../../README.md).

# ChatGPT (`siwc`) Live Rust Probe Report

**Status:** **PARTIAL / AUTH & STREAMING CONFIRMED** (live OAuth login, token retrieval, `OpenAiResponses` streaming call succeeded; completion blocked by account usage limit `subscription_sharing_usage_limit_exceeded`).  
**Date:** 2026-12-19  
**Host / Sandcrab:** macOS `arm64`, Sandcrab pin `d616b4c06034d88e441772438627055faa7573aa`

## Login Flow

- Command: `cargo run --manifest-path /tmp/polvo-p1/sandcrab/Cargo.toml -p sandcrab-agent --bin crab -- login chatgpt`
- Callback listener bound `127.0.0.1:51858/auth/callback` (5-minute timeout), PKCE S256, `originator=crab`.
- **Quirk discovered:** `crab` ignored `SANDCRAB_STATE_DIR` and wrote `chatgpt.json` (`0600`) to `~/.sandcrab/agent/chatgpt.json` (`SANDCRAB_HOME` or default). In Polvo, always pass the explicit path via `SiwcAuth::new(&path, Issuer::openai())`.
- No tokens, JWTs, OAuth codes, or personal email addresses are recorded here.

## Rust Library Probe (`probe_provider_chatgpt_siwc`)

Command:
```sh
POLVO_PROBE_CHATGPT_MODEL=gpt-6.3-astra POLVO_CHATGPT_FILE=~/.sandcrab/agent/chatgpt.json \
  cargo test -p polvo --test sandbox_boundaries_live probe_provider_chatgpt_siwc -- --ignored --nocapture
```

Observed results:
1. **`SiwcAuth::token()`:** OK (`elapsed_ms=0–7`, token length `2106`, no secrets logged).
2. **`GET https://api.openai.com/v1/models` with `originator: crab`:** `200`, returned plan model list starting with `gpt-6.3-astra`. *(Without `originator: crab`, the endpoint returns an empty list.)*
3. **Unsupported model check:** `gpt-5.4-mini`, `gpt-5.4`, `gpt-5.3-codex` returned HTTP `400 model_not_available` (`not supported when using Codex with a ChatGPT account`).
4. **Live streaming call (`gpt-6.3-astra`, `https://api.openai.com/v1`, `OpenAiResponses`):** Authenticated and opened stream (`770ms` total), returned typed error:
   ```text
   StreamApi { kind: "insufficient_credits", message: "subscription_sharing_usage_limit_exceeded: The ChatGPT user has reached their Subscription Sharing usage limit. Ask the user to try again after their usage limit resets or use an API key instead." }
   ```

## Findings / Notes

- `polvo` can drive Sandcrab's `SiwcAuth` + `ProviderArg::Chatgpt` (`OpenAiResponses`) directly from Rust library code without a CLI subprocess.
- The ChatGPT plan endpoint enforces `subscription_sharing_usage_limit_exceeded` as a typed `insufficient_credits` error — good UX requirement for Phase 4/7 error messaging.
- Full completion text + token usage on `gpt-6.3-astra` remains to be re-run after the account's usage limit resets (or with an OpenAI API key).
