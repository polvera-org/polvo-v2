"""receive: turns a webhook of GitHub into an event of this extension, or drops it.

It reads {"headers", "body"}. Polvo checked the signature of the body. The header x-github-event
is not signed: it names the kind, and a body that does not fit that kind is an error.
It answers with null to drop the request, or with the event:

  id            Made from the signed body, so that a delivery sent again has the same one.
  conversation  <id of the repository>#<number>: one for each issue or pull request.
  from          The id of the account that GitHub names as the sender, such as 21031067. It can be
                a bot, or `ghost` (10137) for what nobody did.
  text          Who did what and where, then the comment. Strangers write comments and titles.
  data          Where it was: `repository` (owner/name) and `number`.
  restricted    False only if the body says that the sender is a collaborator.
"""

import json
import sys

# What GitHub calls the author of a comment or a pull request who belongs to the repository.
COLLABORATORS = ("OWNER", "MEMBER", "COLLABORATOR")
# The rest is on GitHub. Even if JSON writes each character as six bytes, the answer stays under
# the 64 KiB that Polvo reads.
MAX_COMMENT_CHARS = 8_000


def check_finished(body):
    suite = body["check_suite"]
    if body["action"] != "completed":
        return None
    # No pull request: a push to a branch without one, or a fork, whose commits are a stranger's.
    here = body["repository"]["id"]
    pulls = [
        pull
        for pull in suite["pull_requests"]
        if pull["base"]["repo"]["id"] == here and pull["head"]["repo"]["id"] == here
    ]
    if not pulls:
        return None
    number = pulls[0]["number"]
    text = (
        f"The checks of {suite['app']['name']} finished on {place(body, 'pull request', number)}: "
        f"{suite['conclusion']}.\n"
        f"Sender: {body['sender']['login']}\n"
        f"Commit: {suite['head_sha']}\n"
        f"{body['repository']['html_url']}/pull/{number}"
    )
    # Checks that run again finish again, in the same suite.
    key = f"{suite['id']}:{suite['updated_at']}"
    return event(body, "check-finished", key, number, text)


def review_requested(body):
    pull = body["pull_request"]
    if body["action"] != "review_requested":
        return None
    reviewer = body.get("requested_reviewer") or body["requested_team"]
    text = (
        f"{body['sender']['login']} asks {reviewer.get('login') or reviewer['name']} to review "
        f"{place(body, 'pull request', pull['number'])}: {pull['title']}\n"
        f"{pull['html_url']}"
    )
    # The same reviewer can be asked again later.
    key = f"{pull['id']}:{reviewer['id']}:{pull['updated_at']}"
    return event(body, "review-requested", key, pull["number"], text, written=pull)


def commented(body):
    comment, issue = body["comment"], body["issue"]
    if body["action"] != "created":
        return None
    kind = "pull request" if issue.get("pull_request") else "issue"
    said = comment["body"] or ""
    if len(said) > MAX_COMMENT_CHARS:
        said = f"{said[:MAX_COMMENT_CHARS]}\n\n(The comment was longer. Polvo cut the rest.)"
    text = (
        f"{body['sender']['login']} commented on {place(body, kind, issue['number'])}:\n"
        f"{comment['html_url']}\n\n{said}"
    )
    return event(body, "comment", comment["id"], issue["number"], text, written=comment)


def place(body, kind, number):
    return f"{kind} #{number} of {body['repository']['full_name']}"


def event(body, name, key, number, text, written=None):
    """The event. `written` is the comment or the pull request, which says what its author is to
    the repository. Of a sender who is not that author, the body says nothing."""
    sender, repository = body["sender"], body["repository"]
    is_collaborator = (
        written is not None
        and written["user"]["id"] == sender["id"]
        and written["author_association"] in COLLABORATORS
    )
    return {
        "event": f"github.{name}",
        "id": f"{name}:{key}",
        "conversation": f"{repository['id']}#{number}",
        "from": str(sender["id"]),
        "text": text,
        "data": {"repository": repository["full_name"], "number": number},
        "restricted": not is_collaborator,
    }


# By x-github-event. Every other kind is dropped, such as `ping`, which GitHub sends first.
KINDS = {
    "check_suite": check_finished,
    "pull_request": review_requested,
    "issue_comment": commented,
}


def answer_to(request):
    try:
        body = json.loads(request["body"])
    except ValueError:
        sys.exit("The body is not JSON. Set the content type of the webhook to application/json.")
    kind = request["headers"].get("x-github-event")
    if kind is None:
        sys.exit("The header x-github-event is missing.")
    if kind not in KINDS:
        return None
    try:
        return KINDS[kind](body)
    except (KeyError, TypeError, AttributeError) as why:
        sys.exit(f"The body does not fit the kind {kind}: {type(why).__name__} {why}")


answer = answer_to(json.load(sys.stdin.buffer))
# As UTF-8: a \u escape would take six bytes of the 64 KiB for one character.
sys.stdout.buffer.write(json.dumps(answer, ensure_ascii=False).encode(errors="replace"))
