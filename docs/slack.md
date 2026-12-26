# Slack

Slack comes with Polvo as an extension (`extensions/slack` in this repository; [the plan](plans/extensions.md) says what an extension is). With it, the agents of a space post to Slack, and so does a step of a workflow. An agent can also answer what people write in Slack: [Set up Slack](#set-up-slack) is one short path for both, and [Receive messages](#receive-messages) says what was never tried against a real Slack.

## Set up Slack

In Polvo, open **Settings**, then **Extensions**, and choose **Slack**. The page leads you through it and sees when each part is done. What you gave is saved at once, so you can stop and go on later.

1. **Connect Slack.** The page opens Slack with a form that makes the app: its name, its permissions, its two events and the address of this Polvo are filled in. You bring back the **Signing Secret**, let Slack check the address, install the app and bring back the **Bot User OAuth Token**.
2. **Choose who answers.** You pick an agent, see what a message from Slack can reach, and approve the workflow that answers. Polvo then puts it into the space as `workflows/answer-in-slack.yaml`.
3. **Try it.** You write to the bot, put yourself on the allowlist, and get an answer.

**To receive messages, Slack must reach Polvo from the internet.** Polvo needs a public HTTPS address, given with `--public-url` or `POLVO_PUBLIC_URL` ([Run on a VPS](install.md#run-on-a-vps)). The proxy in front of it must pass the `Host` header and the body on unchanged, as Caddy does. Without such an address the page sets up an app that only posts, with the one permission `chat:write`. To add answers later, open the setup again and give the app the new form.

- **The form** is [`slack-app.yaml`](../extensions/slack/slack-app.yaml), or [`slack-app-only-posts.yaml`](../extensions/slack/slack-app-only-posts.yaml) without an address. Of your Polvo it holds only the webhook address, which Slack needs. No secret is in it.
- **The name of the bot** is Polvo in the form. Change it in Slack's form if you want another one, and write to that name.
- **The bot posts only in channels that it is in:** `/invite @Polvo`.
- **Default channel** is optional: the id of the channel for posts that name none. It is at the end of the channel's **About** in Slack and looks like `C0123ABCD`.
- **The secrets** are kept encrypted in Polvo's database and are never shown again. No agent's sandbox holds them: an action runs in a sandbox of its own.
- **The network of the space must be on** (Settings of the space). With it off, a post fails with "Slack could not be reached".
- **Each space connects Slack for itself.** On the same page you can later replace a secret, change the default channel, or remove the connection, which deletes the secrets.

## slack.post

Posts text to a channel, or into a thread, with Slack's `chat.postMessage`. An agent calls it with `run_action`; a workflow runs it as an `action` step ([workflows](workflows/README.md)).

| Input | What it is |
| --- | --- |
| `text` | What to post, as Markdown. Slack shows it its own way. |
| `result` | In a workflow, without `text`: the id of the step in `depends_on` whose result is posted. With one step in `depends_on` it may be left out. |
| `channel` | The id of a channel. Without it, the channel of the message that started the run, or else the default channel of the settings. |
| `thread` | The `ts` of the message to answer, as text. Without it, a new message, or an answer to the message that started the run. |

- **The answer** is `{ "ok": true, "channel", "ts", "parts" }`. `ts` is that of the first message: pass it as `thread` to post under it.
- **Nothing to post** (no text, or only space) skips: `{ "skip": "there is no text to post" }`. In a workflow the step then shows as skipped.
- **A long text** goes out as several messages of at most 10,000 characters, in order, each cut after a line break where one is near. Slack takes 12,000 characters of Markdown in a message. A cut inside a fenced code block breaks the fence: Slack shows the first half as code that never closes and the rest as plain text. Nothing is repaired, so keep a long code block out of a post.
- **A refusal of Slack** fails the call and names Slack's code, such as `not_in_channel` or `channel_not_found`, with what to do. Nothing is tried again.
- **No answer of Slack** (a timeout, or a connection that dropped) fails the call too, and the error says that the message may be posted: Polvo cannot know.
- **A long text that fails in the middle** says what is posted: how many parts, how many characters of the text, the channel, and the `ts` of the first message. An agent can then post what is missing. **Retry** of a workflow step cannot: it runs the step from the start and posts the first parts a second time.
- **In a workflow, always give the step an `input`**, as the example does: `input: { result: answer }`.
- **In a run that a message in Slack started,** a step that names no `channel` answers where the message came from: in its thread, under a mention in a channel, or in the direct message. A `thread` in the input wins over that of the message. With a `channel` in the input nothing is taken from the message, not even its thread, since a thread belongs to its channel.

## Receive messages

Someone mentions the bot in a channel, or writes to it directly, and an agent answers there: in the thread of the message, or in the direct message. One Slack thread is one chat in Polvo, so a second mention in a thread goes on in that chat.

**Never tried for real yet: no real Slack workspace, no real sandbox and no live model.** All of it is tested with requests made by hand after Slack's documentation, with a stand-in for Slack's API and one for the sandbox, and with scripted answers in place of a model's. What only a real request can show is under [Not checked with a real Slack](#not-checked-with-a-real-slack).

The address of a space is `https://<your address>/webhooks/<token>`. The token belongs to its connection: a change of the connection keeps it, and removing the connection ends it, so a new connection needs its new address in Slack. Keep it to yourself. Who knows it can send requests, and Polvo refuses those that are not signed with the **Signing Secret**.

A message starts nothing until a workflow is on for its event: `slack.mention` or `slack.dm`. The setup turns `answer-in-slack` on for both. On the Slack page of the settings, under **Events**, you can choose another workflow or agent, or turn it off. Polvo runs the file only as you approved it: when it changes, messages wait until you approve it again or turn it off.

### Who gets an answer

Only people on the allowlist, which starts empty. The easy way to fill it: the person writes to the bot once, gets no answer, and shows up under **Refused lately** on the settings page, where you choose **Allow**. The refused message stays refused, so they write again. You can also type the member ID, which looks like `U0123ABCD`: in Slack it is in the person's profile, under **Copy member ID**.

**Open to everyone** lets others start work too, but never by a message that is `restricted`. Those always need the allowlist:

- **Direct messages.** All of them.
- **Shared channels.** Every mention in a channel that is shared with another company, also by your own people.
- **Private channels and group direct messages.** Every mention: Slack's documentation does not say for sure how to tell the two apart.
- **Anyone whose message Slack does not place in this workspace,** and every mention where Slack leaves one of these facts out.

So **Open to everyone** is only about mentions in public channels of your own workspace, and it does nothing if Slack does not name the kind of channel in a mention. Slack's examples of a mention do not.

The list decides who starts work, not whose words the agent reads, and everyone in the channel reads the answer.

### When no answer comes

Slack stays silent when something fails. Look in Polvo, first on the Slack page of the settings, under **Events**:

| What happened | Where you see it | What to do |
| --- | --- | --- |
| No request came | **Last event** is old, or **No event has come yet** | Check the address and the two events in Slack, and that the **Signing secret** in Polvo is the one of the Slack app. If Slack asked and the secret did not match, the page says so |
| Polvo could not read a request, or a run failed | **Last error** | For a run, open the chat of the conversation: the failed step says why and has **Retry**. `not_in_channel` means that the bot must be invited to the channel |
| The person is not allowed | **Refused lately**, under **Who may start work** | Choose **Allow**. They write again |
| The workflow was changed after you approved it, or cannot be used, such as a file that is gone | The workflow under its event: **Waits for you**, or **Cannot run** with the reason | **Review** and approve it, repair what the reason names, or turn it off. The messages wait until then |
| The sandbox cannot start, such as when Docker is down | **An event is waiting**, with the reason | Fix the reason. Polvo tries again every minute, and the message is not lost |
| 60 runs started within an hour | **Events are paused until** a time | Wait. Messages that come before that time are dropped, not kept: write again after it |

### What is read of a message

What `receive.py` makes of a message:

| In Slack | Event | Conversation | Always by the allowlist (`restricted`) |
| --- | --- | --- | --- |
| Someone mentions the bot in a channel | `slack.mention` | One for each thread. A mention outside a thread starts one | Yes, unless Slack says all of this: it is a public channel, it is not shared with another company, and the sender is of this workspace |
| Someone writes a direct message to the bot | `slack.dm` | One for each direct-message channel | Yes |

- **A mention in a group direct message** counts as a mention in a channel.
- **Taken:** a new message of a person, also one with files (`file_share`) and a reply in a thread that is also sent to the conversation (`thread_broadcast`).
- **Dropped:** messages of bots, also the bot's own, edits, deletions, and every message with another `subtype` of Slack.
- **Files** are not read. A last line of the text tells the agent how many were attached, also when there is no other text.
- **A text over about 60 KB** (some 20,000 Chinese or Japanese characters) is cut, and a last line tells the agent so.
- **The text** is without the mention of the bot. The rest is as Slack writes it: `<@U0123ABCD>` for another person, and `&lt;` for `<`.
- **The `data`** names where to answer: `channel`, and `thread` for a mention or a message in a thread.
- **The `id`** is Slack's `event_id`, so that a message which Slack sends twice can be known.

### Not checked with a real Slack

- Whether Slack's pages look as the setup describes them, and whether Slack takes the filled-in form as it is.
- Whether Slack checks the address by itself when the app is made. The signing secret is not in Polvo by then, so the owner lets Slack check it again.
- Whether a mention names the kind of channel (`channel_type`) and the team of the sender (`team`), and whether `is_ext_shared_channel` comes with it. If not, every mention is `restricted`.
- Whether Slack names the bot in `authorizations`. If not, the mention of the bot stays in the text. The bot's own messages are dropped either way, by their `bot_id`.
- Whether Slack's second try of a request keeps its `event_id`. If not, that message is answered twice.
- Whether a reply in a thread that is also sent to the channel comes as one event or as two. Two would be answered twice.
- What a mention in a group direct message looks like.

## The skill and the examples

- `skills/slack/SKILL.md` tells an agent how to post well. It does not reach the agents by itself yet: add it to a space as a skill (Settings, Skills) with the content of that file, and assign it. Every agent already reads the short description of `slack.post` when it lists the actions.
- [`workflows/post-the-answer.yaml`](../extensions/slack/workflows/post-the-answer.yaml): a teammate writes an answer and the next step posts it. Copy it into `workflows/` of the space.
- [`workflows/answer-in-slack.yaml`](../extensions/slack/workflows/answer-in-slack.yaml): an agent answers a message in Slack where it came from. The [setup](#set-up-slack) adds it and turns it on.

## The folder is Polvo's

Polvo writes `extensions/slack` into its data folder each time it starts, whole, as that version has it. So an update of Polvo updates Slack, and whatever else was at that place is gone at the next start, without a warning: a file you changed, a file you added, or a folder or a link of your own with the name `slack`. The secrets and the default channel are not in the folder. They are in Polvo's database and stay.

To change the extension, copy the folder under another name, such as `extensions/my-slack`: that is an extension of its own, with the action `my-slack.post`, and Polvo never writes it. Its events are then `my-slack.mention` and `my-slack.dm`. To receive them and to answer where they came from, change `slack.` to `my-slack.` in the event names of its `receive.py` and in `"slack."` of its `actions/post.py`, and `slack.post` in its `workflows/answer-in-slack.yaml`. Its setup works as it is: it names events without the `slack.`.

If `extensions` itself is a link, Polvo writes nothing there and says so in its log.
