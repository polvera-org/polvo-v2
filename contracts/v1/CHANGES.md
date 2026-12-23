# Polvo HTTP / SSE Contract v1 Changes

- Initial frozen v1 contract fixtures established in Wave 1.
- Sign-in. Every route below needs the cookie `polvo_session` or `Authorization: Bearer <install key>`, except these three and the page itself:
  - `GET /api/v1/auth` returns `{v, password_set}`.
  - `POST /api/v1/auth/setup` with `{code, password}` is the first sign-in: the pairing code that the server printed, and a new password of at least 8 characters. It refuses with `409 password_set` once a password exists, `401 wrong_pairing_code` and `400 weak_password`.
  - `POST /api/v1/auth/sign-in` with `{password}`. It refuses with `401 wrong_password`, or `409 no_password` before the first sign-in.
  - Both answer `204` and set the cookie `polvo_session` with `HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000`, and `Secure` when the public address is https. A session ends after 30 days.
- After a wrong password, the next sign-in or password change from the same client waits (the client is the last `X-Forwarded-For` entry when a public address is set; otherwise all clients share one wait): 250 ms after the first, twice as long after each next one, at most 60 s. A try that comes too early gets `429 too_many_attempts` and is not checked. The setup does not wait.
- `POST /api/v1/auth/sign-out` ends the session of the cookie and answers `204` with a cookie of `Max-Age=0`.
- `POST /api/v1/auth/password` with `{current_password, new_password}` answers `204` and ends every other session. It refuses with `401 wrong_password` and `400 weak_password`.
- Health endpoint: `GET /api/v1/health` (authenticated) returns prerequisite statuses with safe hints only (no filesystem paths or secrets).
- Commands endpoint: `POST /api/v1/spaces/{space_id}/commands` supports `send` and `cancel`.
- Events stream: `GET /api/v1/spaces/{space_id}/events` sends what happens from the moment it opens. Nothing is sent twice: there is no `after`, no `Last-Event-ID` and no `stream.reset`. A client opens the stream first, loads each part after that, and loads everything again when it opens a new stream. The snapshot of a thread has a `cursor`; events with a higher one came after it. The server ends the stream of a client that falls behind, and the stream of a session that has ended.
- Event `files.changed`: a file that `GET …/files` lists was written, renamed or deleted, by anyone. It has no data and belongs to no thread, so its `cursor` is 0 and its `thread_id` is empty. It comes at most twice a second.
- Event `tasks.changed`: Polvo wrote down that a task changed its status, and for which chat; load `GET …/tasks` again. It looks like `files.changed`. The file itself was announced with `files.changed`, which can come earlier.
- Event `projects.changed`: a project was attached to the space or detached from it; load `GET …/spaces/{space_id}` and the files again. It looks like `files.changed`. The stream now watches the new folders.
- Event `limits.changed`: the limits of a subscription were read after a turn of the space; load `GET …/usage` again. It looks like `files.changed`. The limits that Claude Code reports are saved before the `run.finished` of their turn and have no event of their own.
- Event `agents.changed`: an agent created a new agent with the `create_agent` tool; load `GET …/spaces/{space_id}` again. It looks like `files.changed`.
- A message has the `role` `user`, `assistant` or `teammate`. A `teammate` message comes from another agent's chat, named by `from_thread_id`: the task a teammate's chat was given, or, in the chat that gave it, the teammate's result. A result also has `step_outcome`, how the teammate's turn ended: the outcome of its run (`succeeded`, `failed`, `cancelled`, `interrupted` or `sandbox_lost`); a task has none. `message.created` carries both too.
- `GET /api/v1/spaces/{space_id}/delegations?parent_thread_id=<id>` returns `{v, space_id, delegations}`: every turn that the chat gave to a teammate with the `delegate_task` tool, oldest first. Each has `run_id`, `thread_id` (the teammate's chat), `agent_id`, `title` (the first line of the task), `parent_run_id` (the turn that delegated), `status` (the state of the run) and, once it has ended, `outcome`. It has no event of its own: load it again after `run.queued`, `run.started` and `run.finished`.
- Removed: the six `…/plans` routes and the event `plans.changed`. Nothing runs a plan: it is a file, read with `GET …/files`, and a teammate's turn is read with `GET …/delegations`.
- Saving a file refuses, with the error code `not_text`, when the file on disk is binary or larger than 2 MiB. A file is binary if any byte is 0 or the whole file is not UTF-8.
- Error envelope: `{v: 1, error: {code, message, retry, repair?, run_id?}}`.
- Note: `send` ack omits `status` field and matches `{v:1, space_id, request_id, message_id, run_id}`. `cancel` ack matches `{v:1, space_id, request_id, run_id, status:"cancelling"}`.

## Spaces, projects, files, Git history and shared wiki

- `POST /api/v1/spaces` — create or open/reopen/clone a Git-backed space at `root_path` (returns `SpaceDetailResponse` with `repairs`, `diagnostics`, `missing_bindings`, `is_clone`). A folder inside an attached project is refused.
- `GET /api/v1/spaces/{space_id}` — full space detail including agents (from `agents/*/agent.yaml` + `SOUL.md`), projects (from `projects/*.yaml` + local bindings), git status, wiki index state, diagnostics.
- A project in the space detail has `path`, its folder on this machine, unless it is unbound.
- `PATCH /api/v1/spaces/{space_id}` — update space title, `default_model`, `network`, or atomically promote `main_agent_id`.
- `network` in the space detail says if the sandboxes of the space reach the network. It is `true` unless `space.yaml` has `network: false`. With `false`, Claude Code and Antigravity turns end at once with the error code `network_off`.
- A turn fails with the error code `invalid_space` if `space.yaml` or the files of its agent cannot be read. The message names the file.
- `POST /api/v1/spaces/{space_id}/threads` — create a new thread for an agent in the space.
- `DELETE /api/v1/spaces/{space_id}/threads/{thread_id}` — delete a chat: its messages, runs, events, attached files and `/tmp`. Answers `204`. Refuses the main chat of an agent (the thread titled `Main`) with `409 main_chat_protected`, and a chat whose turn has not ended with `409 run_active`; stop the turn first.
- `POST /api/v1/spaces/{space_id}/agents` — stage and publish a new agent directory (`agent.yaml`, `SOUL.md`, `MEMORY.md`).
- `PATCH /api/v1/spaces/{space_id}/agents/{agent_id}` — update agent config / SOUL with revision check and Git checkpoint.
- `DELETE /api/v1/spaces/{space_id}/agents/{agent_id}` — delete a non-main agent (rejects current `main_agent_id` with `409 main_agent_protected`).
- `POST /api/v1/spaces/{space_id}/projects` — attach an existing Git repo, ordinary folder (initialized with local history), or empty dir; stores canonical path in local SQLite only. A folder inside another attached project or a space, or one that holds either, is refused with `project_attach_failed`. Two spaces can attach the same folder.
- Every route that reads or changes the folder of a space answers `400 space_in_a_project`, every turn in it fails with `invalid_space`, and a shared agent changes no copy in it, while the space's folder is inside an attached project of any space, or holds one. Older versions allowed this, and agents of that project could change the space. Moving the space out of the project, or removing the project from its space, ends it. Routes that use only the database or a project's folder, such as threads, the event stream, credentials, usage and project history, still answer.
- `DELETE /api/v1/spaces/{space_id}/projects/{project_id}` — removes the project from the space: its folder on this machine and its `projects/<id>.yaml`. The folder of the project, its files and its history are never touched.
- `GET /api/v1/spaces/{space_id}/history` and `GET /api/v1/spaces/{space_id}/projects/{project_id}/history` — collapsed History panel data (branch, commits, sync state, plain-language kind). Only the history of the space has `dirty_count`; `git status` in a project could run programs that an agent put in its config.
- `GET /api/v1/spaces/{space_id}/files` — root-confined tree listing across logical roots (`projects`, `wiki`, `tasks`, `skills`, `agents`). An entry is `{root, path, full_path}`; `GET …/file` has the revision and size. Links, and folders that are gone or may not be read, are left out.
- `GET /api/v1/spaces/{space_id}/file` / `PUT /api/v1/spaces/{space_id}/file` / `POST /api/v1/spaces/{space_id}/file` / `DELETE /api/v1/spaces/{space_id}/file` — root-confined file CRUD with SHA-256 `expected_revision`; `PUT` returns `409 revision_conflict` with `current_revision` and `current_text` without discarding caller draft.
- `GET /api/v1/spaces/{space_id}/tasks` — the tasks of the space, read from `tasks/<id>/<id>.md`: `doing`, then `todo`, each with the smallest `order` first and a task without one last, then `done` with the latest first. A `status` the file has but Polvo does not know counts as `todo` and is in `unknown_status`. `assignee` is who should do it, as the file says it: the id of an agent, `owner`, or a name that no agent has; it is missing when nobody is named. `updated_at` is the last change of the task or its comments. `chats` has the chats whose agents changed its status, `{thread_id, agent_id, title, at}` with the latest first; `title` is missing once the chat is deleted, and a chat is left out if it is not certain that it was the one. A task is created and changed as a file, with `…/file`; to create one answers `already_exists` when its folder is there, even without a task in it.
- `POST /api/v1/spaces/{space_id}/tasks/{task_id}/comments` with `{text}` — adds a comment of the owner to `tasks/<id>/comments.jsonl` and answers `204`. Each line of that file is `{by, at, text}`; `by` is `owner` or the id of an agent, and only says who claims to have written it.
- `POST /api/v1/spaces/{space_id}/tasks/{task_id}/files?name=...` — saves the body as a new file in `tasks/<id>/files/` and answers `{v, name, path}`, like `…/threads/{thread_id}/attachments`: `name` is the one it got, `path` is where agents find it. More than 25 MB is refused with `413 file_too_large`.
- `GET /api/v1/spaces/{space_id}/tasks/{task_id}/pictures/{path}` — a png, jpg, gif or webp file in the folder of the task; `path` starts at that folder. Any other file is `404`.
- `DELETE /api/v1/spaces/{space_id}/tasks/{task_id}` — deletes the folder of a task with everything in it. Answers `204`.
- `GET /api/v1/spaces/{space_id}/wiki/search?q=...` — ranked notes with paths and snippets. `backend` says which search ran: `qmd` finds notes by meaning, `sqlite_fts` by their words (any word of the query may match). `status` is the state of qmd in the space: `not_installed`, `installing`, `starting`, `ready` or `failed`. `sqlite_fts` with `ready` means qmd refused this query. Only full-text hits have a `heading`.
- `GET /api/v1/wiki-search` returns `{v, state, step?, error?, download_bytes, disk_bytes}`: whether this Polvo has qmd. `state` is `not_installed`, `installing` (with `step`), `ready` or `failed` (with `error`). `POST /api/v1/wiki-search/install` starts the install (a Docker image of about `download_bytes` to download) and answers the same. The wiki search tool of agents also returns `backend` and `status`.
- `GET /api/v1/spaces/{space_id}/wiki/links?path=...` — outgoing links, backlinks, unresolved links, and related notes.
- `GET /api/v1/spaces/{space_id}/wiki/graph` — every note as `{path, title}` and every link between notes, in the shape of `…/wiki/links`. `status` is `resolved`, `unresolved` or `ambiguous`; only a resolved link has `resolved_path`.
- `POST /api/v1/spaces/{space_id}/wiki/reindex` — trigger single-writer wiki index rebuild.
- `wiki_index` in the space detail and the answer of `…/wiki/reindex` have no `backend` any more. `GET /api/v1/wiki-search` says whether qmd is installed, and each search says which search ran.

## Provider accounts, service credentials, space Git auth and usage dedupe

- `GET /api/v1/credentials/providers` / `POST /api/v1/credentials/providers` / `DELETE /api/v1/credentials/providers/{id}` — manage encrypted reusable AI provider accounts (raw secret values are NEVER returned to React).
- `GET /api/v1/spaces/{space_id}/credentials/services` / `POST /api/v1/spaces/{space_id}/credentials/services` / `DELETE /api/v1/spaces/{space_id}/credentials/services/{id}` — manage per-space service credentials. The turns of an assigned agent get each one as the environment variable in `variable`; a running turn keeps it until it ends. A name is refused with `variable_in_use` if Polvo or another credential of the space uses its variable.
- `GET /api/v1/spaces/{space_id}/git-auth` / `PUT /api/v1/spaces/{space_id}/git-auth` / `DELETE /api/v1/spaces/{space_id}/git-auth` — optional space-level Git PAT identity (separate from service credentials); `provider_host` must be a host without a path. A running turn keeps the token until it ends.
- `POST /api/v1/credentials/oauth/start` answers at once with a session (`oauth.session.json`); `GET /api/v1/credentials/oauth/{id}` follows it. While `status` is `pending`, `step` says what it does: `installing` (Claude Code and Antigravity, the first time only, up to 10 minutes), `starting` (getting the sign-in page, up to 2 minutes) or `waiting` (the page is in `url`; the owner has 15 minutes to sign in). A failed session has a non-empty `error`.
- `DELETE /api/v1/credentials/oauth/{id}` stops a pending sign-in: its install or login container, its login program and its ChatGPT listener go away. It answers the session, now `failed` with `error` `Sign-in cancelled`. A session that already ended is answered unchanged. `404 not_found` for an unknown id.
- `PATCH /api/v1/credentials/providers/{id}` with `{monthly_fee_cents?, models?}` changes the fee or the models of an account without its secret or a new sign-in; what is left out stays. It answers `{v, updated}`; `400 invalid_fee` for a negative fee, `400 no_models` when `models` has no id left after trimming blanks and repeats, `400 fixed_models` for `models` of a Claude Code or Antigravity login, `404 not_found` for an unknown id.
- A provider account has `models`, the model ids it offers, in the order they were picked. An API account that never picked any offers its provider's defaults, so the list is never empty; a Claude Code or Antigravity login has `[]` (the web app knows their models). Signing in again keeps the pick.
- `GET /api/v1/credentials/providers/{id}/available-models` asks the provider which models the account's key can use (its `GET …/models`, with the key, at most 15 s) and answers `{v, models: [{id, name}]}`. It refuses with `502 model_list_failed` and the reason when the provider cannot be asked or says no, `400 fixed_models` for a Claude Code or Antigravity login, `404 not_found` for an unknown id.
- `GET /api/v1/spaces/{space_id}/usage` — what the space used since `month_start`, the start of this month where the server runs, and who works now (`usage.summary.json`). `accounts` lists the accounts that answered: their turns, what the replies said they cost, and the turns with a reply that did not say it. Monthly fees are in `GET /api/v1/credentials/providers`. `limits` holds the last reading of each subscription, for every account and not only those of the space: `period` is `five_hours`, `week` or `month`, `used_percent` goes from 0 to 100, `models` is missing if the limit is for all models, and `resets_at` is missing if the provider names no time. A limit that the provider does not report is not in the list. One whose `resets_at` has passed stays until the next reading, and its use is no longer known.

## Agent file results

- Event `agent_files.synced`: `{agent_id, items}` with `items` of `{kind, action, path, reason?, draft?}`. Sent after the turn and before `run.finished`, if the agent changed its own files. A run that tries again with another model can send one per attempt. After a crash it arrives at the next start, later than `run.finished`. `kind` is `memory`, `skill`, `identity` or `other`. `action` is `added`, `saved`, `deleted`, `unassigned`, `proposed` or `not_saved`; only `not_saved` carries `reason` and `draft`.
- Snapshot field `file_syncs`: a list of `{run_id, agent_id, items}`, the same data as the events of the thread's runs.

## First run

- The first-run link is `<address>/#code=<pairing code>`. The server prints it, and opens it in the browser when it opens one; the installer prints it too. The code stays after `#`, so the browser never sends it to the server or keeps it in a log. The page reads it, removes it from the address and history, and sends it to `POST /api/v1/auth/setup`. The code also stays in the file `pairing-code` of the data folder until a password is set.
- `GET /api/v1/folders?path=` lists the folders in an absolute `path`, or in the home folder of the server without one, for the folder picker. It answers `{v, path, parent?, folders: [{name, path}]}`, sorted by name. Files and folders whose name starts with `.` are left out. A path that does not exist lists its nearest existing parent, and `path` says which folder was listed. A relative path is refused with `400 invalid_path`. It needs the login.
- `POST /api/v1/credentials/providers/{id}/check` with `{model?}` sends one short request with the account and answers `204` when it works. An API account needs `model`; a Claude Code or Antigravity login passes without a request. It refuses with `400 provider_check_failed` and the provider's error, and `404 not_found` for an unknown id. With `--runtime scripted` it answers `204` without a request.

## Attached files

- `POST /api/v1/spaces/{space_id}/threads/{thread_id}/attachments?name=` saves the raw body as a file for the agent of the chat, of any type and size, and answers `{v, name, path}`. `path` is where the agent finds it, in `/workspace/attachments`. Characters other than letters, digits, `.`, `_` and `-` become `-` in the name, and a name in use gets a number. It refuses with `400 invalid_name`, `404 thread_not_found` and `500 attach_failed`.
- A message names its files itself: the web app ends its `text` with one line `[name](path)` for each.

## Tool calls

- Every event has `created_at`, the time of the server.
- `tool.started` has `{tool_call_id, name, input}`. `input` is what the agent asked for. A second event with the same id replaces it: some agents send the input in parts. `tool.finished` has `{tool_call_id, is_error, output}`. `output` is text to read, never JSON. Texts longer than 4,000 characters are cut. Both had a `summary` before.
- A tool in a snapshot is `{tool_call_id, run_id, name, input, output?, is_error?, started_at, finished_at?}`. It has no `status` any more: a call without `finished_at` still runs, or its run stopped. Calls saved before this change have no `input` and no `output`.
- `tool.finished` has `images` when the call returned pictures to the agent: `[{name, width, height}]`, one for each PNG, JPEG, GIF or WebP, in order. A tool in a snapshot has the same `images`.
- `GET /api/v1/spaces/{space_id}/threads/{thread_id}/tool-images/{name}` returns such a picture. Polvo keeps it until the chat is deleted, also when the agent's file changes or goes. It answers `404 thread_not_found` or `404 attachment_not_found`.

## The owner's profile

- `GET /api/v1/profile` answers `{v, name, language}` (`profile.json`). A new Polvo has the name `""` and the language `null`. It needs the login; `GET /api/v1/auth` has nothing of it.
- `PUT /api/v1/profile` with `{name, language}` replaces the whole profile and answers `204`. `name` is trimmed and may be empty. It refuses with `400 invalid_name` a name that has more than 80 characters, a line break or another control character. `language` is `"en-US"`, `"pt-BR"` or `null`, the language of the browser; any other value is refused with a 4xx.
- Every agent is told the name, and the language to use when the owner's message does not show one. A change counts from the next turn.

## A chat in pieces

- `GET /api/v1/spaces/{space_id}/threads/{thread_id}` answers the last 10 messages of the chat, not all of them. `runs`, `tools` and `file_syncs` hold what belongs to these messages. `has_older` says whether the chat has messages before them.
- `?before=<message id>` answers the 10 messages before that one, in the same shape and without `context_summary`. An id that the chat does not have answers no messages.
- `?from=<message id>` answers that message and all after it. A page asks this when its stream opens again, with the oldest message it shows. An id that the chat does not have answers the last 10.
- A run or a tool call can come with two pieces, when its messages are in both. Its id says that it is the same one.
- `GET /api/v1/spaces/{space_id}` has no `wiki_index` any more, and no longer builds the search index of the wiki. `POST …/wiki/reindex` still does.
