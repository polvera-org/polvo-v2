# Slack

Slack comes with Polvo as an extension (`extensions/slack` in this repository; [the plan](plans/extensions.md) says what an extension is). With it, the agents of a space post to Slack, and so does a step of a workflow. Polvo does not yet answer what people write in Slack: that is the next step of the plan, and [Receive messages](#receive-messages-not-yet) says what is ready.

## Set up the Slack app

Once per Slack workspace. It takes about five minutes.

1. Open <https://api.slack.com/apps> and choose **Create New App**, then **From scratch**. Give it the name the bot should have, and pick your workspace.
2. In **OAuth & Permissions**, under **Scopes**, **Bot Token Scopes**, add `chat:write`. Posting needs nothing else.
3. At the top of the same page, **Install to Workspace**, and allow it.
4. Copy the **Bot User OAuth Token**. It starts with `xoxb-`.
5. In Slack, invite the bot to each channel it should post in: `/invite @<the bot's name>`.
6. In Polvo, open **Settings**, then **Extensions**, and choose **Slack**. Paste the token as **Bot token** and choose **Connect**. **Signing secret** is optional: without it the page says **Connected** all the same, and `slack.post` works. **Default channel** is optional: the id of the channel that gets a post which names none. The id is at the end of the channel's **About** in Slack and looks like `C0123ABCD`.

Each space connects Slack for itself. On the same page you can replace the token, change the default channel, or remove the connection, which deletes the token.

The token is kept encrypted in Polvo's database and is never shown again. No agent's sandbox holds it: the action runs in a sandbox of its own.

The network of the space must be on (Settings of the space): the sandbox of the action reaches Slack only then. With it off, the call fails with "Slack could not be reached".

## slack.post

Posts text to a channel, or into a thread, with Slack's `chat.postMessage`. An agent calls it with `run_action`; a workflow runs it as an `action` step ([workflows](workflows/README.md)).

| Input | What it is |
| --- | --- |
| `text` | What to post, as Markdown. Slack shows it its own way. |
| `result` | In a workflow, without `text`: the id of the step in `depends_on` whose result is posted. With one step in `depends_on` it may be left out. |
| `channel` | The id of a channel. Without it, the default channel of the settings. |
| `thread` | The `ts` of the message to answer, as text. Without it, a new message. |

- **The answer** is `{ "ok": true, "channel", "ts", "parts" }`. `ts` is that of the first message: pass it as `thread` to post under it.
- **Nothing to post** (no text, or only space) skips: `{ "skip": "there is no text to post" }`. In a workflow the step then shows as skipped.
- **A long text** goes out as several messages of at most 10,000 characters, in order, each cut after a line break where one is near. Slack takes 12,000 characters of Markdown in a message. A cut inside a fenced code block breaks the fence: Slack shows the first half as code that never closes and the rest as plain text. Nothing is repaired, so keep a long code block out of a post.
- **A refusal of Slack** fails the call and names Slack's code, such as `not_in_channel` or `channel_not_found`, with what to do. Nothing is tried again.
- **No answer of Slack** (a timeout, or a connection that dropped) fails the call too, and the error says that the message may be posted: Polvo cannot know.
- **A long text that fails in the middle** says what is posted: how many parts, how many characters of the text, the channel, and the `ts` of the first message. An agent can then post what is missing. **Retry** of a workflow step cannot: it runs the step from the start and posts the first parts a second time.
- **In a workflow, always give the step an `input`**, as the example does: `input: { result: answer }`.

Later, when a message in Slack starts a run, the event will name the channel and the thread, and `slack.post` will answer there unless the input says otherwise.

## Receive messages: not yet

**Nobody gets an answer in Slack yet.** Polvo checks and saves what Slack sends, `receive.py` reads it, and a workflow that is on for the event runs. But `slack.post` does not find the channel and the thread of the message by itself, and the settings page, which has the events and who may start them, does not show the request address yet, so step 4 cannot be done today. This is what the Slack app will need:

1. In **OAuth & Permissions**, the bot token scopes `app_mentions:read` and `im:history`, beside `chat:write`. Install the app to the workspace again after that.
2. In **App Home**, the **Messages Tab**, with messages from people allowed. Without it nobody can write to the bot directly.
3. In **Basic Information**, under **App Credentials**, the **Signing Secret**. Paste it in Polvo as **Signing secret**: Polvo refuses every request that is not signed with it.
4. In **Event Subscriptions**, turn events on and give the **Request URL**: `https://<your address>/webhooks/<token>`, where the token belongs to the connection of the space. Slack must reach it from the internet, so Polvo needs a public HTTPS address, given to it with `--public-url`. Then add `app_mention` and `message.im` under **Subscribe to bot events**.

What `receive.py` makes of a message:

| In Slack | Event | Conversation | Always by the allowlist (`restricted`) |
| --- | --- | --- | --- |
| Someone mentions the bot in a channel | `slack.mention` | One for each thread. A mention outside a thread starts one | Yes, unless Slack says all of this: it is a public channel, it is not shared with another company, and the sender is of this workspace |
| Someone writes a direct message to the bot | `slack.dm` | One for each direct-message channel | Yes |

- **A mention in a group direct message** counts as a mention in a channel, and is `restricted`. So is one in a private channel, because Slack's documentation does not say for sure how to tell the two apart. Slack's examples of a mention do not name the kind of channel at all. If the real ones do not either, every mention is `restricted`, and only people on the allowlist can start work.
- **Taken:** a new message of a person, also one with files (`file_share`) and a reply in a thread that is also sent to the conversation (`thread_broadcast`).
- **Dropped:** messages of bots, also the bot's own, edits, deletions, and every message with another `subtype` of Slack.
- **Files** are not read. A last line of the text tells the agent how many were attached, also when there is no other text.
- **A text over about 60 KB** (some 20,000 Chinese or Japanese characters) is cut, and a last line tells the agent so.
- **The text** is without the mention of the bot. The rest is as Slack writes it: `<@U0123ABCD>` for another person, and `&lt;` for `<`.
- **The `data`** names where to answer: `channel`, and `thread` for a mention or a message in a thread.
- **The `id`** is Slack's `event_id`, so that a message which Slack sends twice can be known.

## The skill and the example

- `skills/slack/SKILL.md` tells an agent how to post well. It does not reach the agents by itself yet: add it to a space as a skill (Settings, Skills) with the content of that file, and assign it. Every agent already reads the short description of `slack.post` when it lists the actions.
- [`workflows/post-the-answer.yaml`](../extensions/slack/workflows/post-the-answer.yaml): a teammate writes an answer and the next step posts it. Copy it into `workflows/` of the space.

## The folder is Polvo's

Polvo writes `extensions/slack` into its data folder each time it starts, whole, as that version has it. So an update of Polvo updates Slack, and whatever else was at that place is gone at the next start, without a warning: a file you changed, a file you added, or a folder or a link of your own with the name `slack`. The secrets and the default channel are not in the folder. They are in Polvo's database and stay.

To change the extension, copy the folder under another name, such as `extensions/my-slack`: that is an extension of its own, with the action `my-slack.post`, and Polvo never writes it.

If `extensions` itself is a link, Polvo writes nothing there and says so in its log.
