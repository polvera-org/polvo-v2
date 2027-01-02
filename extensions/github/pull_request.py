"""github.read-pull-request and github.comment: what `read` and `comment` after the name do.

Both read of the call (docs/github.md has the same list):

  input.repository  Such as octocat/hello-world. Without it and `number`, in a run that an event of
  input.number      GitHub started, the pull request or issue of that event.

`read` answers with the pull request, whether it is of the token's own account, and how the jobs of
GitHub Actions on its last commit ended. A token with fine-grained rights cannot read the checks of
other apps: GitHub's Checks API takes none. Whoever opened the pull request wrote its title, text and
branch, and can name its workflows, jobs and steps. All of these come without characters that nobody
sees, which could hide words from the people who read them on GitHub.

  input.only_unreported_failure  True: skip, unless there is a failure to report. That is an open
                    pull request of the token's own account, with a failed job on its last commit,
                    and without a comment of `once_per_commit` for that commit.

`comment` posts a comment and answers {"ok": true, "url"}, or {"skip": <why>} without a text.

  input.text        What to post, as Markdown.
  input.result      Without `text`: the id of the step whose result is posted. Without both, the
                    result of the one step that this step depends on.
  input.once_per_commit  True: skip, if this account posted such a comment for the commit already.
                    The commit is that of the event, or else the last one of the pull request.

No comment notifies someone by an `@name`: the text can quote a stranger, such as in a line of a log.
One of `once_per_commit` begins with the commit of the event. Without one it names none: the text can be
about an older commit than the last one.

The last line of every comment is a marker that GitHub does not show. receive.py drops a comment
that has it, and it holds the commit of `once_per_commit`: nothing is stored anywhere else.
"""

import http.client
import json
import os
import re
import sys
import urllib.error
import urllib.request

# Only a test sets this, to a server of its own. A sandbox gets no variable of a space.
API = os.environ.get("GITHUB_API_URL", "https://api.github.com")
# GitHub takes 65,536 characters in a comment. The marker needs a few.
MAX_COMMENT_CHARS = 65_000
# A teammate reads the last 12,000 characters of a step's result, and the failed jobs come early in it.
MAX_ANSWER_CHARS = 12_000
MAX_DESCRIPTION_CHARS = 6_000
MAX_FAILED_JOBS = 20
MAX_NAME_CHARS = 100
# The HTML entities that GitHub shows as an `@`.
AT_ENTITY = re.compile(r"&#0*64(?!\d);?|&#x0*40(?![\da-f]);?|&commat;", re.I | re.A)
# An `@` that can name someone. After a letter or a digit it does not, as in `checkout@v4`, unless they
# end an entity without its semicolon: in HTML, `&#32@x` shows as ` @x`.
AT = re.compile(r"(?<![a-z0-9])@|(&#?[a-z0-9]+)@", re.I | re.A)
# What nobody sees, though Python calls it printable: variation selectors, fillers and the empty Braille
# pattern.
UNSEEN = re.compile(
    "[\u034f\u115f\u1160\u17b4\u17b5\u180b-\u180f\u2800\u3164\ufe00-\ufe0f\uffa0\U000e0100-\U000e01ef]"
)

FAILED = ("failure", "timed_out", "startup_failure")
PASSED = ("success", "neutral", "skipped")


def fail(why):
    print(why, file=sys.stderr)
    sys.exit(1)


def answer(value):
    # As UTF-8: the agent reads it as text. Half of a surrogate pair becomes a `?`.
    sys.stdout.buffer.write(json.dumps(value, ensure_ascii=False).encode(errors="replace"))
    sys.exit(0)


def skip(why):
    answer({"skip": why})


class GitHub:
    def __init__(self, token):
        # Before any request: such a token cannot be a header, and the error for that reads like
        # one of a request that went out.
        if not isinstance(token, str) or not (token.isascii() and token.isprintable()):
            fail("The token in the settings of GitHub has a character that no token has.")
        self.token = token

    def ask(self, path, comment=None):
        """GitHub's answer to a GET, or to a POST of `comment`."""
        posts = comment is not None
        request = urllib.request.Request(
            f"{API}{path}",
            data=json.dumps({"body": comment}).encode() if posts else None,
            headers={
                "Authorization": f"Bearer {self.token}",
                "Accept": "application/vnd.github+json",
                "X-GitHub-Api-Version": "2022-11-28",
                "Content-Type": "application/json",
                "User-Agent": "polvo",
            },
        )
        try:
            with urllib.request.urlopen(request, timeout=20) as response:
                return json.load(response)
        except urllib.error.HTTPError as err:
            fail(refusal(err))
        except urllib.error.URLError as err:
            fail(f"GitHub could not be reached ({err.reason}). Is the network of the space on?")
        except (OSError, http.client.HTTPException, ValueError):
            # The request went out: a timeout, a dropped connection, or half an answer.
            what = " The comment may be posted: look before you post it again." if posts else ""
            fail(f"GitHub did not answer, or not with JSON.{what}")

    def all(self, path, key=None):
        """Every item of a list, page after page."""
        page = 1
        while True:
            found = self.ask(f"{path}{'&' if '?' in path else '?'}per_page=100&page={page}")
            items = found[key] if key else found
            yield from items
            if len(items) < 100:
                return
            page += 1

    def me(self):
        return self.ask("/user")["id"]


