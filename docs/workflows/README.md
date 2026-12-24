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
- A turn that fails, is stopped or is cut off by a restart of the server fails the step. `retry` in the file tries it again, in a new chat; so does Retry on the card.
- Stop on the card stops the running steps and waits until their turns have ended. Until then the card says "stopping…" and offers no Retry.
- A space runs at most five teammates' turns at once, delegations included. A step over the limit waits for a place.
- A text with `: ` in it must be in quotes or in a block (`task: >-`), as in the example.

## An action as a step

```yaml
- id: reply
  type: action
  depends_on: [answer]
  with:
    action: slack.post     # <extension>.<action>
    input: { channel: C0123 }   # optional
```

An action is a program of an extension ([the plan](../plans/extensions.md)). One step type runs every action.

- **The space must have connected the extension.** If it has not, no run starts, and a step whose connection was removed in the meantime fails. So does a step whose extension now asks for a credential that the space has not given: it says which is needed, as the settings do. Any agent that may start the workflow may use the action: an action is not a teammate, so `delegates` does not matter, and it takes none of the five places.
- **What it gets,** as one JSON object: `input` (the step's `input`, or without one what the run was started with), `results` (the output of each step in `depends_on`, by step id), and the `settings` and `credentials` of the extension in this space. `event` is empty for now.
- **The whole reply.** A teammate reads the last 12,000 characters of a long result. An action gets all of it.
- **Two at a time.** Each action runs in a sandbox of its own, so at most two run at once in the whole server. The other steps wait and show as running; none is refused.
- **Its output** is the JSON that the action answered, as text.
- **Skip.** An action that answers `{"skip": "<why>"}` skips its step, and with it every step that depends on it, as a `condition` that is false does. The run still ends as done.
- **Never repeated by itself.** An action may post or pay. So `retry` on an action step is refused, and a step that a restart of the server cut off fails and says that the action may already have had its effect. Look at what it did, then use Retry on the card: that runs it again. Stop on the card stops a running action.
- It has one minute and may answer with 1 MiB. A workflow file is at most 64 KiB, the `input` of its steps included.
