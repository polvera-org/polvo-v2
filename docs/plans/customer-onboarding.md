# Customer onboarding

Issue #2. A new user goes from install to a first useful reply without reading docs.

## What the code does today

- The server prints the pairing code and opens the browser at the bare address. The first screen asks the user to copy the code from the terminal. The installer with a service says to read the code in the logs.
- `FirstUseSpace` asks for an absolute folder path, typed by hand. The **Add space** dialog and **Settings › Space › Projects** do the same. Nothing lists folders.
- `FirstUseProvider` shows only in live mode. It opens Settings › Credentials and checks nothing. No route checks an account.
- A new space's main agent uses the space default model, `subq-savant-latest`. A Crab turn sends it to the newest API account. After a ChatGPT login the first turn sends a SubQ model name to ChatGPT and fails.
- With no account, the chat's model picker shows "Use space default · SubQ Savant · Crab", as if it were ready. The empty chat says "Send a message to start a live run on Main".
- The theme is set by `SpaceApp`, so the sign-in screen follows the system theme, not the stored one.
- `Identity` (name, role, look) and the personality editor exist in Settings › Agents. The provider grid and its three editors exist in Settings › Credentials. Both can be reused as they are.

## Decisions

1. **The link carries the code.** The server prints `Open http://127.0.0.1:4141/#code=…` (the public address with `--public-url`) and opens the browser at it. The installer, after it starts the service, waits up to 10 s for `pairing-code` in the data folder and prints the same link. A fragment never reaches the server or its logs.
2. **One first screen.** It reads `#code=`, removes it from the address at once, and asks only for a new password. Without a code, or after `wrong_pairing_code`, the code field shows with where to find it.
3. **Onboarding is one component**, `domains/onboarding/Onboarding`, shown when the signed-in owner has no space. Steps: space, main agent, model, project. It keeps its step in memory. A reload after the space exists opens the app, which says what is missing (decision 8). No step counter.
4. **Folder picker.** `GET /api/v1/folders?path=` lists the folders in `path`, or in the home folder without it. It leaves out files and dot folders, and lists the nearest existing folder when `path` is missing. It needs the login. `FolderPicker` uses it, in the space step, the **Add space** dialog and **Attach project**. Every typed path goes.
5. **Space step:** New or Existing folder. New has the name "My space" and the location `~/Polvo`, both editable; the folder is the location plus the name. Existing folder picks a folder and says that Polvo makes it a space if it is not one. Both call `POST /api/v1/spaces`, unchanged. The **Add space** dialog shows the same form.
6. **Main agent step:** `Identity` and the personality editor, prefilled from the space's main agent. Continue saves only what changed.
7. **Model step:** the provider grid and editors of Settings › Credentials, moved into `ProviderAccounts` and used in both places. When an account exists, the step checks the newest one and points the main agent at it on Continue (`pointMainAgentAt`): an API account sets the space default model to the provider's first model; Claude Code and Antigravity set the main agent's harness, account and model. Skippable. `ProviderAccounts` points the main agent at the first account connected, so a skipped step finished in Settings works too.
   - **Check:** `POST /api/v1/credentials/providers/{id}/check` with `{model}` sends one request, "Reply with OK.", and answers `204` or `400 provider_check_failed` with the provider's error. Claude Code and Antigravity have no such call: their smallest call starts a sandbox, so the step says that their first reply checks the login. The scripted runtime calls no model, so there it answers `204`.
8. **What is missing shows where it matters.** One rule: no model when there is no provider account and the health check has no provider key. Then the chat's model picker is a **Connect a model** button and the composer says so; both open Settings › Credentials. No checklist.
9. **Project step:** `SpaceProjects`, unchanged apart from the picker. An agent mounts only the projects it lists, so **Finish** adds the attached ones to the main agent. The Git account stays in Settings › Space. Optional.
10. **First message:** the empty chat shows a suggested prompt that fills the composer. It names the agent's first project, from the context line, when there is one.
11. **The theme is set by `App`**, so every screen uses the stored theme. Until the owner picks one, it is `system`.
12. **Delete** `FirstUseSpace`, `FirstUseProvider`, the `skipProvider` and `openCredentials` state of `App`, and the typed path inputs.

## Steps

- [x] Plan.
- [x] Server: link with the code, `GET /api/v1/folders`, the account check. Tests.
- [x] Installer prints the link.
- [x] Web: first screen, folder picker, onboarding, Add space and Attach project with the picker.
- [x] Web: what is missing, suggested prompt, theme in `App`. Delete the old screens.
- [x] Contract, `CHANGES.md`, `docs/install.md`.
- [x] E2e: skip the model and see what is missing; every step. Screenshots light, dark, 800×600, phone.
- [x] Review fixes: the main agent gets the attached project and the first account connected anywhere; the theme follows the system until picked; Continue stays in sight; the installer drops a stale code.

## Not here

Several personalities to pick from, agent teams, a sandbox run to check Claude Code or Antigravity, a guided tour of the app.
