# Extensions: the format as it is today

How to write an extension for `api: 0`, exactly as the code on `main` reads it. [The plan](plans/extensions.md) says why it is this way and where it goes; where the two differ, this guide follows the code, and [the last section](#where-the-format-bent) lists the difference. Slack is the worked example: its folder is [`extensions/slack/`](../extensions/slack), and [docs/slack.md](slack.md) says how to set it up and what `slack.post` takes.

`api: 0` may still change. Nothing here was tried with a real sandbox, a real Slack or a live model: see [Receive messages](slack.md#receive-messages).

## The folder

An extension is a folder in `extensions/` of Polvo's [data folder](install.md#data-locations), once for the whole install. Each space connects it for itself.

```
extensions/slack/
  extension.yaml              the manifest
  slack-app*.yaml             the forms of the Slack app, for the setup
  actions/post.py             the program of the action slack.post
  receive.py                  turns a request of Slack into an event
  skills/slack/SKILL.md       how an agent posts well
  workflows/*.yaml            examples to copy into a space
```

- **The id is the folder's name:** lowercase letters, digits and `-` ([`types/extensions.rs`](../apps/server/src/types/extensions.rs)). A folder with another kind of name is not listed. Actions and events are `<id>.<name>`: `slack.post`, `slack.mention`.
- **Only `extension.yaml` has a fixed name.** The programs are where the manifest says. Of the rest, Polvo reads only the files that the [setup](#the-setup) names.
- **Every part is optional.** `api` and `title` alone are a valid manifest.
- **No links at the top.** If `extensions/<id>` or its `extension.yaml` is a link, the extension is listed with that as its error and nothing of it runs. A link inside the folder is followed in the sandbox, which holds only the folder ([`extensions/mod.rs`](../apps/server/src/extensions/mod.rs), `load`).
- **The manifest is read at each use:** each call of an action, each request, each look at the settings page. A change needs no restart.
- **No agent's sandbox mounts `extensions/`.** The owner puts the folder there, on the machine.
- **`extensions/slack` and `extensions/github` are Polvo's.** Each start writes them again, whole ([The folder is Polvo's](slack.md#the-folder-is-polvos)). A copy under another name is yours. [GitHub](github.md) is the second example: a service that signs the body alone, and events that are not messages.

## The manifest

`extension.yaml` is YAML. A key that is not in this table is refused, at every level, so an extension written for a later Polvo fails when it is read and not in the middle of its work.

| Key | Type | Rules |
| --- | --- | --- |
| `api` | number | Needed. Must be the number `0`; `"0"` as text is refused. Checked first. |
| `title` | text | Needed, not empty. The name on the settings page. |
| `credentials` | list of fields | Optional. The secrets a space gives. |
| `settings` | list of fields | Optional. Plain text a space may set. |
| `actions` | map, by name | Optional. Each: `description` (text) and `run` (list of texts), both needed and not empty. |
| `events` | map, by name | Each: `description` (text), needed and not empty. |
| `webhook` | map | `signing`: `slack-v0` or `hmac-sha256`. `secret`: the `key` of one of the `credentials`. Both needed. `signature_header`: the name of a header, in lowercase; needed with `hmac-sha256` and refused with `slack-v0`. See [how a request is checked](#receive). |
| `receive` | map | `run` (list of texts), needed and not empty. |
| `setup` | map | Optional. What the page shows to set the extension up: see [The setup](#the-setup). |

- **A field** is `key`, `label` and an optional `help`. `key` is lowercase letters, digits and `_`, once per list. `label` is not empty. `help` is one line under the field; one of spaces only counts as none. A field of `credentials` can also have a `prefix`, such as `xoxb-`: how its value starts. The page then says at once when another text was pasted; the server takes any value. There is no `type`: the list says what a field is.
- **A name** of an action or an event is lowercase letters, digits and `-`.
- **`run`** is the program and its arguments, such as `[python3, actions/post.py]`. It is started in the extension's folder, with no shell. The first text must not be empty.
- **`webhook`, `events` and `receive` come together:** a manifest with a `webhook`, a `receive` or at least one event needs all three. An empty `events: {}` or a `webhook: null` counts as none. The one exception is [Polvo's own extension](#polvos-own-extension-and-schedules).
- **A `description`** is plain text, not Markdown. Agents read that of an action when they list the actions; the owner reads that of an event before turning it on. It is the only place that says what an action reads as `input`.

**When it is wrong,** except for a mistake in `setup`, the whole extension is refused with one sentence that names the key, such as ``unknown field `page` `` or ``extension.yaml has `api: 1`, and this Polvo reads only `api: 0` ``. The settings page lists the extension with that sentence, a call of one of its actions fails with it, and a webhook request for it gets `401` with the reason in the server's log. The checks and their words are in `read_manifest` and its tests in [`extensions/mod.rs`](../apps/server/src/extensions/mod.rs).

[Slack's manifest](../extensions/slack/extension.yaml) uses every key but `signature_header`, which [GitHub's](../extensions/github/extension.yaml) has.

### A whole small one

A made-up shop that says when an order was paid, and can be asked about an order. Three files in `extensions/shop/`, and [a workflow](#workflows-and-skills) in its `workflows/`:

```yaml
# extension.yaml
api: 0
title: Shop
credentials:
  - key: api_key
    label: API key
    prefix: shop_
    help: In the shop, under Developer.
  - key: webhook_secret
    label: Webhook secret
    help: A long random text that you make up. Give the shop's webhook the same.
actions:
  get-order:
    description: 'Reads one order. Input: {"id": "<order id>"}.'
    run: [python3, get_order.py]
events:
  order-paid:
    description: 'Someone paid an order. The email is what the buyer typed: Allow lets in anyone who types it.'
webhook:
  signing: hmac-sha256
  signature_header: x-shop-signature-256
  secret: webhook_secret
receive:
  run: [python3, receive.py]
```

```python
# receive.py
import json, sys

body = json.loads(json.load(sys.stdin)["body"])
event = None
if body.get("type") == "order.paid":
    order = body["order"]
    event = {
        "event": "shop.order-paid",
        "id": f"paid:{order['id']}",
        "conversation": order["id"],
        # The buyer typed it: nothing shows that it is theirs.
        "from": order["email"].strip().lower(),
        "text": f"Order {order['id']} was paid. The buyer wrote: {order.get('note', '')}",
        "data": {"order": order["id"]},
        "restricted": False,
    }
print(json.dumps(event, ensure_ascii=False))
```

```python
# get_order.py
import json, os, sys, urllib.parse, urllib.request

call = json.load(sys.stdin)
order = (call.get("input") or {}).get("id")
event = call.get("event") or {}
if not order and event.get("event", "").startswith("shop."):
    order = event["data"]["order"]
if not order:
    sys.exit('no order to read: pass input {"id": "..."}')
api = os.environ.get("SHOP_API_URL", "https://api.shop.example")  # the variable is for tests
request = urllib.request.Request(
    f"{api}/orders/{urllib.parse.quote(order, safe='')}",
    headers={"Authorization": f"Bearer {call['credentials']['api_key']}"},
)
with urllib.request.urlopen(request, timeout=30) as reply:
    print(json.dumps(json.load(reply)))
```

## Install it

1. **Copy the folder** to `extensions/<id>` in the data folder of the machine that runs Polvo. The server prints where that is when it starts. No restart is needed: reload the page.
2. **Connect it** in the space (Settings, Extensions). A manifest that cannot be read shows its reason here.
3. **Copy a workflow** from the extension's `workflows/` into `workflows/` of the space, unless the [setup](#the-setup) adds it.
4. **Give the service the webhook address** and the secret. The page shows the address under **Events** (and in a setup's part with `address_check`), only when Polvo was started with `--public-url`.
5. **Turn the workflow on** under **Events**, for each event that should start it, and pick the agent.
6. **Say who may start work:** **Allow** a sender who was refused, or **Open to everyone** ([Events](#events-and-who-may-start-work)).

## The setup

Without `setup`, the page shows all fields and one button. With it, the page leads the owner step by step ([`extensions/setup.rs`](../apps/server/src/extensions/setup.rs)). Slack's is the example. All words are the extension's own: Polvo has none for a single service.

**`try` is made for a service that people chat in:** it waits for a message and its answer. For a service that only reports something, such as a booking or a payment, leave it out. The second stage, which the page calls **Agent**, then speaks of events and not of messages. `connect` alone is enough too: its parts take the secrets and, with `address_check`, show the webhook address, and the owner then turns the workflow on under **Events**.

| Key | What it is |
| --- | --- |
| `connect` | The parts of the first stage, at least one. Each has `title`, `text`, and `fields`, `address_check: true` or both. It can have `link`, `help` and `text_without_address`. |
| `answer` | `workflow`, the name of a file in the extension's `workflows/` without `.yaml`, and `events`, without the id: `[dm, mention]`. The second stage: the owner picks an agent, reads and approves it, and the page puts the file into the space. A part of `connect` must ask for the secret that `webhook` names: without it no message is accepted. |
| `try` | What to try then. Each has `title`, `text`, `event` (one of those in `answer`) and `until`: `sender_allowed` (the owner let the sender of the message in) or `answered` (its run is done). With it, the second stage speaks of messages and answers; without it, of events. It can have `copy`, a list of texts to copy, and `help`. |

```yaml
setup:
  connect:
    - title: Make the app
      text: Make an app in the service, and bring back its **Signing secret**.
      fields: [signing_secret]
      address_check: true
      link:
        label: Open the service
        url: https://service.example/apps/new
        file: app.yaml
        parameter: manifest
        # Needed when app.yaml holds {{webhook_address}}, and only then: the same file without it.
        file_without_address: app-without-address.yaml
  answer:
    workflow: answer-in-service      # the file workflows/answer-in-service.yaml
    events: [mention]
  try:
    - title: Write to it
      text: Mention the bot. Then choose **Allow**.
      event: mention
      until: sender_allowed
```

- **`fields`** are keys of `credentials` and `settings`. Each is asked for once, and every credential that is needed must be asked for. A setting may stay empty: it holds nothing up.
- **`address_check`** makes the part show the webhook address, to copy, and wait until the service checked it. The part, or one before it, must ask for the secret that `webhook` names.
- **`link`** has a `label` and an `https` `url`. With `file` and `parameter` the page adds the text of the file to the address, as `<url>&<parameter>=<text>`. `{{webhook_address}}` in the file becomes the address of the space. It is the only slot, and no secret can get in.
- **Without a public address,** the page offers to set up only what works without: no part that only checks the address, and no `answer` and `try`. It then shows `text_without_address` in place of `text`, and a link takes its `file_without_address`. A file with the slot needs one.
- **`help`** has a `text` and can have a `title`. It is folded, or opens when nothing came for a minute.
- **Every text** is plain. Line breaks stay, and `**bold**` is the only markup.
- **A file** is a path inside the extension's folder to a UTF-8 file of at most 4 KiB, or 64 KiB for the workflow. A link on the way is refused, also one to a place inside the folder.
- **A mistake in `setup`** stops nothing else: the page shows the reason and the plain form, and the actions and events work.
- **No progress is stored.** The page sees it from what is saved: the secrets, the check of the address, the workflow, the allowlist and the last runs.

## Credentials, settings and data

- **A space connects an extension** on its page (Settings, Extensions), which Polvo draws from the manifest: one secret field for each of `credentials`, one text field for each of `settings`.
- **Connected means every credential is given,** except the one that `webhook.secret` names: without that one the space receives no events and its actions run ([`Manifest::is_optional`](../apps/server/src/extensions/mod.rs)). So an action must not need that secret. Every setting may stay empty.
- **Values are text,** trimmed. One that is not sent stays as it was, an empty one is removed, and a key that the manifest does not have is refused ([`extensions/connection.rs`](../apps/server/src/extensions/connection.rs)).
- **Secrets are encrypted** in Polvo's database, as one value for the connection, and never go back to the page: it learns only that one is set.
- **When a newer manifest asks for one more credential,** no action of the extension runs in a space until its owner gives it. The page and the refusal both say `<label> is needed`.
- **Removing the connection** deletes the secrets, the settings, the webhook address, the workflows that were on, the allowlist and the saved requests. A connection whose folder is gone stays listed, so that it can be removed.
- **An extension has no data of its own.** There is no `data` key and no folder that a program can keep: its own folder is read-only, and what it writes elsewhere, such as in `/tmp`, is gone with the sandbox after the call. What an action must remember is in the service.

## An action

An action is a program that reads one JSON object on stdin and prints JSON. It is written once and called two ways:

- **By an agent,** with the tool `run_action { action: "slack.post", input: … }`, the same on every harness. Without `action` the tool lists the actions that the space can run now, each with its description. The agent gets `{ ok: true, answer }`, or `{ ok: true, skipped: "<why>" }`, or the error ([`runtime/action_tool.rs`](../apps/server/src/runtime/action_tool.rs)).
- **By a workflow,** as a step: `type: action` with `with: { action: slack.post, input: … }`. The step's output is the answer, as JSON text. [An action as a step](workflows/README.md#an-action-as-a-step) has the rest.

Both ask the same question first, in the same words: the space connected the extension, the connection has every needed credential, and the extension has the action (`connection_for`).

**What it gets** on stdin ([`extensions/action.rs`](../apps/server/src/extensions/action.rs), `ActionCall`):

| Key | What it holds |
| --- | --- |
| `input` | What the agent passed, or the step's `input`. `null` without one. At most 64 KiB as JSON. |
| `event` | In a run that an event started: the event as Polvo keeps it. That is what [`receive` answered](#receive) after cleaning: `id`, `conversation` and `from` trimmed, `text` without its control characters, and `data: null` and `restricted: false` where they were left out. Else `null`, also for every call of an agent. |
| `results` | In a workflow: the output of each step in the step's `depends_on`, as text, by step id. Else `{}`. |
| `settings` | The settings of the space, as texts by key. One that is not set is missing. |
| `credentials` | The secrets of the space, as texts by key. |

Read each with a fallback, and ignore keys you do not know: Polvo may add some. [`post.py`](../extensions/slack/actions/post.py) shows the way, from `call.get("input")` on.

**`event` may be another extension's.** Any workflow that the owner approved can call the action, also one that an event of another extension or of Polvo started. So look at `event.event` before you trust `event.data`.

**How `post.py` reads them** ([slack.post](slack.md#slackpost) has the table of its `input`):

- **The text** is `input.text`. Without it, it is the result of the step that `input.result` names, which must be in the step's `depends_on`. Without both, it is the one result when `results` holds exactly one. With several results and no `result`, the call fails and lists the steps.
- **The channel** is `input.channel`. Without it, it is `event.data.channel`, and without that, the setting `channel`. The thread is `input.thread`, or else `event.data.thread`. With an `input.channel`, nothing is taken from the event, not even its thread: a thread belongs to its channel.
- **It checks that `event.event` starts with `slack.`** before it reads `event.data`, for the reason above: the `data` of another extension's event may have a `channel` that means something else.

**What it must print:** one JSON value on stdout, as UTF-8, and end with exit code 0.

- `{"skip": "<why>"}`, with that one key and a text, means that there was nothing to do. In a workflow the step is skipped, and so is every step that depends on it.
- Any other JSON is the answer.
- **To fail,** print the reason to stderr and end with another exit code. The caller gets `<name> failed:` and the last 400 characters of stderr. Output that is no JSON is a failure too.

**The sandbox:**

- A fresh one for each call, gone when the call returns.
- It holds the extension's folder, read-only, at `/extension`, where the program starts, and nothing of a space: no project, no wiki, no agent's files.
- The only variables are `HOME=/tmp` and `PATH`. The secrets come on stdin only.
- The network is that of the space: with the space's network off, the action has none.
- The programs are those of the image that agents get. Slack uses its `python3` with the standard library only; nothing is installed for an extension.

**The limits:**

| Limit | Value |
| --- | --- |
| Time | 60 seconds, counted from the start of the program. Then it is stopped. |
| Output | 1 MiB of stdout. Over it, the program is stopped. |
| At once | Two actions in the whole server. The others wait; none is refused. |
| The tool's wait to start | 60 seconds. Then the call fails and says that nothing was run. |
| A tool call in all | 170 seconds with Claude Code and Antigravity: their tool proxy gives up then ([`polvo_mcp.py`](../apps/server/src/runtime/acp/polvo_mcp.py)). 300 seconds with Crab: that is Sandcrab's own wait for a tool, and Polvo sets no other. |

- **Secrets are masked.** Each credential of four characters or more becomes `***` in every text, key and number of the answer, and in the error. Shorter ones are not masked.
- **An action is never repeated by itself,** because it may post or pay. An `action` step with `retry` is refused. A step that a restart cut off after its program started fails and says that it may already have had its effect. A turn in which an action ran is not tried again by a fallback model or by a step's `retry` (`NOT_TRIED_AGAIN` in [`types/protocol.rs`](../apps/server/src/types/protocol.rs)). The owner decides, with Retry.
- **So say what happened.** An error that reads "nothing was posted" or "the first two parts are posted" lets the owner or the agent decide. `post.py` does this for a long text that fails in the middle.

## `receive`

`receive` turns one request of the service into one event, or into nothing. It is the only code that knows the service's own format. The path of a request has two parts.

**The webhook route** ([`http/webhooks.rs`](../apps/server/src/http/webhooks.rs)) checks and saves, and runs nothing:

- **The address** is `<public address>/webhooks/<token>`, by `POST`, with no login. The token is 256 random bits, made at the first step of the setup, or when the space connects. A change of the connection keeps it and removing the connection ends it. The settings page shows the address when Polvo was started with `--public-url`.
- **The signature is checked in the core** ([`extensions/signature.rs`](../apps/server/src/extensions/signature.rs)), with the credential that `webhook.secret` names. There are two schemes:

  | `signing` | What is signed | Where the signature is |
  | --- | --- | --- |
  | `slack-v0` | HMAC-SHA256 over `v0:<time>:<raw body>`. The time is at most five minutes old or ahead. | `x-slack-signature`, as `v0=<hex>`, and the time in `x-slack-request-timestamp`. |
  | `hmac-sha256` | HMAC-SHA256 over the raw body alone. | The header that `signature_header` names, as hex, with or without `sha256=` before it. |

  GitHub and Cal.com sign as `hmac-sha256` does. For GitHub:

  ```yaml
  webhook: { signing: hmac-sha256, signature_header: x-hub-signature-256, secret: webhook_secret }
  ```

  The manifest says where the signature is and nothing else. A service that signs in another way needs a new scheme in the core. Cal.com's header is `x-cal-signature-256`.
- **With `hmac-sha256` a request never gets too old,** because the service signs no time. Polvo knows a repeat by its signature and by the `id` of its event, each for two days at least. After that, someone who has a copy of a signed request and the address can send it again, and it starts the same work again. The same body is the same request, whatever its other headers say: when the service delivers it once more within that time, also because `receive` failed on it, Polvo answers `200` and does nothing. So GitHub's **Redeliver** does nothing for two days: only a new event does ([GitHub](github.md#when-nothing-comes)).
- **What the route refuses gets one answer,** `401` with the text `unauthorized`: an unknown token, an extension that cannot be read or has no `webhook`, a missing secret, a signature that is missing, sent twice or wrong, a wrong time, a body that is not UTF-8. The server's log tells the owner more in three cases: the extension cannot be read, the secret is not given, or the header of the signature did not come. The last is a webhook without a secret or a wrong `signature_header`; the line has the header's name and never a value.
- **Some requests are refused before the route,** with other answers. The check that every request to Polvo passes ([`http/security.rs`](../apps/server/src/http/security.rs), `check_request_source`) comes first, in this order, also for a request that is signed correctly:

  | Request | Answer |
  | --- | --- |
  | `Host` is not the public address, nor `127.0.0.1` or `localhost` with the server's port | `403` |
  | An `Origin` that is not Polvo's own. A service sends none. | `403` |
  | `token`, `key`, `api_key` or `auth` as a key in the query | `401` with a JSON body |

  After it: `405` for a method other than `POST`, and `413` for a body over 256 KiB, before the token and the signature are looked at. So a proxy that rewrites `Host` gets `403` for every delivery: it must pass `Host` on unchanged ([Set up Slack](slack.md#set-up-slack)).
- **A setup challenge** (Slack's `url_verification`) is echoed as plain text, after the check, also before the space is connected. Only its time is saved, for the page. `hmac-sha256` has no challenge: the first request with a right signature counts as the check. Before the space is connected, that one is answered with `200`, so that the service shows its own test as passed, and is not kept. The ones after it get `401` until the space is connected. When a first request has a wrong signature, that is noted too, once for each secret: the page then says that the secret does not match.
- **What is saved of a request:** the body, and these headers if they came: those of the signature (two with `slack-v0`, one with `hmac-sha256`), and `content-type`. Nothing else, since a proxy may add secrets of its own. The same signed request sent again is answered with `200` and not saved twice.
- **The answer is `200` with no body,** at once. If Polvo cannot save, it is `500`, so that the service sends again.
- **The body and the headers are erased** when `receive` has read them. An event that may start work is kept as `receive` answered it until its last run has ended. Its `id` stays for two days, to know a repeat.

**The program** ([`extensions/receive.rs`](../apps/server/src/extensions/receive.rs)) runs later, from what was saved: for each connection, one request after the other in the order they came. One worker does this for the whole server ([`workflows/events.rs`](../apps/server/src/workflows/events.rs), `dispatch`).

It gets `{ "headers": {…}, "body": "<the raw body>" }` on stdin. The header names are lowercase. Only the body is signed, and with `slack-v0` the time, so trust nothing else in the headers.

It must print `null` to drop the request, or one object:

| Key | Rules |
| --- | --- |
| `event` | `<id>.<name>` of this extension, declared in `events`. |
| `id` | The service's id of the event. A second event with the same `id` in the same connection is dropped. |
| `conversation` | What is one chat in Polvo: for Slack, a thread or a direct message. |
| `from` | The service's id of the sender, not a name. The allowlist holds these. |
| `text` | What the agent reads. May be empty. |
| `data` | Optional, any JSON, `null` without it. Polvo does not look inside. It reaches the actions of the run as `event.data`, and agents too: see the warning below. |
| `restricted` | Optional, `false` without it. `true`: only the allowlist may start work with this event. |

- `id`, `conversation` and `from` are trimmed, and each must be not empty, at most 256 characters, and without a control or an invisible character.
- `text` loses its control characters other than new lines and tabs.
- An unknown key, a key given twice, a list in place of the object, and an event that the manifest does not declare are refused.

**Choosing the four that no service names for you.** A chat service has a user, a thread and an event id. Others often do not:

- **`id`** must be the same when the service sends the same thing again, and different for everything else: a second event with a known `id` is dropped, and nothing shows it. Without an id of the service, make one from the signed body, such as the kind, the object's id and whatever tells two of the same kind apart. One booking with several seats can be "created" once for each person. Never use the time of the delivery.
- **`conversation`** is one chat with one history. Take the object that the events are about (an order, a booking, a pull request), so that what happens to it later lands in the same chat. Be careful with a value that a stranger types, such as an email address: whoever types another's address writes into their chat, and the agent there reads what was said before.
- **`from`** is who caused the event, as the service knows them. The service may not know: an address that someone typed into a form proves nothing. The signature shows that the service sent the request, not who that person is. Such a `from` still serves as a label and as a filter, but **Allow** for it lets in everyone who types the same. Say so in the event's `description`, which the owner reads on the page where they press **Allow**. The chat shows such a sender like any other, so where the agent must know, `receive` says so in `text`.
- **`restricted`** is `true` where the switch **Open to everyone** must not be enough: a private place, or a sender who could be the agent itself. It is `false` where strangers starting work is the point, as with a booking or an order: with `true`, only people already on the list could.

**Warning: agents read `data` too.** Every `agent_turn` step of the run that is not `chat: origin` gets the whole event as JSON in its prompt, `data` included, marked as from outside ([`workflows/agent_turn.rs`](../apps/server/src/workflows/agent_turn.rs), `about`). Only a `chat: origin` step gets the `text` alone. Every action that the workflow calls gets it as well, [also one of another extension](#an-action). So put nothing in `data` that an agent must not read or repeat: no reply token, no secret, no internal id that opens something.

**Its sandbox** has the extension's folder, read-only, and nothing else: no network, whatever the space's setting is, no credentials and no settings. It has 15 seconds, counted from the start of the program, and 64 KiB of output.

**At most two `receive` run at once in the whole server,** apart from the two actions, and never two of one connection: its events keep their order. So a slow `receive` delays the later events of its own connection, by up to 15 seconds and the start of a sandbox for each request. Two slow ones delay those of every space: only parse in it.

**When it fails** (an error, a refused answer, the time limit), the request is dropped, and the settings page shows the reason as the last error, in at most 400 characters. When it could not run at all, the request waits, with the later ones of its connection, and is tried again within a minute, or later when both places for a `receive` are taken then. That happens when the sandbox did not start, and also when the extension cannot be read: a broken manifest, a folder that is gone, or no `receive` in it.

**A dropped request leaves no trace on the page:** no last event, no error and no refused sender. The service shows the `200` it got. So a guide for an extension should say what `receive` drops, as [GitHub's](github.md#when-nothing-comes) does.

**When the service names the kind of event in a header,** tell the kinds apart by the keys of the signed body. [GitHub's `receive.py`](../extensions/github/receive.py) does, and makes the event's `id` from the body too.

**When an agent can write to the service,** what it writes may come back as an event and start the next answer. Drop it if the request says that it is the agent's, as Slack's does. If nothing says so, let your action put a mark into what it writes, and drop what has the mark. That does not cover what an agent writes in another way, such as with a command-line program of the service, so answer `restricted: true` too: then only the allowlist starts work. GitHub's does both.

[`receive.py`](../extensions/slack/receive.py) is 95 lines; [What is read of a message](slack.md#what-is-read-of-a-message) says what it makes of Slack's requests. Two of its lines come from the 64 KiB: it cuts the `text` at 60 KiB and leaves the rest for the other keys, since an answer over the limit fails and the event is lost. And it writes JSON as UTF-8 (`ensure_ascii=False`), because a `\u` escape takes six bytes of the limit for one character.

## Events and who may start work

An event starts nothing by itself. Three things decide. The first two are the owner's, on the settings page of the extension, and are kept in the database where no agent can change them. The third is constants in the code: no page, no key and no setting changes them.

**The allowlist** ([`storage/sqlite/event_rules.rs`](../apps/server/src/storage/sqlite/event_rules.rs), `may_start_work`). An event starts work only if:

- its `from` is on the allowlist of that extension in that space, or
- the owner opened the extension to everyone, and the event is not `restricted`.

The list starts empty and holds ids. It is asked when the event is read and again when each run starts. A sender who was refused shows on the page with **Allow**: the last 50, each with the first 200 characters of what they wrote. The refused event stays refused.

**The approval of a workflow by its exact bytes** ([`workflows/event_rules.rs`](../apps/server/src/workflows/event_rules.rs)). The owner turns a workflow of the space on for an event and picks the agent. Agents can write workflow files, so:

- The page shows the file and what its agents can reach, and sends back the SHA-256 of the bytes that the owner read. A file that changed in between is not approved.
- At each start the file is read once and its hash compared. When it differs, the event waits until the owner approves again or turns the workflow off.
- A file with an invisible character, or with a YAML code for one, is refused. So is one over 64 KiB.
- Several workflows may be on for one event. They run one after the other.

**The limits on outside work,** constants in [`workflows/events.rs`](../apps/server/src/workflows/events.rs) and [`delegation.rs`](../apps/server/src/delegation.rs) (`MAX_OUTSIDE_TURNS`):

| Limit | Value |
| --- | --- |
| In one conversation | One run at a time, in the order the events came. |
| In one space | Two runs of events at once. |
| Per extension in a space | 60 runs started within an hour. Over it, events are dropped, not kept, and the page says until when. [Polvo's own extension](#polvos-own-extension-and-schedules) has 60 for each of its events. |
| A repeat | Known by its `id` for two days. |

A workflow that changed or cannot run holds the later events of its conversation. The page says which one waits and why.

**What an outside chat can and cannot do.** The run belongs to the chat of the conversation: a step with `chat: origin` runs its turn there ([A run that an event starts](workflows/README.md#a-run-that-an-event-starts)). The event's text is a message with the role `outside`, with the service and the sender, also when the sender is on the allowlist.

- **It cannot** call `delegate_task`, `run_workflow`, `run_action`, `create_agent`, `open_workbench` or `remove_workbench`, also after the owner replies in it. The agent is not told of these tools, and a call is refused ([`runtime/tools.rs`](../apps/server/src/runtime/tools.rs), `in_outside_chats`). Its sandbox has no way to a workbench either. It also cannot propose a change to its `SOUL.md` or `agent.yaml`, or add, edit or remove a skill ([Turns that overlap](how-it-works.md#turns-that-overlap)), or install a program: its home is read-only ([The sandbox of an agent](how-it-works.md#the-sandbox-of-an-agent)).
- **So the answer to the service is never the agent's call.** It is an `action` step of the workflow that the owner approved, as in [`answer-in-slack.yaml`](../extensions/slack/workflows/answer-in-slack.yaml).
- **It can** do all else that its agent can: use its sandbox, its projects, the wiki and its memory. An agent that strangers can write to belongs in a space of its own.
- **The end of the run is silent:** no message and no turn. When it fails, the service hears nothing, and the reason is in Polvo.

## Workflows and skills

Polvo reads neither folder by itself. They are files to copy into a space.

- **`workflows/`** holds examples. The owner copies one into `workflows/` of a space and, for an event, turns it on. The one that `answer` of the [setup](#the-setup) names is added by the page, and turned on only when the owner approves it. A workflow names an action by its full name, `slack.post`. A whole file, for an event of [the shop](#a-whole-small-one) ([workflows](workflows/README.md)):

  ```yaml
  # extensions/shop/workflows/brief-an-order.yaml
  description: Look an order up and say what to do.
  steps:
    - id: order
      type: action
      with:
        action: shop.get-order      # no input: it reads the order of the event
    - id: brief
      type: agent_turn
      depends_on: [order]
      with:
        chat: origin
        task: Say in two lines what was ordered. A stranger wrote the note.
  ```
- **`skills/<name>/SKILL.md`** tells an agent how to use the service well. It does not reach the agents by itself: the owner adds it to a space as a skill, with the content of the file, and assigns it. Start the file with front matter that has a `name` and a `description`, which says when to use the skill ([The skill and the examples](slack.md#the-skill-and-the-examples)). Without it an agent still reads each action's `description`.

## Test without the service

From quick to whole:

1. **Run the program by hand.** It only reads stdin and prints, so this needs no Polvo:

   ```sh
   cd extensions/slack
   echo '{"input": {"text": " "}}' | python3 actions/post.py
   # {"skip": "there is no text to post"}
   printf '%s' '{"headers": {}, "body": "{\"type\": \"event_callback\", \"event_id\": \"Ev1\", \"team_id\": \"T1\", \"event\": {\"type\": \"app_mention\", \"user\": \"U1\", \"text\": \"hi\", \"ts\": \"1.2\", \"channel\": \"C1\"}}"}' | python3 receive.py
   # {"event": "slack.mention", "id": "Ev1", "conversation": "C1:1.2", "from": "U1", "text": "hi", "data": {"channel": "C1", "thread": "1.2"}, "restricted": true}
   ```

2. **A stand-in for the sandbox.** `POLVO_SANDBOX_COMMAND` names a program that runs in place of every sandbox of Polvo's own jobs, on the host, with no isolation. It gets `<guest folder>=<host folder>` for each folder, then `--` and what to run. The extension's folder is `/extension`. Save this one as a file and make it a program with `chmod +x`:

   ```sh
   #!/bin/sh
   while [ $# -gt 0 ] && [ "$1" != -- ]; do
     case "$1" in /extension=*) cd "${1#*=}" || exit 1 ;; esac
     shift
   done
   shift
   exec "$@"
   ```

3. **A stand-in for the service.** The action needs an address to call. Let the program read it from a variable with the real one as the default, as `post.py` does with `SLACK_API_URL` and GitHub's programs with `GITHUB_API_URL`, and set the variable for the server. This works only with the stand-in for the sandbox, which passes the server's variables on. A real sandbox gets none.
4. **In a local Polvo.** In Polvo's repository, build the web page once, or a fresh clone serves none. Start the server on a fresh data folder, then [install the extension](#install-it) there:

   ```sh
   npm ci && npm run build
   POLVO_SANDBOX_COMMAND=/path/to/stand-in.sh cargo run -p polvo -- \
     --runtime scripted --data-dir /tmp/polvo-try --public-url https://polvo.example.com
   ```

   The public address can be made up. It only makes the page show the webhook address; open the page at the local address and send the requests there too. No model account is needed to connect the extension, turn a workflow on and see a run. The second stage of a [setup](#the-setup) does need one.
5. **Send a signed request.** For the shop, save this as `body.json`:

   ```json
   {"type": "order.paid", "order": {"id": "1001", "email": "ana@example.com", "note": "leave it at the door"}}
   ```

   Sign and send it, with the secret that you gave the page as `SECRET`, and the token at the end of the webhook address as `TOKEN`:

   ```sh
   signature=$(openssl dgst -sha256 -hmac "$SECRET" -r body.json | cut -d' ' -f1)
   curl -i "http://127.0.0.1:4141/webhooks/$TOKEN" -H 'content-type: application/json' \
     -H "x-shop-signature-256: $signature" --data-binary @body.json
   ```

   The first time, nobody is allowed yet: the page shows the sender as refused. The refused event stays refused, so after **Allow**, change the order id in `body.json` and send it again. The same `id` gets `200` and does nothing.

   Without a browser the token is in the database: `sqlite3 /tmp/polvo-try/polvo.sqlite3 "select webhook_token from extension_connections where extension_id = 'shop'"`. `slack-v0` signs more than the body ([`receive`](#receive)).
6. **An action** runs through a workflow step, as in [the file above](#workflows-and-skills): send an event that starts it, and read the run's card in the chat.

In Polvo's repository, the server's tests do the same in code: [`tests/slack_extension.rs`](../apps/server/tests/slack_extension.rs), [`tests/slack_receive.rs`](../apps/server/tests/slack_receive.rs) and [`tests/github_receive.rs`](../apps/server/tests/github_receive.rs) run the programs with the limits, the masking and the checks of the answer, and [`e2e/extension-events.spec.ts`](../apps/web/e2e/extension-events.spec.ts) drives the page. [`fake_slack.rs`](../apps/server/tests/support/fake_slack.rs) and [`fake_github.rs`](../apps/server/tests/support/fake_github.rs) stand in for the two services.

None of these is a real sandbox. The one test that is, [`tests/live_extension_actions.rs`](../apps/server/tests/live_extension_actions.rs), needs Docker. GitHub runs it every night, not on a pull request ([the live tests](dev/local.md#verification)).

## Polvo's own extension and schedules

One more extension comes with Polvo: [`extensions/polvo/`](../extensions/polvo/extension.yaml). It is for the events that the server raises itself, and it is the one exception to the rules above. It is how they are stored, not how they are shown: the owner finds them on the page **Automations** in the left strip, and the list in Settings, Extensions leaves `polvo` out.

It raises `polvo.task-done` ([when, and when not](workflows/README.md#a-run-that-an-event-starts)) and an event for each schedule ([At a time](workflows/README.md#at-a-time)). Each of these events has its own limit of 60 runs an hour in a space, unlike those of another extension, which share one: no outsider sends them, so many tasks done at once use up only `polvo.task-done`'s, and a schedule that is due in that hour still starts.

- **Its manifest has only `api`, `title` and `events`** (`task-done`). No service sends these events, so it has no `webhook` and no `receive`. The loader allows events without the other two for the id `polvo` only (`read_manifest`).
- **Every space has it connected,** by a trigger in the database: open to everyone, with no secret and no webhook address. Connecting it, removing it and changing "open to everyone" answer `409 always_connected` ([`http/extensions.rs`](../apps/server/src/http/extensions.rs), `check_owners`).
- **The folder is Polvo's,** as `extensions/slack` is: a folder of your own named `polvo` is replaced at the next start.
- **Each schedule of a space is an event,** `polvo.schedule-<id>`, though no manifest declares it ([`types/schedules.rs`](../apps/server/src/types/schedules.rs)). A schedule is days of the week, one time and one time zone. The owner makes one on the page Automations, and turns a workflow on for it with the same review and approval as for any event ([At a time](workflows/README.md#at-a-time)). No agent tool makes one.
- **The server raises an event with `raise_event`** ([`workflows/events.rs`](../apps/server/src/workflows/events.rs)), which takes only events of `polvo` and none that is `restricted`. The event passes the same cleaning as one of `receive`, must fit in 64 KiB as JSON, and then goes the same way: the approval, one run at a time in a conversation, the limits. For `receive`, the 64 KiB are a limit on what it prints.
- **Three facts of the list of extensions** say what is special about `polvo`: `takes_webhooks` (the manifest has a `webhook`), `has_schedules` and `removable` (the id is, or is not, `polvo`). The list in Settings leaves out what `has_schedules`.

## Where the format bent

Every place where `api: 0` is shaped by Slack alone, or is known to be unfinished. This is the starting list for `api: 1`.

**Shaped by Slack**

1. **The name of the folder is in the code.** A renamed copy must change `action: slack.post` in its workflows, the event names in `receive.py` and the `"slack."` in `post.py` ([The folder is Polvo's](slack.md#the-folder-is-polvos)). A program is not told its own id.
2. **Two signing schemes.** `slack-v0` is Slack's alone: its headers, what is signed and the setup challenge. `hmac-sha256` fits every service that signs the raw body and sends the signature as hex. One that signs in another way, such as with a time of its own, needs a change of the core.
3. **Unsigned webhooks are not possible.** `events` needs `webhook`, except for `polvo`, and `webhook` needs a scheme and a secret. Whether to take a service that does not sign is open.
4. **`receive` sees only the headers of the signature and `content-type`.** A service that says the kind of event in a header cannot tell `receive`. GitHub does, and its three events can be told apart by the body.
5. **One request is one event.** `receive` answers one object or `null`. A service that sends several events in one request cannot be read.
6. **Every event needs a person and a conversation.** `from` and `conversation` must not be empty, and an event without a sender starts nothing. An event that no person sent, such as a booking, has to make both up.
7. **The answer to a request is fixed:** `200` with no body, or Slack's challenge. A service that wants something in the answer gets nothing.
8. **`restricted` is one bit,** made for Slack's kinds of channel.
9. **The optional credential is found, not declared.** Only the secret that `webhook` names may be missing. A field has no `optional`, and nothing checks that an action does not need that secret.
10. **Every action gets every credential.** The manifest does not say which action uses which.
11. **Limits with Slack's numbers.** A request body of 256 KiB ("an event of Slack is a few KiB") and two days of known ids ("Slack tries again for a day at most") are constants in the core.
12. **One connection per extension in a space,** so one Slack workspace per space: the key of a connection is the space and the extension.
13. **`receive` cannot look anything up.** It has no settings, no credentials and no network, so it does not know its own bot id, a user's name or the rest of a thread, beyond what the request says.
14. **Text only.** `receive` gives an event one `text`; the files of a message are not read. An action cannot send one either: its sandbox holds only the extension's folder.
15. **The stand-in for the service is a variable in the program** (`SLACK_API_URL`, `GITHUB_API_URL`), which works only where the sandbox is a stand-in too. And the tests of both are in the server's tests, not in their folders.

**The setup, shaped by Slack.** What GitHub's needed and did not find:

- **The second and third stage are about a person who writes a message and gets an answer.** Without `try` the page speaks of events and work instead of messages and answers. `try` can only wait for a sender who says "this is me", or for a run that is done, and a run that skipped is done as well. So GitHub has no `try`. While a workflow is on and nobody is allowed, the page of the extension says so and leads to the refused senders, for any extension that is not open to everyone.
- **No part can ask for something that is no field of the connection,** such as the name of a repository. So there is no link to the page where its webhook is made: the text says the way.
- **A secret that the owner makes up** has no button that makes one, and is not shown again when the service needs the same text in the next part.
- **A part has one `link`,** and a field one `prefix`. GitHub's tokens start with `github_pat_` or `ghp_`, so the field names neither and takes any text.
- **Only the secret of the webhook may be missing.** A space that wants GitHub's events and no action must give a token all the same.
- **The setup adds one workflow and no skill.** The skill is still copied by hand.
- **A setup without `answer` still offers "Agents should only post",** and answer nobody. For a service that only receives, that choice hides the part with the webhook address.

**In the plan, not in the code**

16. **`icon` and `page` are not keys.** The plan's folder lists both; the loader refuses them, and a test holds `page` to that. Nothing serves a file of an extension.
17. **`data: true` is not a key.** The plan gives an extension a folder of its own for each space; an action's sandbox mounts only the extension's folder, read-only.
18. **`input` is `null` when none is given,** not an empty object. `post.py` reads anything that is no object as empty.
19. **`results` holds the steps in `depends_on`,** not every step before it.
20. **An agent cannot propose an extension.** The plan says it can, as a proposal that the owner accepts. No such path exists.
21. **`skills/` is not read,** and of `workflows/` only the file that `setup` names. A skill does not reach the agents, and any other example is copied by hand.

**Unfinished**

22. **An action's `input` has no shape.** The `description` is all that an agent and the page learn of it.
23. **Fields are text or secret.** No other kind, no check of a value but the `prefix` on the page, and no setting that must be set.
24. **The limits are constants.** No key changes a time, a size or a count; `timeout` and `retry` are refused as unknown keys.
25. **Events of Polvo itself are an exception by id:** `events` without `webhook` is allowed for `polvo` only, and a schedule's event is declared by no manifest.
26. **Two `receive` at a time for the whole server, and one for each connection.** A slow one delays the later events of its connection, and two slow ones those of every space.
27. **An action is not told which call it is.** It gets no key of the call and no step id, so it cannot know a repeat: Retry after a text that was partly posted posts the start again.
28. **The service hears nothing of a run.** A failed run tells it nothing, and nobody can stop a run from the service.
29. **A message can show twice in its chat.** Another try of a `chat: origin` step, and a second workflow for the same event with the same agent, post the message in the chat again ([A run that an event starts](workflows/README.md#a-run-that-an-event-starts), "Known").
30. **`data` is not only for actions.** Every agent step outside the event's chat reads the whole event, and no key keeps a part of it for the actions alone.
31. **Never run for real.** A real sandbox, a real Slack and a live model in an outside chat are all untried ([Not checked with a real Slack](slack.md#not-checked-with-a-real-slack)).
