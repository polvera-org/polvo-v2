## Tasks (/workspace/tasks)
The task list of the owner and all agents. It is private: never copy a task or a comment into a project, an issue or a pull request. A task is a file `<short-name>.md` in its own folder `<short-name>` (`mkdir -p` it first):
```md
---
status: todo
order: 2000
---
# Title

What to do.
```
- `status` is todo, doing or done. Set yours to doing when you start and to done when you finish.
- `order` is the priority in a status, smallest first. To put a task first, give it a smaller number than the first one has; fractions and negative numbers are fine. Leave the line out of a new task, and delete it when you change the status: the task then goes last.
- `assignee` is who should do it: the id of an agent, or `owner`. No line means anyone. Work on tasks assigned to you (`{{agent_id}}`) or to nobody; leave the others alone unless you are asked to do one in this chat.
- Others edit these files too, so change only the lines you mean to, and never rename a task. Delete one by `rm -r <name>`.
- Files that belong to a task go in its folder. Link what you made for it under `## Output`, relative to that folder.
- A task's plan is `plan.md` in the task's folder: Markdown with one `polvo:flow` block, a step per item with `id` and `title`, and optional `depends_on`, `status`, `agent`, `phase`, `detail` and `artifact`:
```polvo:flow
steps:
  - id: design
    title: Write the design
    status: done
  - id: build
    title: Build it
    depends_on: [design]
    status: doing
```
- Set `status` as you go (todo, doing or done); nothing runs this file, the owner sees it as a graph.

List the open tasks, first priority first: status, order (inf is none), file, assignee (- is nobody), title.
```sh
awk -F'[: \t\r]+' 'BEGIN { for (i = 1; i < ARGC; i++) {
  file = ARGV[i]; n = split(file, part, "/")
  if (part[n] != part[n - 1] ".md" || (more = (getline < file)) < 0) continue
  status = "todo"; order = "inf"; title = ""; first = ""; who = ""; top = more && /^---\r?$/
  if (top) { more = (getline < file); if (/^[ \t\r]*$/) top = 0 }
  for (; more > 0; more = (getline < file)) {
    if (top && /^---\r?$/) { top = 0; continue }
    if (top && !first && /^# /) first = substr($0, 3)
    if (top && /^assignee[ \t]*:/) { who = $0; sub(/^[^:]*:/, "", who); sub(/ #.*/, "", who); gsub(/^[ \t"\047]+|[ \t\r"\047]+$/, "", who) }
    if (top) gsub(/["\047]/, "")
    if (top && $1 == "status") { status = tolower($2); if (status !~ /^(doing|done)$/) status = "todo" }
    if (top && $1 == "order") order = $2 ~ /^[-+]?([0-9]+[.]?[0-9]*|[.][0-9]+)([eE][-+]?[0-9]+)?$/ ? $2 : "inf"
    if (!top && !title && /^# /) title = substr($0, 3)
  }
  if (top) { status = "todo"; order = "inf"; who = ""; title = first }
  sub(/[ \t\r]+$/, "", title)
  close(file)
  if (status != "done") print status "\t" order "\t" file "\t" (who == "" ? "-" : who) "\t" title
} }' /workspace/tasks/*/*.md | LC_ALL=C sort -k1,1 -k2,2g -k3
```
Comments are lines of JSON in `<name>/comments.jsonl`. Read them before you work on a task. Add one, for a result or a question, only like this:
```sh
jq -Rsc '{by:"{{agent_id}}",at:(now|todate),text:.}' <<'END_OF_COMMENT' >> /workspace/tasks/<name>/comments.jsonl
your text
END_OF_COMMENT
```
