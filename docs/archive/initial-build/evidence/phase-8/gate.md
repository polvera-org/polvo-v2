> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../README.md).

# Phase 8 gate

Verified on this machine against the built web app, `./scripts/check.sh --skip-install`, and a packaged macOS release binary.

## What passed

- Overview for the selected space shows recorded tokens, cache, spend, and activity from local records. Monthly spend is marked partial when charges are missing. The working-now card includes the current run count.
- Subscription quota cards appear only for ChatGPT, Claude, and Antigravity logins, and each card is labeled **Preview · sample quota**. API-key accounts, including Anthropic, do not get quota cards. Quota cards are scoped to the selected billing space.
- Settings → Credentials lists configured API-key and coding-agent accounts, including Anthropic.
- Workspace chat, wiki files, history, and the combined model picker work against the live server.
- The standalone Atlas Studio mock fallback is gone. Without a backend, the page asks to start the Polvo server. Production chat, credentials, and plan parsing no longer fall back to demo fixtures.
- `LiveChatPane`, `LiveWorkspacePanels`, `LiveCredentialsPanel`, `LiveSpaceGitPanel`, `useLiveThread`, `live.css`, and backend `runtime/live` are no longer production module names.
- Plan task dialogs stay usable while a plan is still running.
- Rust formatting, clippy, tests, web unit tests, production build, and Playwright e2e passed. Live Docker tests stayed ignored.
- `./scripts/package.sh` produced `dist/release/polvo-0.1.0-macos-aarch64.tar.gz`.
- `./scripts/rehearse-install.sh` installed that tarball into a temporary prefix, served the embedded UI from outside the source tree, created a space, attached a project, restarted, reconnected, and uninstalled without deleting the space or project.
- Git status and tracked files were inspected for accidental secrets and runtime databases. Test canaries remain in fixture tests only.

## Still unverified

- Clean-machine hub journey: create space → attach project → direct chat → parallel plan → inspect child and file → restart → resolve proposal → reconcile Overview
- Linux install/restart/uninstall rehearsal on a real Linux host. CI is set up to build Linux x86_64 tarballs, but those jobs have not run from this session.
- Database backup and restore rehearsal
- Live disposable-remote PAT push
- Live Docker / SubQ vertical slice unless `POLVO_LIVE=1`
- Keyboard and reduced-motion checks beyond the existing Playwright coverage
- Intel Mac release artifacts

## Deferred product defaults

- AGPL provenance is recorded; there is still no root `LICENSE` file
- Subscription fees stay attributed to one billing space
- Newly created specialists persist in the space

## Supported release targets

- macOS Apple Silicon
- Linux x86_64

See [install.md](../../../../install.md) and [release.md](../../../../release.md).
