"""receive: turns a request of Slack's Events API into slack.mention or slack.dm, or drops it.

It reads {"headers", "body"}. Polvo checked the signature of the body; the headers are not used.
It answers with null to drop the request, or with the event:

  id            Slack's `event_id`. A message that Slack sends again has the same one.
  conversation  <channel>:<ts of the first message of the thread>, or the channel of a direct
                message.
  from          The id of the person, such as U0123ABCD.
  text          The message, without the mention of the bot.
  data          Where slack.post answers: `channel`, and `thread` if the answer goes into one.
  restricted    True for a direct message, and in a channel that is not surely the workspace's own.
"""

import json
import sys


def event_of(request):
    if request.get("type") != "event_callback":
        return None
    message = request["event"]
    direct = message.get("type") == "message" and message.get("channel_type") == "im"
    if not direct and message.get("type") != "app_mention":
        return None
    # A subtype is anything but a new message of a person: a bot's, an edit, a deletion, a join.
    # An edit that mentions the bot comes as a mention with `edited`.
    if message.get("subtype") or message.get("bot_id") or message.get("edited"):
        return None
    sender = message.get("user")
    bots = [who.get("user_id") for who in request.get("authorizations") or [] if who.get("is_bot")]
    if not sender or sender in bots:
        return None

    text = message.get("text") or ""
    for bot in bots:
        text = text.replace(f"<@{bot}>", "")
    channel = message["channel"]
    thread = message.get("thread_ts")
    if not direct:
        # The answer to a mention goes under it.
        thread = thread or message["ts"]
    return {
        "event": "slack.dm" if direct else "slack.mention",
        "id": request["event_id"],
        "conversation": channel if direct else f"{channel}:{thread}",
        "from": sender,
        "text": text.strip(),
        "data": {"channel": channel, "thread": thread} if thread else {"channel": channel},
        "restricted": direct or not is_own_channel(request, message),
    }


def is_own_channel(request, message):
    """Whether Slack says that the channel is not shared and that the sender is of this workspace.
    Without a word of Slack on either, it is not."""
    team = request.get("team_id")
    sender_teams = [message.get("team")]
    sender_teams += [message[key] for key in ("user_team", "source_team") if key in message]
    return (
        request.get("is_ext_shared_channel") is False
        and bool(team)
        and all(sender_team == team for sender_team in sender_teams)
    )


answer = event_of(json.loads(json.load(sys.stdin.buffer)["body"]))
# As UTF-8 and not as \u escapes, which would fill the 64 KiB that Polvo reads much sooner.
sys.stdout.buffer.write(json.dumps(answer, ensure_ascii=False).encode(errors="replace"))
