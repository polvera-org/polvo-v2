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

- Vendor CLI / ACP redistribution terms (Claude Code, Antigravity) — to be confirmed separately once vendor probes run.
- `qmd` and its runtime licensing/architecture support inside the Sandcrab guest image — to be verified during Phase 1.3 / wiki integration.
- Rust crate dependency license audit (`cargo-deny` or equivalent) after `Cargo.lock` stabilizes.
