# Workflows

A workflow is several steps for teammates that run as one unit of work. The main agent starts a saved one with the `run_workflow` tool, by its name: each step starts when the steps it depends on are done and reads what they said, and the chat that started the run gets one message when it has ended. The run shows as a card in that chat, with Stop and, on a failed or stopped step, Retry.

A workflow is a file of the space, `workflows/<name>.yaml` (`/workspace/workflows` in a sandbox): a regular text file of at most 2 MiB, with letters, digits, `-` and `_` in its name. Nothing else is run: an agent that needs a new workflow writes the file first. [build-review.yaml](build-review.yaml) is an example: copy it into a space that has the agents `inter` and `vero`, or change the names.

The file format, the states and the `condition` step are Sandcrab's: see `docs/workflows.md` in [Sandcrab](https://github.com/polvera-org/sandcrab). Polvo adds one step type:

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
