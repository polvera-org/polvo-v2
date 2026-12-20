> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# 2 · Spaces, projects and invisible versioning

[Plan](initial-plan.md) · Previous: [Foundation](initial-plan-phase-1.md) · Next: [Web](initial-plan-phase-3.md) · Companion: [Wiki](initial-plan-wiki.md)

**Goal:** a folder becomes a versioned workspace without requiring Git knowledge, an account or network access.

```text
space.yaml                  # schema version, stable ID, title, main_agent ID
agents/polvo/agent.yaml     # permanent ID, editable display, character, model, skills, projects, delegates, aliases
agents/polvo/SOUL.md        # personality and editable working preferences
agents/polvo/avatar.webp    # optional resized avatar; preserve shape and color in agent.yaml
agents/polvo/MEMORY.md      # short index and durable facts
agents/polvo/memory/*.md    # linked personal notes
skills/<id>/SKILL.md        # optional sibling resources
wiki/index.md               # shared knowledge entry point
projects/<id>.yaml          # portable description, optional safe remote, never local path
```

## 2.1 Bootstrap and reopen

- [x] Create in a new or empty selected directory with a distinct Git root, an initial commit, one recognizable Polvo character, a starter skill and a wiki home. Never modify global Git settings or require configured author identity; provide a local fallback identity for app checkpoints.
- [x] Enforce one valid `main_agent` reference per space, initially `polvo`. Resolve by stable ID, not name. Promotion is one atomic config change; never transfer chats, service grants or personality. Built-in workspace operations and default delegation follow the role, not editable SOUL. Reject deleting the main agent or clearing the reference at the Rust boundary, including racing writes. On load repair missing references deterministically (Polvo, otherwise first valid agent, otherwise seed Polvo) without overwriting user files. Report repairs.
- [ ] Reuse profiles only through explicit space membership. Link stable profile and space-local agent IDs on this installation; never infer sharing from a matching folder, name or starter ID. Keep a portable snapshot of name, role, appearance and SOUL in each linked repo. Propagate authorized user edits with revision checks; a clone cannot auto-link itself. A space-local agent change must not silently publish into another space. Resolve divergent edits before propagating.
- [x] Validate root, version and stable IDs. Register locally by space ID and canonical root. Recognize moves versus duplicate clones; separate local bindings. On clone, preview missing projects and accounts, never silently resolve credentials by matching names or launch work.
- [x] Keep SQLite, journals, local bindings, layouts, indexes, secrets and temporary files outside Git. Ensure the space never captures attached project contents or history.

**Accept:** offline first run with no Git identity creates exactly one agent and a clean initial checkpoint. Move and reopen, then clone. Memory follows; account bindings and chats do not. An unrelated nonempty directory is untouched.

## 2.2 One write path

- [x] Define versioned Rust types validating IDs, references, delegation edges, credentials by alias and harness settings. Report file and field diagnostics. Preserve unrelated YAML fields, formatting where feasible, and Markdown bytes.
- [x] Implement root-confined list/read/create/save with safe relative paths, revision checks, atomic replacements and explicit conflicts. Stage complete new agent directories before publishing. Protect the current main agent from deletion and offer repair after external changes.
- [x] Watch external edits and Git checkouts; coalesce own writes and rescan after overflow. Preserve unsaved drafts. Invalid config blocks affected launches, not browsing or repair. Refresh the wiki link graph per the companion contract.

**Accept:** external SOUL edits appear in Settings. Two saves of one revision cannot silently overwrite one another. Invalid YAML identifies the file and fix. Reject symlink escapes, traversal and overlapping protected roots.

## 2.3 Attach any project

- [x] Accept an existing repository, ordinary folder or new empty directory. Bind an alias to its canonical local path outside Git. Recognize worktrees and parent repositories before initializing anything. Never accidentally version an ancestor or turn an arbitrary parent repo into the project.
- [x] Preserve an existing repo’s branch, staging area, remotes, ignored files and uncommitted work. For a standalone ordinary folder initialize local versioning in place, explain it as history, honor exclusions and create a baseline of eligible files. No remote by default. For a subfolder of another repo use path-scoped history or explain the unsupported case rather than silently creating a nested repo.
- [x] Present logical roots for projects, wiki, skills and agents. No dedicated Plans root: default `.plan` files to the relevant project’s `plans/` directory, respecting explicit user paths. Lazy-load children, omit `.git` and heavy generated content, handle binary/large files and revision-aware saves. Detach only removes a binding. Never delete local history or user files.
- [x] Build launch snapshots with only assigned projects, configured skills, own identity and shared wiki. Missing bindings name the required fix; no projects are needed for wiki work. Local mount selection does not restrict which remote repositories a space PAT can access.

**Accept:** attach a non-code folder and a dirty Git repo. Retrieve prior versions of a changed document, preserve the existing index and verify no parent or nested repository was inadvertently captured. Detach and reattach without losing history.

## 2.4 Automatic commits and sync

- [x] Group related space writes into meaningful checkpoints: complete Settings save, published agent, accepted proposal, memory update or wiki maintenance batch. Debounce external edits after files settle. Ignore Git metadata, generated state, transient writes and unaccepted proposals. Prevent watcher loops and empty commits.
- [x] For managed ordinary folders checkpoint completed edits and agent tasks automatically. For existing repos, checkpoint app-owned changes or let the agent commit its coherent task; never sweep unrelated user staging into an automatic commit. Detect mixed edits to one file and preserve ambiguous changes rather than guessing authorship.
- [x] Serialize Git mutations per repository. Record actor, task and purpose without secrets. Recover failed checkpoints after restart. During conflicts, rebase or other external Git operations pause automatic commits, preserve work and show a plain-language status. No implicit hard resets or force pushes.
- [ ] Treat publishing as distinct from checkpointing. Provide optional remote connection and sync via the [space Git integration](initial-plan-phase-4.md). Agents can push and merge without a Polvo approval. Proposed default: local saves do not automatically publish. Show offline/unpublished status and retry without duplicating commits.

**Exit gate:** edit memory and wiki, apply a proposal, reject another, restart during a checkpoint and simulate a remote outage. Inspect history: coherent commits, no rejected content, no credentials, no unrelated staged files and no duplicate checkpoint. Demonstrate the whole local journey without opening Git details.
