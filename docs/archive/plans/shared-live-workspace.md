# Shared live workspace

Issue #4. Files shows the real folders live. Paths are in `apps/server/src` (S) or `apps/web/src` (W).

## What we learned

- A worktree works on the host only if projects are mounted at their real path (tested).
- Sandcrab refuses equal or nested mounts (`hostmount.rs:249`).
- A draft is saved with the newest listed revision (W `app/useSpace.ts:88`), so a live reload loses the agent's work.
- A failed reload empties the space (W `app/useSpace.ts:39`). A folder that vanishes during listing fails it (S `spaces/fs.rs:194`).
- Listing 20,000 files takes 1 s, or 47 ms without hashes and links (tested).
- The stream drops late events (S `http/threads.rs:166`, reproduced).
- Git refuses to merge over or remove uncommitted changes (tested).

## Decisions

1. **Real paths.** A project equal to or inside another is not mounted again. The prompt gives each path and its name in Files.
2. **Worktrees are `.worktrees/<task>`**, kept out of Git status by `.git/info/exclude`. Files shows it as "Parallel tasks". Agents do this, never with force, stash or reset. If Git refuses, they keep the worktree and tell the user.
3. **Others at work:** the prompt lists active runs of agents that share a project (S `storage/sqlite/usage_summary.rs:150`).
4. **The stream is live only.** When it opens, every part reloads. A client that lags is disconnected. Replay, resets and the gap rule go.
5. **`files.changed` and `plans.changed`** carry no data and are not saved.
6. **One dependency: `notify`.** The alternative lists all folders each second. Each stream has a watcher that never follows links. If it fails, Polvo logs it.
7. **Stale files:** exact-match edits already fail. Prompt: reread before replacing a whole file.

## Steps

Tracks 1-2, 3-4 and 5-6 can run in parallel. 7 needs 4 and 5.

- [x] 1. Mount real paths (S `runtime/crab/context.rs:168`). Refuse to attach a folder that holds Polvo's data, or that the sandbox cannot mount at its real path. Test: `turn_environment.rs`.
- [x] 2. Prompt. Plan messages start with the task. Live tests: parallel steps make, merge and remove worktrees; a simple chat makes none.
- [x] 3. Drafts keep their base revision and survive deletion of the file. Conflicts offer "Save mine". Browser test.
- [x] 4. List without hashes or links, skip what vanishes, reread loaded files. A failed reload keeps the list.
- [x] 5. One stream per tab, reopened if it closes. Chats hold events until their snapshot arrives. Test: `live-scripted.spec.ts`.
- [x] 6. Plans and usage (one hook, not two) reload on events; timers go. Test: `plan-progress.spec.ts`.
- [x] 7. Watch the space and its projects, except skipped folders, at most 2 events a second. Watch again when projects change. Tests: sandbox and outside writes show within 2 s; reads send nothing.

`overlapping_turns.rs` proves the rest.
