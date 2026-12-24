"""slack.post: posts text to a Slack channel, or into a thread, with chat.postMessage.

What it reads of the call (docs/slack.md has the same list):

  input.text     What to post, as Markdown.
  input.result   Without `text`: the id of the step whose result is posted. Without both, the
                 result of the one step that this step depends on.
  input.channel  Where: a channel id such as C0123ABCD. Without it, the channel of the message
                 in Slack that started the run, and without such a message, the setting `channel`.
  input.thread   The `ts` of the message to answer, as text. Without it, and without
                 `channel`, the thread of the message that started the run, if it has one.
                 Else a new message.
  event.data     `channel` and `thread` of that message, as receive.py wrote them. Read only
                 when `event.event` starts with `slack.`: elsewhere these words mean other things.

It answers {"ok": true, "channel": <id>, "ts": <of the first message>, "parts": <how many>},
or {"skip": <why>} when there is no text.

A long text goes out in parts. When a part fails, the error says what was posted before it.
"""

import http.client
import json
import os
import sys
import urllib.error
import urllib.request

# Only a test sets this, to a server of its own. A sandbox gets no variable of a space.
API = os.environ.get("SLACK_API_URL", "https://slack.com/api")
# Slack takes 12,000 characters of Markdown in one message and does not say how it counts them.
MAX_CHARS = 10_000

HINTS = {
    "not_in_channel": "Invite the bot to the channel: /invite @<the bot's name>.",
    "channel_not_found": "Use the id of the channel, such as C0123ABCD. "
    "A private channel must have the bot invited.",
    "invalid_auth": "The bot token in the settings of the extension is not valid.",
    "not_authed": "The bot token in the settings of the extension is not valid.",
    "token_revoked": "The bot token was revoked. Give a new one in the settings of the extension.",
    "ratelimited": "Slack takes about one message a second in a channel. Wait before the next.",
}


def fail(why):
    print(why, file=sys.stderr)
    sys.exit(1)


def text_of(given, results):
    """The text to post: what the caller gave, or else the result of a step."""
    text = given.get("text")
    if text is None:
        step = given.get("result")
        if step is not None:
            if not isinstance(step, str):
                fail("`result` must be the id of a step, as text.")
            if step not in results:
                fail(f"`result` names the step {step}, and this step does not depend on it.")
            text = results[step]
        elif len(results) == 1:
            text = next(iter(results.values()))
        elif results:
            steps = ", ".join(sorted(results))
            fail(f"Which result to post? Name one step as `result` in the input: {steps}.")
        else:
            text = ""
    if not isinstance(text, str):
        fail("`text` must be text.")
    return text


def parts_of(text):
    """The text in pieces that Slack takes whole. Nothing is left out: a piece ends after a
    line break where one is near, or else after a space, or else anywhere."""
    parts = []
    while len(text) > MAX_CHARS:
        cut = text.rfind("\n", MAX_CHARS // 2, MAX_CHARS) + 1
        cut = cut or text.rfind(" ", MAX_CHARS // 2, MAX_CHARS) + 1 or MAX_CHARS
        parts.append(text[:cut])
        text = text[cut:]
    parts.append(text)
    # Slack refuses a message of nothing but space.
    return [part for part in parts if part.strip()]


def post(token, message):
    """One message. Returns Slack's answer, or (None, why) when Slack did not take it."""
    request = urllib.request.Request(
        f"{API}/chat.postMessage",
        data=json.dumps(message).encode(),
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json; charset=utf-8",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            answer = json.load(response)
    except urllib.error.HTTPError as err:
        code = "ratelimited" if err.code == 429 else f"HTTP {err.code}"
        return None, refusal(code, {})
    except urllib.error.URLError as err:
        return None, f"Slack could not be reached ({err.reason}). Is the network of the space on?"
    except (OSError, http.client.HTTPException, ValueError):
        # The request went out: a timeout, a connection that Slack dropped, or half an answer.
        return None, "Slack did not answer, or not with JSON. The message may be posted."
    if not isinstance(answer, dict) or not answer.get("ok"):
        answer = answer if isinstance(answer, dict) else {}
        return None, refusal(str(answer.get("error", "no error code")), answer)
    return answer, None


def stripped(value):
    return value.strip() if isinstance(value, str) else value


def refusal(code, answer):
    why = f"Slack refused the message: {code}."
    if code == "missing_scope":
        why += f" The Slack app needs the scope {answer.get('needed', 'chat:write')}."
    elif code in HINTS:
        why += " " + HINTS[code]
    return why


def main():
    call = json.load(sys.stdin)
    given = call.get("input")
    # Anything but an object has none of the keys.
    given = given if isinstance(given, dict) else {}
    settings = call.get("settings") or {}
    token = (call.get("credentials") or {}).get("bot_token", "")

    parts = parts_of(text_of(given, call.get("results") or {}))
    if not parts:
        print(json.dumps({"skip": "there is no text to post"}))
        return
    channel, thread = stripped(given.get("channel")), given.get("thread")
    if not channel:
        event = call.get("event") or {}
        ours = event.get("event", "").startswith("slack.")
        origin = (event.get("data") if ours else None) or {}
        channel = origin.get("channel") or stripped(settings.get("channel"))
        # A thread is one of its channel: it never goes with a channel that the input names.
        if thread is None:
            thread = origin.get("thread")
    if not isinstance(channel, str):
        fail("No channel: pass `channel`, or set the default channel in the settings of Slack.")
    # As a number, the last digits of a `ts` would be lost.
    if thread is not None and not isinstance(thread, str):
        fail('`thread` must be the `ts` of a message as text, such as "1712345678.123456".')
    # Before any request: such a token cannot be a header, and the error for that reads like
    # one of a request that went out.
    if not isinstance(token, str) or not (token.isascii() and token.isprintable()):
        fail(
            "The bot token in the settings of the extension is not valid: it has a line break "
            "or another character that no token has. Nothing was posted."
        )

    first = None
    for at, part in enumerate(parts):
        message = {"channel": channel, "markdown_text": part}
        if thread:
            message["thread_ts"] = thread
        answer, why = post(token, message)
        if why:
            if at:
                chars = sum(len(posted) for posted in parts[:at])
                why = (
                    f"Part {at + 1} of {len(parts)} of the text failed. {why} "
                    f"The {at} before it {'is' if at == 1 else 'are'} posted: the first "
                    f"{chars} characters of the text, in {channel}, the first message with "
                    f"the ts {first.get('ts')}."
                )
            fail(why)
        first = first or answer
        # The next part goes where Slack put this one, also when a name was given.
        channel = answer.get("channel") or channel
    print(json.dumps({"ok": True, "channel": channel, "ts": first.get("ts"), "parts": len(parts)}))


main()