def refusal(err):
    try:
        said = str(json.load(err)["message"])[:150]
    except (OSError, http.client.HTTPException, ValueError, KeyError, TypeError):
        said = "no reason"
    why = f"GitHub refused: HTTP {err.code}, {said}."
    if err.code == 401:
        why += " The token in the settings of GitHub is not valid, or it expired."
    elif err.code == 429 or "rate limit" in said:
        why += " Wait before the next call."
    elif err.code == 403:
        why += " The token needs Pull requests (read and write) and Actions (read) for it."
    elif err.code == 404:
        why += " It does not exist, or the token is not for this repository."
    return why


def place_of(given, event):
    """The repository and the number that the input names, or else those of the event."""
    repository, number = given.get("repository"), given.get("number")
    if repository is None and number is None:
        repository, number = event.get("repository"), event.get("number")
    if isinstance(number, str) and number.isdecimal():
        number = int(number)
    # It becomes a part of an address.
    named = isinstance(repository, str) and re.fullmatch(r"[\w-]+/(?!\.\.?$)[\w.-]+", repository, re.A)
    if not named or type(number) is not int or number < 1:
        fail("Which one? Pass `repository`, such as octocat/hello-world, and `number`.")
    return repository, number


def failures_and_state(github, repository, commit):
    """The failed jobs of GitHub Actions on a commit, and how all of them stand."""
    newest = {}
    # The newest come first. A workflow that ran again for the same reason replaces its old run, but
    # a run that was skipped checked nothing.
    for run in github.all(f"/repos/{repository}/actions/runs?head_sha={commit}", "workflow_runs"):
        why = (run["workflow_id"], run["event"])
        if why not in newest or newest[why]["conclusion"] == "skipped":
            newest[why] = run
    failed, ends = [], []
    for run in newest.values():
        ends.append(run["conclusion"])
        if run["conclusion"] in PASSED:
            continue
        # Also of a run that is not over: one of its jobs can have failed already.
        jobs = github.all(f"/repos/{repository}/actions/runs/{run['id']}/jobs", "jobs")
        bad = [job for job in jobs if job["conclusion"] in FAILED]
        for job in bad:
            steps = [name(step["name"]) for step in job.get("steps") or [] if step["conclusion"] in FAILED]
            failed.append(
                {
                    "check": f"{name(run['name'])} / {name(job['name'])}",
                    "step": steps[0] if steps else None,
                    "log": job["html_url"],
                }
            )
        if not bad and run["conclusion"] in FAILED:
            # Such as a workflow file that GitHub cannot read: it has no job.
            failed.append({"check": name(run["name"]), "step": None, "log": run["html_url"]})
    if failed:
        state = "failed"
    elif None in ends:
        state = "running"
    elif not ends:
        state = "none"
    else:
        state = "passed" if all(end in PASSED for end in ends) else "stopped"
    return failed, state


def seen(text):
    """What a stranger wrote, without characters that nobody sees. Its lines and tabs stay."""
    text = UNSEEN.sub("", text or "").replace("\r\n", "\n")
    return "".join(char if char.isprintable() or char in "\n\t" else " " for char in text)


def one_line(text):
    return " ".join(seen(text).split())


def name(text):
    line = one_line(text)
    return line if len(line) <= MAX_NAME_CHARS else f"{line[: MAX_NAME_CHARS - 1]}…"


def description(text, most):
    if len(text) <= most:
        return text
    return f"{text[:most]}\n\n(The description was longer. Polvo cut the rest.)"


