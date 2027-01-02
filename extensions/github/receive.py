"""receive: turns a webhook of GitHub into an event of this extension, or drops it.

It reads {"headers", "body"}. Polvo checked the signature of the body; the headers are not used.
GitHub names the kind of event in a header only, which is not signed, so the kind is read from the
keys of the body. It answers with null to drop the request, or with the event:

  id            Made from the signed body, so that a delivery sent again has the same one.
  conversation  <id of the repository>#<number>: one for each issue or pull request.
  from          The id of the account that GitHub names as the sender, such as 21031067. It can be
                a bot, or `ghost` (10137) for what nobody did.
  text          Who did what and where, then the comment. Strangers write comments, titles and the
                names of apps and teams: stranger_text.py cleans these. GitHub allows no such
                characters in the names of accounts and repositories.
  data          Where it was: `repository` (owner/name) and `number`, and the `commit` of a check.
  restricted    Always true: only the allowlist starts work. What an agent writes with `gh` comes
                back as an event, and nothing in the body tells it from a person's. With "Open
                to everyone" one answer would start the next.

A comment that github.comment posted is dropped: its last line is the marker of pull_request.py.
"""

import json
import re
import sys

from stranger_text import one_line, seen

# The rest is on GitHub. Even if JSON writes each character as six bytes, the answer stays under
# the 64 KiB that Polvo reads.
MAX_COMMENT_CHARS = 8_000
# The whole last line of a comment that github.comment posted: `marker` in pull_request.py.
MARKER = re.compile(r"<!-- polvo:github\.comment( [0-9a-f]+)? -->")


def check_finished(body):
    suite = body["check_suite"]
    # No pull request: a push to a branch without one, or a fork, whose commits are a stranger's.
    here = body["repository"]["id"]
    pulls = [
        pull
        for pull in suite["pull_requests"]
        if repository_of(pull["base"]) == here and repository_of(pull["head"]) == here
    ]
    if not pulls:
        return None
    number = pulls[0]["number"]
    app = one_line(suite["app"]["name"])
    text = (
        f"The checks of {app} finished on {place(body, 'pull request', number)}: "
        f"{suite['conclusion']}.\n"
        f"Sender: {body['sender']['login']}\n"
        f"Commit: {suite['head_sha']}\n"
        f"{body['repository']['html_url']}/pull/{number}"
    )
    # Checks that run again finish again, in the same suite.
    key = f"{suite['id']}:{suite['updated_at']}"
    found = event(body, "check-finished", key, number, text)
    found["data"]["commit"] = suite["head_sha"]
    return found


def repository_of(side):
    """The id of the repository of one side of a pull request, or None when it is gone."""
    return (side["repo"] or {}).get("id")


def review_requested(body):
    pull = body["pull_request"]
    reviewer = body.get("requested_reviewer") or body["requested_team"]
    asked = one_line(reviewer.get("login") or reviewer["name"])
    text = (
        f"{body['sender']['login']} asks {asked} to review "
        f"{place(body, 'pull request', pull['number'])}: {one_line(pull['title'])}\n"
        f"{pull['html_url']}"
    )
    # The same reviewer can be asked again later.
    key = f"{pull['id']}:{reviewer['id']}:{pull['updated_at']}"
    return event(body, "review-requested", key, pull["number"], text)


def commented(body):
    comment, issue = body["comment"], body["issue"]
    kind = "pull request" if issue.get("pull_request") else "issue"
    said = comment["body"] or ""
    # Only the last line: a person who quotes such a comment is still heard.
    if MARKER.fullmatch(said.rstrip().rpartition("\n")[2]):
        return None
    said = seen(said)
    if len(said) > MAX_COMMENT_CHARS:
        said = f"{said[:MAX_COMMENT_CHARS]}\n\n(The comment was longer. Polvo cut the rest.)"
    text = (
        f"{body['sender']['login']} commented on {place(body, kind, issue['number'])}:\n"
        f"{comment['html_url']}\n\n{said}"
    )
    return event(body, "comment", comment["id"], issue["number"], text)


def place(body, kind, number):
    return f"{kind} #{number} of {body['repository']['full_name']}"


def event(body, name, key, number, text):
    repository, sender = body["repository"], body["sender"]["id"]
    if type(sender) is not int:
        raise TypeError("the id of the sender is no number")
    return {
        "event": f"github.{name}",
        "id": f"{name}:{key}",
        "conversation": f"{repository['id']}#{number}",
        "from": str(sender),
        "text": text,
        "data": {"repository": repository["full_name"], "number": number},
        "restricted": True,
    }


def event_of(body):
    """The event, or None for every other kind and action, such as `ping`, which GitHub sends
    first. A comment on a line of code has no `issue`, and a review has another action."""
    action = body.get("action")
    if "check_suite" in body and action == "completed":
        return check_finished(body)
    if "pull_request" in body and action == "review_requested":
        return review_requested(body)
    if "comment" in body and "issue" in body and action == "created":
        return commented(body)
    return None


def answer_to(request):
    try:
        body = json.loads(request["body"])
    except ValueError:
        sys.exit("The body is not JSON. Set the content type of the webhook to application/json.")
    try:
        return event_of(body)
    except (KeyError, TypeError, AttributeError) as why:
        sys.exit(f"The body is not as GitHub describes it: {type(why).__name__} {why}")


answer = answer_to(json.load(sys.stdin.buffer))
# As UTF-8: a \u escape would take six bytes of the 64 KiB for one character.
sys.stdout.buffer.write(json.dumps(answer, ensure_ascii=False).encode(errors="replace"))
