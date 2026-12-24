"""receive: turns a request of Slack's Events API into slack.mention or slack.dm, or drops it.

It reads {"headers", "body"}. Polvo checked the signature of the body; the headers are not used.
It answers with null to drop the request, or with the event:

  id            Slack's `event_id`. A message that Slack sends again has the same one.
  conversation  <channel>:<ts of the first message of the thread>, or the channel of a direct
                message.
  from          The id of the person, such as U0123ABCD.
  text          The message, without the mention of the bot. A last line says if it was cut or had
                files: the text is all that the agent reads of an event.
  data          Where slack.post answers: `channel`, and `thread` if the answer goes into one.
  restricted    True, except for a mention in what is surely a channel of the workspace's own.
"""

import json
import sys

# The subtypes of a new message of a person: none, one with a file, and a reply in a thread that
# is also sent to the conversation. Every other one is dropped: a bot's, an edit, a deletion, a
# join.
NEW_MESSAGE = (None, "file_share", "thread_broadcast")
# Polvo reads 64 KiB of answer. The rest is for the other keys, which are short.
MAX_TEXT_BYTES = 60 * 1024


def event_of(request):
    if request.get("type") != "event_callback":
        return None
    message = request["event"]
    direct = message.get("type") == "message" and message.get("channel_type") == "im"
    if not direct and message.get("type") != "app_mention":
        return None
    # An edit that mentions the bot comes as a mention with `edited`.
    if message.get("subtype") not in NEW_MESSAGE or message.get("bot_id") or message.get("edited"):
        return None
    sender = message.get("user")
    bots = [who.get("user_id") for who in request.get("authorizations") or [] if who.get("is_bot")]
    if not sender or sender in bots:
        return None

    text = message.get("text") or ""
    for bot in bots:
        text = text.replace(f"<@{bot}>", "")
    text = shortened(text.strip())
    if files := message.get("files"):
        text += f"\n\n(Files attached: {len(files)}. Polvo cannot read them.)"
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


def shortened(text):
    """The text, or as much of its start as fits, with a line that says so."""
    if len(as_json(text)) <= MAX_TEXT_BYTES:
        return text
    while len(as_json(text)) > MAX_TEXT_BYTES:
        text = text[: len(text) * 9 // 10]
    return f"{text}\n\n(The message was longer. Polvo cut the rest.)"


def as_json(value):
    # As UTF-8 and not as \u escapes, which would fill the 64 KiB that Polvo reads much sooner.
    return json.dumps(value, ensure_ascii=False).encode(errors="replace")


def is_own_channel(request, message):
    """Whether Slack says that this is a public channel, that it is not shared, and that the
    sender is of this workspace. Without a word of Slack on one of them, it is not. A private
    channel (`group`) is not either: Slack's pages do not agree on whether a group direct message
    can look like one."""
    team = request.get("team_id")
    sender_teams = [message.get("team")]
    sender_teams += [message[key] for key in ("user_team", "source_team") if key in message]
    return (
        message.get("channel_type") == "channel"
        and request.get("is_ext_shared_channel") is False
        and bool(team)
        and all(sender_team == team for sender_team in sender_teams)
    )


answer = event_of(json.loads(json.load(sys.stdin.buffer)["body"]))
sys.stdout.buffer.write(as_json(answer))