def fit(pull):
    """Shortens the description of a long answer, and only then leaves out failed jobs."""
    text, most = pull["text"], MAX_DESCRIPTION_CHARS
    pull["text"] = description(text, most)
    # As Polvo writes it for the next step: without spaces.
    while len(json.dumps(pull, ensure_ascii=False, separators=(",", ":"))) > MAX_ANSWER_CHARS:
        if most:
            most //= 2
            pull["text"] = description(text, most)
        else:
            pull["checks"]["failed"].pop()
    return pull


def marker(commit=None):
    return f"<!-- polvo:github.comment{f' {commit}' if commit else ''} -->"


def is_reported(github, repository, number, commit, me):
    """Whether this account posted a comment of `once_per_commit` for the commit. Anyone can write
    the marker, so only the account's own comments count."""
    return any(
        comment["user"] and comment["user"]["id"] == me
        and (comment["body"] or "").rstrip().endswith(marker(commit))
        for comment in github.all(f"/repos/{repository}/issues/{number}/comments")
    )


def read(github, given, event):
    repository, number = place_of(given, event)
    pull = github.ask(f"/repos/{repository}/pulls/{number}")
    commit = pull["head"]["sha"]
    me = github.me()
    own = bool(pull["user"]) and pull["user"]["id"] == me
    only_failure = given.get("only_unreported_failure") is True
    if only_failure:
        if not own:
            skip("the pull request is not of the agent's own account")
        if pull["state"] != "open":
            skip("the pull request is closed")
        if event.get("commit", commit) != commit:
            skip("the pull request has a newer commit, with checks of its own")
    failed, state = failures_and_state(github, repository, commit)
    if only_failure:
        if not failed:
            skip("no job of GitHub Actions failed on the last commit")
        if is_reported(github, repository, number, commit, me):
            skip("this account commented on the failure of this commit already")
    found = fit(
        {
            "repository": repository,
            "number": number,
            "url": pull["html_url"],
            "title": one_line(pull["title"]),
            "text": seen(pull["body"]),
            "state": "merged" if pull.get("merged") else pull["state"],
            "draft": bool(pull.get("draft")),
            "author": pull["user"]["login"] if pull["user"] else "ghost",
            "own": own,
            "branch": name(pull["head"]["ref"]),
            "commit": commit,
            "checks": {
                "state": state,
                "failed": failed[:MAX_FAILED_JOBS],
                "failed_in_all": len(failed),
            },
        }
    )
    answer(found)


def text_of(given, results):
    """The text to post: what the caller gave, or else the result of a step."""
    text = given.get("text")
    if text is None:
        step = given.get("result")
        if step is not None:
            if not isinstance(step, str) or step not in results:
                fail("`result` must be the id of a step that this step depends on.")
            text = results[step]
        elif len(results) > 1:
            steps = ", ".join(sorted(results))
            fail(f"Which result to post? Name one step as `result` in the input: {steps}.")
        else:
            text = next(iter(results.values()), "")
    if not isinstance(text, str):
        fail("`text` must be text.")
    return text.strip()


def comment(github, given, event, results):
    text = text_of(given, results)
    if not text:
        skip("there is no text to post")
    # A character that nobody sees parts the `@` from the name, so GitHub finds no one to notify.
    text = AT.sub("\\1@\u200b", AT_ENTITY.sub("@", text))
    if len(text) > MAX_COMMENT_CHARS:
        fail(f"The text is over {MAX_COMMENT_CHARS:,} characters. Nothing was posted.")
    repository, number = place_of(given, event)
    commit = None
    if given.get("once_per_commit") is True:
        # Another pull request than that of the event has other commits.
        here = (repository, number) == (event.get("repository"), event.get("number"))
        of_event = here and event.get("commit")
        commit = of_event or github.ask(f"/repos/{repository}/pulls/{number}")["head"]["sha"]
        if is_reported(github, repository, number, commit, github.me()):
            skip("this account commented on this commit already")
        if of_event:
            # A push can come before the comment.
            text = f"About commit {commit[:7]}.\n\n{text}"
    path = f"/repos/{repository}/issues/{number}/comments"
    posted = github.ask(path, f"{text}\n\n{marker(commit)}")
    answer({"ok": True, "url": posted.get("html_url")})


def main():
    call = json.load(sys.stdin)
    # Anything but an object has none of the keys.
    given = call.get("input") if isinstance(call.get("input"), dict) else {}
    event = call.get("event") or {}
    # In the event of another extension these words mean other things.
    ours = event.get("event", "").startswith("github.")
    event = (event.get("data") if ours else None) or {}
    github = GitHub((call.get("credentials") or {}).get("token", ""))
    if sys.argv[1] == "read":
        read(github, given, event)
    else:
        comment(github, given, event, call.get("results") or {})


main()
