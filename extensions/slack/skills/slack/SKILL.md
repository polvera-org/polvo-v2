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
- A text over 10,000 characters is posted as several messages, in order. That is rarely what a channel wants: post a summary, and say where the rest is.
- Never post a secret, a token, or a file of the owner that was not meant for the channel. A channel has more readers than this chat.

## When it fails

A failed call names Slack's error code. Nothing is tried again for you.

- If the error says that parts were posted before, do not post the whole text again: post what is missing.
- If it says that the message may be posted, look before you post again, or tell the owner.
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

`input` takes `channel` and `thread` here too. When the step before it said nothing, the post is skipped.
