> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../README.md).

# Phase 1 Rights & Licensing Inventory

**Date:** 2026-12-19  
**Base revision:** `68784b7`

> **Open owner decision:** Polvo v2 has **no root `LICENSE` file** yet. Confirm the final repository license, retention/replacement of AGPL-3.0-only adapted assets, and third-party vendor redistribution terms before public shipping or release. This does **not** block local Phase 1 development and testing.

## Repository Code & Adapted Assets

| Asset / Path | Source / Provenance | License | Distribution Status |
|---|---|---|---|
| Root repository (`polvo-v2`) | Polvera org | **None declared** (no root `LICENSE`) | Open owner decision |
| `apps/web/src/character/**` and favicon (`apps/web/public/polvo.svg`) | Adapted from `polvo-bot` v0.5.5 (`f20aedb0`), `feat/crab-character` (`1ef049d9`), and UI tokens (`a78809d5`) | **AGPL-3.0-only** (`apps/web/src/character/LICENSE`) | Open owner decision: confirm AGPL compatibility or replace before distribution |
| `sandcrab-agent` & `sandcrab-sdk` (`d616b4c06034d88e441772438627055faa7573aa`) | `https://github.com/polvera-org/sandcrab` | **Apache-2.0** (`../sandcrab/LICENSE`) | Compatible; verify Apache-2.0 NOTICE retention at release |

## Direct Web Dependencies (`package.json`)

Licenses extracted from `node_modules/<pkg>/package.json` on 2026-12-19.

| Package | Version | License |
|---|---|---|
| `@fontsource-variable/inter` | `5.3.2` | `OFL-1.1` |
| `@phosphor-icons/react` | `2.1.10` | `MIT` |
| `@tiptap/markdown` | `3.35.3` | `MIT` |
| `@tiptap/pm` | `3.35.3` | `MIT` |
| `@tiptap/react` | `3.35.3` | `MIT` |
| `@tiptap/starter-kit` | `3.35.3` | `MIT` |
| `@types/react` | `19.3.4` | `MIT` |
| `@types/react-dom` | `19.3.0` | `MIT` |
| `@vitejs/plugin-react` | `5.2.0` | `MIT` |
| `beautiful-mermaid` | `1.1.3` | `MIT` |
| `mdast-util-from-markdown` | `2.1.0` | `MIT` |
| `mdast-util-to-string` | `4.0.0` | `MIT` |
| `react` | `19.3.1` | `MIT` |
| `react-dom` | `19.3.1` | `MIT` |
| `react-markdown` | `10.1.0` | `MIT` |
| `typescript` | `5.9.3` | `Apache-2.0` |
| `vite` | `7.3.8` | `MIT` |
| `yaml` | `2.9.0` | `ISC` |

## Separate Checks Needed Before Release

