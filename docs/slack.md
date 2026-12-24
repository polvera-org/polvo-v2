# Slack

Slack comes with Polvo as an extension (`extensions/slack` in this repository; [the plan](plans/extensions.md) says what an extension is). With it, the agents of a space post to Slack, and so does a step of a workflow. Polvo does not yet answer what people write in Slack: that is the next step of the plan.

## Set up the Slack app

Once per Slack workspace. It takes about five minutes.

1. Open <https://api.slack.com/apps> and choose **Create New App**, then **From scratch**. Give it the name the bot should have, and pick your workspace.
2. In **OAuth & Permissions**, under **Scopes**, **Bot Token Scopes**, add `chat:write`. Nothing else is needed.
3. At the top of the same page, **Install to Workspace**, and allow it.
4. Copy the **Bot User OAuth Token**. It starts with `xoxb-`.
5. In Slack, invite the bot to each channel it should post in: `/invite @<the bot's name>`.
6. In Polvo, connect Slack in the space: paste the token as **Bot token**. **Default channel** is optional: the id of the channel that gets a post which names none. The id is at the end of the channel's **About** in Slack and looks like `C0123ABCD`.

Until the settings page is merged (#151), step 6 is one request, signed in as the owner:

```
PUT /api/v1/spaces/<space id>/extensions/slack
{ "credentials": { "bot_token": "xoxb-…" }, "settings": { "channel": "C0123ABCD" } }
```

The token is kept encrypted in Polvo's database and is never sent back. No agent's sandbox holds it: the action runs in a sandbox of its own.

## slack.post

Posts text to a channel, or into a thread, with Slack's `chat.postMessage`. An agent calls it with `run_action`; a workflow runs it as an `action` step ([workflows](workflows/README.md)).

| Input | What it is |
| --- | --- |
| `text` | What to post, as Markdown. Slack shows it its own way. |
| `result` | In a workflow, without `text`: the id of the step whose result is posted. Without both, the result of the one step in `depends_on`. |
| `channel` | The id of a channel. Without it, the default channel of the settings. |
| `thread` | The `ts` of the message to answer, as text. Without it, a new message. |

- **The answer** is `{ "ok": true, "channel", "ts", "parts" }`. `ts` is that of the first message: pass it as `thread` to post under it.
- **Nothing to post** (no text, or only space) skips: `{ "skip": "there is no text to post" }`. In a workflow the step then shows as skipped.
- **A long text** goes out as several messages of at most 10,000 characters, in order, each cut after a line break where one is near. Slack takes 12,000 characters of Markdown in a message. A code block that a cut goes through shows as two halves.
- **A refusal of Slack** fails the call and names Slack's code, such as `not_in_channel` or `channel_not_found`, with what to do. When parts of a long text were posted before, the error says how many. Nothing is tried again.
- A step without `input` gets what its run was started with. If that is an object with `text` or `channel`, the action reads them. To be sure, give the step an `input`, as the example does.

Later, when a message in Slack starts a run, the event will name the channel and the thread, and `slack.post` will answer there unless the input says otherwise.

## The skill and the example

- `skills/slack/SKILL.md` tells an agent how to post well. It does not reach the agents by itself yet: add it to a space as a skill (Settings, Skills) with the content of that file, and assign it. Every agent already reads the short description of `slack.post` when it lists the actions.
- [`workflows/post-the-answer.yaml`](../extensions/slack/workflows/post-the-answer.yaml): a teammate writes an answer and the next step posts it. Copy it into `workflows/` of the space.

## The folder is Polvo's

Polvo writes `extensions/slack` into its data folder each time it starts, whole, as that version has it. So an update of Polvo updates Slack, and a change made in that folder is gone at the next start. To change the extension, copy the folder under another name, such as `extensions/my-slack`: that is an extension of its own, with the actions `my-slack.post`, and Polvo never writes it.
