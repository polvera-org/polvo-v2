# 3 · Reuse the workspace, not the old product

[Plan and decisions](initial-plan.md) · Previous: [Spaces](initial-plan-phase-2.md) · Next: [Crab](initial-plan-phase-4.md)

**Goal:** a polvo-bot user should recognize the app before reading its name. Start extraction after phase 1; require phase 2 for real data. All source paths below refer to `polvo-bot`.

## 3.1 Extract in dependency order

- [ ] Bring over `packages/character` with its tests, styles, expression clock, seed handling, pointer behavior and reduced-motion support. Reuse `packages/ui` wrappers (`AgentAvatar`, `PolvoCharacter`, `PolvoIcon`), primitives, tokens, typography, icons and relevant CSS. Trace `@polvo/base` imports; include only required modules.
- [ ] Port `apps/web/src/layout/panes/{tree,ops,geometry,address}.ts` and associated tests. Extract the exact tab layout schema, limits and validators they need from `@polvo/shared`; do not import the entire old API model. Extend leaf content to typed conversation and file references.
- [ ] Reuse `TabStage`, `TabStrip`, `useTabKeys`, `SidebarHandle`, `Roster`, `AgentChatsFold`, `SpaceSwitcher`, `MainDock` and the responsive drawer. Keep existing interactions before restyling. Adapt chat transcript, composer, tool rendering, `ChildrenStrip` and settings controls against new view models.
- [ ] Strip call/presence/screen reporting from `Shell.tsx`. Replace `places.ts`, destinations, router, shortcuts, search and empty states with the three-view allowlist. Replace API hooks at their boundaries. Remove orphan imports, mock domains, provider trees and build dependencies rather than hiding features with flags.

**Accept:** build with no legacy server, shared backend contracts or calls SDK. Ported pure tests pass. Compare original and new screenshot pairs at the same viewport, theme and character seed; document intentional differences. No old background requests or dead links.

## 3.2 Make Workspace the home

- [ ] Keep space switching above the three destinations and Settings pinned last. Open Workspace by default, restore last active tab per space, and remember both sidebar widths per device. Overview and Settings do not destroy the workspace tree.
- [ ] Left: Polvo alone on first launch, always first even after renaming, then newly created agent characters, activity and expandable conversations. Clicking an agent returns to its recent chat or opens a blank composer. The top-right three-dot menu offers **Create new chat** and **Edit [agent name]**. A blank tab costs no tokens. Show three staggered bouncing dots for working (static for reduced motion), a green dot for ready, yellow for attention or a pending decision, and a hollow dot for idle. Under each agent, show its five most recent chats in last-message order with file-tree guide lines. Only when there are older chats, offer **Show more** and **Show less**. Preserve thread identity across preview, permanent tabs, split panes and reload. No Pinned section.
- [ ] Center: tabs, named groups, drag/reorder, horizontal and vertical splits, resize, focus, close, keyboard navigation and file/chat combinations. Reuse existing limits and repair invalid persisted trees. A closed pane releases UI resources, never a job.
- [ ] Right: project files by default; toggle agents, skills and wiki independently. Open in the focused pane or split beside it. Show modified state, Markdown preview/source, text editing and reload/compare on stale save. No full IDE requirement.
- [ ] Add a collapsed History panel per project and space: recent changes, branch, latest commits and sync state. Use plain language for ordinary folders. Support attaching a folder without Git or GitHub questions. Implement [wiki search, backlinks and related notes](initial-plan-wiki.md) within the same panes.
- [ ] Render a plan as **one file attachment** in the chat transcript: graph glyph, title, task count, distinct agent count, completion percentage and a slim progress bar. No inline graph. **Preview plan** focuses the existing file first, otherwise splits the originating chat pane to its right when the active tab has fewer than eight panes and each half can be at least 320 CSS px wide. In compact mode, a full group or a narrow pane, open a separate kept tab. Never overwrite a preview, draft or sibling pane. Test repeat clicks, reload, keyboard use and resize.
- [ ] Reuse the standard file pane for `.plan`: Preview renders title with percent and progress, executive summary, borderless interactive graph, details, technical specs, diagrams and acceptance criteria in document order. No duplicate Work Plan header or filename footer. Raw and Edit expose the whole Markdown source. Save refreshes the file and attachment; invalid flows remain editable with actionable diagnostics. Render Mermaid locally as inert diagrams with a source fallback. Plain Markdown may illustrate a flow but never schedules one. See [phase 6](initial-plan-phase-6.md#62-spawn-only).
- [ ] Narrow screens: retain drawer navigation and one focused leaf without flattening desktop layout. Preserve keyboard focus and screen-reader labels. Characters reflect idle, working, waiting or failed with a text equivalent, never animated activity inferred from a tab being open.

**Accept:** arrange two chats and a wiki file across a group and split, reload, switch spaces twice, resize to phone and back. Focus, order, sizes and drafts survive without cross-space leaks. A missing file shows a recoverable leaf; the rest of the layout works. Keyboard-only navigation can open and close both sidebars.

## 3.3 Settings and first use

- [ ] Reuse Settings sidebar and form components. Organize around Space, Agents, Skills, Projects, Providers & credentials, Appearance. These are sections inside Settings, not strip items. Keep advanced fields collapsed.
- [ ] Present one first-use action at a time: create/open space, connect provider, start chatting. Allow browsing and editing without login. Missing sandbox prerequisites link to specific setup steps.
- [ ] Agent creation needs a name; derive folder ID, character seed and sensible defaults. Show the path behind each editor. Prompt edits write `SOUL.md`; model, character, grants and delegation edit `agent.yaml`. Expose memory and skill content as files, not database forms.
- [ ] Polvo's editor allows name, character, personality and plan-confirmation guidance changes, not removal of workspace operations. Explain built-in behavior separately from editable text. No delete action for Polvo.
- [ ] Offer an optional space Git PAT connection explaining that agents can use its full provider authority, including access beyond attached projects. Show connection status and revoke/remove, not a per-action permission matrix. Support monthly fee, currency and billing month for each subscription.
- [ ] Bind real phase 2 endpoints. Until later phases land, unavailable actions explain what is missing. Keep fixture data in tests only. Overview starts with truthful empty states.

**Exit gate:** demonstrate a new agent created through Settings, changed in an external editor and opened in a split pane. Browser tests enumerate exactly three destinations on desktop and mobile, including shortcuts and direct URLs. No route to automations or review.
