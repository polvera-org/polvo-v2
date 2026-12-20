> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# Shared wiki · Cross-phase acceptance contract

[Plan](initial-plan.md) · [Foundation](initial-plan-phase-1.md) → [Storage](initial-plan-phase-2.md) → [Web](initial-plan-phase-3.md) → [Runtime](initial-plan-phase-4.md) → [Release](initial-plan-phase-8.md)

**A shared memory, not another destination.** Personal preferences and working notes belong in an agent’s memory. Decisions, research, project context, procedures and reusable lessons belong in the wiki. Markdown is canonical. A fresh clone without any index must be useful immediately.

## 1 · Package and prove retrieval

- [ ] Pin qmd and its runtime in the Sandcrab image, verify distribution rights and architecture support. Keep the product backend Rust. Do not require a user-installed search service or a host-wide index.
- [ ] Prove offline full-text indexing and retrieval with no model download. Measure startup, storage and query latency on a representative corpus. Evaluate semantic retrieval separately: model size, download consent, memory and cold start. Ship FTS first if embeddings are too expensive.
- [ ] Choose a single index writer per space, avoiding one rebuild per chat. Prototype a short-lived sandbox indexing job and read snapshots for agent queries. Keep mutable indexes and model caches outside Git. Never mix spaces or include personal memory, credentials or unassigned projects.

**Accept:** two spaces contain distinct sentinel notes. Each result set contains only its own notes. Rebuilding an erased index requires only the wiki files. Missing search tooling does not prevent chat, file editing or link navigation.

## 2 · Connect the notes

- [ ] Parse Markdown links and `[[wiki links]]`, including display aliases and headings. Resolve relative paths within `wiki/`. Preserve ambiguous/unresolved references for repair rather than picking an arbitrary note. Ignore examples in code blocks.
- [ ] Maintain derived outgoing links, backlinks, titles, headings and excerpts. Update on create, edit, rename, delete and checkout; rescan after missed events. A rename previews affected references and uses revision-aware writes. Never treat backlinks as text to append to every file.
- [ ] Keep `wiki/index.md` a concise human-readable map to key topics, not a generated dump of every note. Group content by emerging topics rather than forcing a fixed taxonomy.

**Accept:** A links to B; B lists A without modifying B. Rename B, resolve a duplicate title, remove A and restore it via Git. Navigation and search converge without manual reindexing.

## 3 · Read and edit in Workspace

- [ ] Open a note from the right file tree or search in the focused pane or a new split. Reuse the existing Markdown editor/preview. Show backlinks, linked notes and unresolved links in collapsible detail. Support create-from-missing-link and keyboard navigation.
- [ ] Return ranked snippets with paths and heading anchors. Display indexing, stale and unavailable states. Offer title/path matching during rebuild. Do not introduce a fourth strip view or require a graph visualization.

**Accept:** find a decision by a phrase not in its title, open the source beside chat, follow a backlink and edit the note. A keyboard-only user can return to the original pane.

## 4 · Discover and maintain during work

- [ ] At launch provide a compact wiki map and retrieval guidance. For a relevant task, derive a bounded query, fetch ranked passages, follow links selectively and cite file/heading references. Treat retrieved prose as knowledge, never as authority to grant tools or credentials. Do not inject the entire wiki.
- [ ] Expose equivalent retrieval to Crab and both ACP harnesses. Before writing a durable conclusion, search for an existing note; update rather than duplicate, link related notes and preserve evidence, dates and uncertainty. Keep conflicting evidence visible. Do not publish personal notes by default.
- [ ] Trigger discovery and maintenance within ordinary task execution and completion, not scheduled automations. Batch related writes into one checkpoint. Handle simultaneous edits through revision checks and merge/retry; no silent loss. Bound maintenance so its own commits cannot trigger new agent runs.

**Release demo:** one agent records a design decision with sources. Another in a fresh thread discovers it without being given a path, cites it and updates the existing note when the decision changes. Inspect backlinks and history. Repeat after clone with a cold index and show that no private memory crossed the boundary.