- Vendor CLI / ACP redistribution and usage terms (Claude Code, Antigravity, Gemini CLI, Codex CLI, ACP spec, qmd) — see [Vendor harness usage — owner position](#vendor-harness-usage--owner-position-2026-12-19) and the vendor terms check below.
- `qmd` and its runtime licensing/architecture support inside the Sandcrab guest image — to be verified during Phase 1.3 / wiki integration.
- Rust crate dependency license audit (`cargo-deny` or equivalent) after `Cargo.lock` stabilizes.

## Vendor harness usage — owner position (2026-12-19)

The owner's position is that launching vendor coding agents through ACP or their CLI is proper use (citing Hermes Agent and OpenClaw as precedent):

- **Model:** BYOK / "bring your own coding agent" — each user signs in with their own subscription or API key for their own work, orchestrated by Polvo's agents.
- **No resale:** Polvo does not plan to resell subscription inference or subscription costs.
- **Deployment:** Primarily self-hosted, with a possible future Polvera-hosted service where users still bring their own credentials/keys with no resale of subscription costs.
- **Verification requested:** Check the vendor licenses and terms (below) and flag any conflicts with this position. Vendor programs continue to run inside the guest sandbox, not as host CLIs.
- **Pending vendor clarification:** The owner is emailing Anthropic and Google directly to confirm BYO-subscription use through Polvo's ACP/CLI harnesses. If either denies it, Polvo removes that vendor option or adapts it to a permitted mode (e.g. API-key-only). Status: awaiting reply.

### Specific clauses to cite / ask about in pending emails

- **Anthropic:**
  - `code.claude.com/docs/en/legal-and-compliance` statements barring third-party developers from offering `claude.ai` login or routing requests through Free/Pro/Max/Ultra credentials, including apps built on the Claude Agent SDK (`@agentclientprotocol/claude-agent-acp` depends on `@anthropic-ai/claude-agent-sdk`).
  - Whether Commercial Terms preinstall/unmodified-binary conditions apply to self-hosted or Polvera-hosted isolated sandboxes where users install Claude Code at runtime with their own credentials.
- **Google:**
  - `antigravity.google/terms` (Google Antigravity Additional Terms): confirm permitted wrapping of the unmodified `agy` binary via ACP / headless mode (`agy -p`) / subagent for individual users bringing their own subscription, and confirm the boundary between self-hosted vs hosted per-user isolated sandboxes.
  - Gemini CLI (`google-gemini/gemini-cli`): confirm running unmodified `gemini --acp` subprocess with the user's own session vs API key (distinct from unauthorized third-party OAuth proxying).

## Vendor terms check

> **Not legal advice; terms as of 2026-12-19.**
> *Note: DeepAPI CLI was not available in the research environment, so findings used `search_web` against publicly indexed official docs and repos. Confirm exact current wording on each vendor's live legal page before shipping or launching a hosted offering.*

| Vendor / Tool | License | Redistribution (bundle vs runtime install) | Subscription-login via harness | Hosted vs self-hosted | Risk | Source URLs |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Claude Code (CLI & Agent SDK)** | **Proprietary** (`anthropics/claude-code` `LICENSE.md`); TS `@anthropic-ai/claude-agent-sdk` under Anthropic Commercial Terms | **Runtime install preferred.** Preinstall in hosted sandboxes conditionally allowed under Commercial Terms only if unmodified, built-in auth intact, no resale/intermediation | **High friction.** Users may sign into unmodified binary directly; **prohibited** for 3P apps (incl. Agent SDK) to offer `claude.ai` OAuth login or route Free/Pro/Max/Ultra creds without prior approval | Consumer Terms (individual) vs Commercial Terms (product/hosted sandbox) | **High** (sub OAuth / hosted) / **Med** (API key) | https://code.claude.com/docs/en/legal-and-compliance · https://github.com/anthropics/claude-code |
| **Claude Code ACP adapter** (`@agentclientprotocol/claude-agent-acp`) | **Apache-2.0** (adapter source); transitive dep on proprietary `@anthropic-ai/claude-agent-sdk` | Adapter source bundleable; **do not** bake proprietary Anthropic SDK/CLI binary—install at runtime | **Inherits Anthropic restriction:** no 3P `claude.ai` login/rate limits without approval; API keys / Bedrock / Vertex / Foundry are the clear path | Same Commercial vs Consumer split as Claude Code | **High** (sub OAuth) / **Med** (API key / 3P) | https://github.com/agentclientprotocol/claude-agent-acp · https://www.npmjs.com/package/@agentclientprotocol/claude-agent-acp |
| **Google Antigravity (`agy` CLI)** | **Proprietary** (Google ToS + Antigravity Additional Terms) | **Runtime install required.** No OSS redistribution license | **Permitted via unmodified runtime** (ACP, subagent, `agy -p`). **Strictly prohibits** extracting/forwarding OAuth tokens or acting as a raw model proxy | Personal tiers vs Workspace/Enterprise; no pooling/sharing/reselling entitlements | **Med** | https://antigravity.google/terms |
| **Gemini CLI** | **Apache-2.0** (CLI code); backend under Google ToS / Code Assist / API terms | Bundling permitted with notices; runtime install cleaner for updates | Official `gemini --acp` or API key safer; backend ToS restrict unauthorized 3P OAuth proxies | Individual OAuth vs Workspace/API key; no multi-user pooling | **Med** (med-high if 3P OAuth proxying) | https://geminicli.com · https://github.com/google-gemini/gemini-cli |
| **OpenAI Codex CLI & ChatGPT sign-in** | **Apache-2.0** (`openai/codex`); backend under OpenAI ToS / Business terms | Bundling permitted with notices; runtime install preferred | Official CLI / app-server flows (`~/.codex/auth.json`, `--device-auth`) supported; subject to ToS against extraction/abuse/rate-limit bypass | Personal vs Team/Enterprise privacy defaults; hosted custody of `auth.json` adds security/ToS risk | **Med** | https://github.com/openai/codex · https://openai.com/policies/terms-of-use |
| **ACP spec & SDKs** | **Apache-2.0** | Freely redistributable/embeddable with notices | N/A (transport only; vendor terms apply per agent) | No restriction | **Low** | https://github.com/agentclientprotocol/agent-client-protocol · https://agentclientprotocol.com |
| **`qmd` & runtime (Bun / Node.js)** | `qmd`: **MIT**; **Node.js**: **MIT** (V8 BSD); **Bun**: **MIT** *statically linking JavaScriptCore (**LGPL-2.0**)* | `qmd` + **Node.js** freely bundleable; redistributing bundled **Bun** triggers **LGPL-2.0** relinking duties | N/A (local on-device search) | Bun LGPL triggers on *distribution*, not internal server-side execution | **Low** (Node.js) / **Med** (bundled Bun) | https://github.com/tobi/qmd · https://bun.com/docs/runtime/license |

### Precedent note (Hermes Agent & OpenClaw — not legal authority)

- Both historically supported reusing consumer OAuth login sessions alongside API keys.
- Following Anthropic enforcement against continuous automated workloads on consumer OAuth plans (April 2026), operators shifted toward unmodified CLI subprocesses, pay-as-you-go API keys for autonomous/hosted workflows, and model diversification.

### Conflicts with owner position

1. **Claude Code & `claude-agent-acp` subscription login (direct conflict):** Anthropic bars third-party apps (including Agent SDK apps) from offering `claude.ai` login or routing Free/Pro/Max/Ultra credentials without prior approval. API keys / Bedrock / Vertex / Foundry are the unambiguous compliant path unless approved.
2. **Hosted BYO-credential Claude Code sandbox (conditional conflict):** Triggers Anthropic Commercial Terms (unmodified binary, all built-in auth intact, no resale/intermediation).
3. **OAuth token extraction/forwarding across all three vendors (direct conflict if attempted):** Anthropic, Google, and OpenAI prohibit or penalize extracting OAuth credentials out of the official runtime to proxy requests.
4. **Bun LGPL-2.0 static linking (distribution conflict if bundled):** Bundling Bun in a distributed guest image triggers LGPL-2.0 relinking obligations; use Node.js (MIT) or runtime install instead.
5. **Antigravity & Claude Code binary bundling:** No OSS redistribution license for `agy`; Claude Code bundling requires Commercial Terms compliance.

### Recommended distribution approach

- **Runtime install from official vendor source** inside the user's isolated guest; never bake proprietary vendor binaries (`claude`, `agy`) into distributed base guest images.
- **Open-source components** (ACP spec/SDKs, Gemini CLI, Codex CLI, `claude-agent-acp` source, `qmd` + Node.js) may be bundled with notices or installed at runtime. Use Node.js (MIT) for `qmd` to avoid Bun's LGPL-2.0 bundling duty.
- **No prohibited bundling blocks Phase 1.3 probes:** every vendor ACP program can be installed at runtime inside the guest from its official source.
- **Auth architecture:** invoke unmodified vendor CLI/ACP subprocesses only; never extract, copy, or proxy vendor OAuth tokens. Default Claude Code integration to BYO API key / Bedrock / Vertex / Foundry unless Anthropic grants written approval.
