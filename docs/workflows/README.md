# Workflows

A workflow is several steps for teammates that run as one unit of work. The main agent starts a saved one with the `run_workflow` tool, by its name: each step starts when the steps it depends on are done and reads what they said, and the chat that started the run gets one message when it has ended. The run shows as a card in that chat, with Stop and, on a failed or stopped step, Retry.

A workflow is a file of the space, `workflows/<name>.yaml` (`/workspace/workflows` in a sandbox): a regular text file of at most 64 KiB, with letters, digits, `-` and `_` in its name. Nothing else is run: an agent that needs a new workflow writes the file first. [build-review.yaml](build-review.yaml) is an example: copy it into a space that has the agents `inter` and `vero`, or change the names.

The file format, the states and the `condition` step are Sandcrab's: see `docs/workflows.md` in [Sandcrab](https://github.com/polvera-org/sandcrab). Polvo adds two step types: a teammate's turn, and an action of an extension.

```yaml
- id: review
  type: agent_turn
  depends_on: [build]
  with:
    agent: vero            # an agent in the `delegates` of the agent that starts the run, or that agent itself
    task: Review the change that build describes.
    artifact: A verdict    # optional: what the teammate should hand back
```

- The teammate works in a new chat. It reads the task, then the `input` that the run was started with, then the result of each step in `depends_on`. The step's output is the last thing the teammate said.
- A turn that fails, is stopped or is cut off by a restart of the server fails the step. `retry` in the file tries it again, in a new chat; so does Retry on the card. A turn in which an action ran is not tried again by `retry`, because the action may already have had its effect: the step fails and says so, and Retry on the card is yours to decide. The same goes when Polvo cannot read how the turn ended.
- Stop on the card stops the running steps and waits until their turns have ended. Until then the card says "stopping…" and offers no Retry.
- A chat cannot be deleted while a workflow of it runs or waits for a place: stop the workflow first.
- Nor can an agent, while a running workflow has a step for it, also one that is done, or belongs to one of its chats. That holds too for taking it out of a space under **Space access**.
- A space runs at most five teammates' turns at once, delegations included. A step over the limit waits for a place.
- A text with `: ` in it must be in quotes or in a block (`task: >-`), as in the example.

## A run that an event starts

