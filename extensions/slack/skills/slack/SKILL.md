---
name: slack
description: Post to Slack with the action slack.post. Read it before you post a message or answer in a thread.
---

# Slack

You post with the tool `run_action`:

```json
{ "action": "slack.post", "input": { "text": "The build is green.", "channel": "C0123ABCD" } }
```

| Key | What it is |
| --- | --- |
| `text` | What to post, as Markdown. |
| `channel` | The id of the channel, such as `C0123ABCD`. Leave it out to post to the default channel of the space. |
| `thread` | The `ts` of the message to answer, as text. Leave it out for a new message. |

The answer has `channel` and `ts`. Keep the `ts` if more will follow: pass it as `thread` and the next message goes under the first.

## Where

- Use the id of a channel, not its name. A person finds it in Slack under the channel's name, at the end of "About". If you have no id and no default channel is set, ask.
- The bot posts only where it is a member. `not_in_channel` means that someone must invite it there: `/invite @<the bot's name>`. You cannot do that.
- To answer a message, post into its thread. The `ts` of the first message of the thread is the one to pass, never that of a reply.

## What

- Write for someone who reads it between two other things: the point first, in one or two sentences. Details after, or in the thread.
- One message, not five. Each one can ring on a phone.
- Normal Markdown works: bold, lists, links, code. Tables and headings do not show well, so use a list.
- To mention someone, write `<@U0123ABCD>` with the id of the person. A name with @ does nothing. Mention only who must act.
- A text over 10,000 characters is posted as several messages, in order, and a code block that is cut that way no longer shows as code. That is rarely what a channel wants: post a summary, and say where the rest is.
- Never post a secret, a token, or a file of the owner that was not meant for the channel. A channel has more readers than this chat.

## When it fails

A failed call names Slack's error code. Nothing is tried again for you.

- If the error says that parts of a long text are posted, do not post the whole text again. It gives the number of characters that are posted and the `ts` of the first message: post the text from there on, with that `ts` as `thread` if the text should stay together.
- If it says that the message may be posted, do not post it again by yourself: you cannot read the channel. Tell the owner what you sent and let them look.
- `invalid_auth`, `token_revoked` and `missing_scope` are for the owner to fix, in Settings > Extensions and in the Slack app. Say so and stop.

## In a workflow

A step posts the result of the step before it:

```yaml
- id: post
  type: action
  depends_on: [answer]
  with:
    action: slack.post
    input: { result: answer }
```

Always write `input`, with `result` as the id of the step to post. It takes `channel` and `thread` here too. In a run that a message in Slack started, leave both out: the post then answers where the message came from. When the step before it said nothing, the post is skipped.

If a long text failed in the middle, Retry of the step posts the first parts a second time. Post what is missing with `run_action` instead.