An event of an extension, such as a mention in Slack, can start a workflow ([the plan](../plans/extensions.md#events)). The owner turns a workflow on for an event. Such a run belongs to the chat that the agent has for the conversation: the first message starts it, and the next ones go on in it. Its input is the event. Only a workflow that the owner approved for that event starts.

Polvo has events of its own, under the extension `polvo`: `polvo.task-done`, for a task that moved to done. The owner turns a workflow on for it in the same way, on the page **Automations** in the left strip (**When a task is done**), and all of this section holds for its runs too.

- Polvo raises it when it sees the change: at once for one that the owner makes in the app or brings with a `git push`, after any tool call of an agent whose input mentions `tasks`, at the start and the end of every turn, and when the server starts. So the workflow can start before the agent's turn has ended. A task file that was changed in any other way counts at the next of these moments, so a task moved while Polvo was not running raises its event when it starts, unless the stop cut off a workflow's turn. A task that was done when it was gone at one look, and is back as done at a later one, as in a restored folder, did not move and raises nothing. One that was not done then, and is back as done, raises its event.
- What the owner moves in the app or with a push always raises it, and starts work up to the limit per hour. A push counts as one move, however often its commits move the task. Polvo does not know who edited a file on disk: such a change counts as an agent's, also when the owner made it.
- Each task has one chat. The event's `data` has `task`, `title`, `status` and `actor`: `owner`, the id of an agent, or `agent` when Polvo cannot tell which one. A `title` over 200 bytes is cut.
- What a workflow does raises nothing, so no workflow starts itself again and again: not the turn of a step, and not a turn in the chat of an event. When Polvo cannot tell who moved a task while such a turn is active, it raises nothing either. In a rare case it is wrong about who: when a step changes a task with a command that does not name it, and one other active turn named that task, the change is credited to that other chat and raises the event. The limit per hour then ends a loop.

```yaml
- id: answer
  type: agent_turn
  with:
    chat: origin           # the chat of the event, with that chat's agent
    task: Answer in one line.   # optional
```

- With `chat: origin` the step's turn runs in the chat that the event started, so a second message of the conversation goes on in it. The chat shows the message as it came, from before the run starts. The agent reads the `task`, if there is one, then the message and the results of the steps in `depends_on`, marked as from outside. `agent` and `artifact` are refused, and so is `chat: origin` in a workflow that `run_workflow` starts.
- The step takes one of the five places, and waits while the chat is busy. The steps of all event runs in a space take at most two of the five, so the owner's own work finds the others.
- Any other `agent_turn` step works as before, in a new chat. It gets the event under its task, marked as from outside, and its agent cannot delegate, start a workflow, run an action or create an agent there either.
- The turns of a schedule and of a finished task count as outside too, although no outsider sends them: they have the same limits. The agent cannot propose a change to its own `SOUL.md` or `agent.yaml`, or add, edit or remove a skill there. Its home is [read-only](../how-it-works.md#the-sandbox-of-an-agent), so a schedule that installs a program fails with `Read-only file system`: install it once from a chat of your own. So a schedule that has an agent write or improve its skills saves none of it: let it write what it learned to memory or `deliverables/`, and ask for the skill in a chat of your own.
- Antigravity is not supported for now in any of these turns: those of a message from outside, a schedule or a finished task. An agent on it goes on with its [fallback model](../how-it-works.md#harnesses) on another harness; without one, the step fails at once. Choose another model for the agent before you turn its workflow on.
- The end of the run is silent: no message and no turn. When it failed, the page of the extension in Settings says why, or Automations for a schedule or a task, until another event starts a run.
- At most two runs of events at once in a space; further events wait. An event starts only if its sender may start work at that moment, also when it waited.
- One run at a time in a conversation: every workflow that is on for the first message, in the order of their names, then those for the next message. A failed run holds nothing. A workflow that is not what the owner approved does: its event and the later ones of that conversation wait until it is approved again or turned off.
- The events of an extension start at most 60 runs an hour in a space, all together. Polvo's own are the exception: `polvo.task-done` and each schedule have 60 of their own, so many tasks done at once do not make a schedule miss its run. An event over the limit is dropped, and the same page says until when.
- The card stands at the turn of the `chat: origin` step, and shows a failed step with Retry. A run that ends before that step, or has none, has no turn of its own in the chat: its card stands at the message.
- Known: another try of a `chat: origin` step, by Retry on the card or by `retry` in the file, posts the message in the chat again. So does the step of a second workflow for the same event with the same agent.

### At a time

A schedule is days of the week, one time and one time zone, such as Monday to Friday at 08:00 in `Europe/Lisbon`. It keeps its local time when the clocks change: a time that they skip counts at the end of the gap, and one that comes twice counts once. The zone rules are the ones of the computer that runs Polvo, so the updates of its system keep them current (`tzdata` on Linux). A computer that does not get them runs schedules by old rules, and Polvo does not warn: the data of the system wins, even over a newer copy in Polvo. A computer with no zone data uses the copy Polvo was built with. A second time is a second schedule. Each has an event of its own, `polvo.schedule-<id>`, and the owner turns a workflow on for it as for `polvo.task-done`. Removing the schedule turns it off. Only the owner makes one, on the page **Automations** in the left strip; there is no agent tool for it.

Polvo looks every 30 seconds for schedules that are due, also with no browser open. The event says the day and the time in the schedule's zone, and every one of a schedule goes to the same chat. The rules above hold for it: one run at a time, the approval of the file, and its own limit per hour. Times that passed while Polvo was not running are one run at its next start. So are those that pass while an earlier one still waits, such as for the approval of a changed file: at most one waits. A schedule with no workflow turned on starts nothing. The event says only when, so give the step a `task` that says what to do.

## An action as a step

```yaml
- id: reply
  type: action
  depends_on: [answer]
  with:
    action: slack.post     # <extension>.<action>
    input: { channel: C0123 }   # optional
```

An action is a program of an extension ([the plan](../plans/extensions.md)). One step type runs every action. Slack comes with Polvo: [what `slack.post` takes](../slack.md), and [an example](../../extensions/slack/workflows/post-the-answer.yaml) that posts a teammate's answer.

- **The space must have connected the extension.** If it has not, no run starts. The same goes for a connection that Polvo cannot read, for an extension that now asks for a credential that the space has not given (the refusal says which is needed, as the settings do), and for an action that the extension does not have. The step asks the same again when its turn comes, and fails if the answer has changed in the meantime. Any agent that may start the workflow may use the action: an action is not a teammate, so `delegates` does not matter, and it takes none of the five places.
- **What it gets,** as one JSON object: `input` (the step's `input`, and nothing without one: what the run was started with is never an action's input), `results` (the output of each step in `depends_on`, by step id), and the `settings` and `credentials` of the extension in this space. `event` is the event that started the run, `{event, id, conversation, from, text, data, restricted}`, and empty when no event did.
- **The whole reply.** A teammate reads the last 12,000 characters of a long result. An action gets all of it.
- **Two at a time.** Each action runs in a sandbox of its own, so at most two run at once in the whole server. The other steps wait and show as running; none is refused.
- **Its output** is the JSON that the action answered, as text.
- **Skip.** An action that answers `{"skip": "<why>"}` skips its step, and with it every step that depends on it, as a `condition` that is false does. The run still ends as done. The card shows the reason on the step that skipped itself, and the message at the end of the run has it too.
- **Never repeated by itself.** An action may post or pay. So `retry` on an action step is refused, and a step whose action a restart of the server cut off fails and says that the action may already have had its effect. Look at what it did, then use Retry on the card: that runs it again. A step that still waited for its turn or for its sandbox at the restart had not started its action, and runs. Stop on the card stops a running action, and is over when the action's sandbox is gone: until then the card says stopping and Retry is not offered.
- It has one minute and may answer with 1 MiB. A workflow file is at most 64 KiB, the `input` of its steps included, and so is the `input` that a run is started with.
