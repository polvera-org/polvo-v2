# GitHub

GitHub comes with Polvo as an extension ([`extensions/github`](../extensions/github); [the guide](extensions.md) says what an extension is). With it, a workflow can start when checks finish, when a review is wanted, or when someone comments. It has no action yet: it only receives.

**Never tried for real yet.** The tests use GitHub's own examples of a webhook. What only a real one can show is under [Not checked with a real webhook](#not-checked-with-a-real-webhook).

## Set up the webhook

You need admin rights on the repository, and a Polvo that GitHub can reach ([`--public-url`](install.md#run-on-a-vps)).

1. Make up a long random secret. In Polvo, open **Settings**, **Extensions**, **GitHub**, and save it as the **Webhook secret**. The page then shows the webhook address. Do this first: GitHub sends a `ping` as soon as the webhook exists.
2. On GitHub, in the settings of the repository, add a webhook with that address and that secret.
3. Set **Content type** to `application/json`. GitHub's form may start with another one, which Polvo cannot read: the page then says so.
4. Choose the single events **Check suites**, **Pull requests** and **Issue comments**. Polvo drops every other kind, also the `ping`.

Several repositories can use the same address and secret.

## What is read

| On GitHub | Event | `from` | Conversation | Always by the allowlist (`restricted`) |
| --- | --- | --- | --- | --- |
| All checks of one app finished on a commit of a pull request (`check_suite`, `completed`) | `github.check-finished` | The sender that GitHub names: a person, a bot, or `ghost` for what nobody did | The pull request | Yes |
| Someone asks a person or a team for a review (`pull_request`, `review_requested`) | `github.review-requested` | Who asks | The pull request | Unless the sender wrote the pull request and is a collaborator |
| Someone comments on an issue or a pull request (`issue_comment`, `created`) | `github.comment` | Who wrote it, which can be a bot | The issue or the pull request | Unless the sender is a collaborator |

- **`from` is the number of the account,** not its name, which can change. The text has the name near its start, so **Refused lately** shows both. `ghost` is `10137`.
- **A conversation is one number in one repository,** so a check, a request for a review and a comment on the same pull request go on in one chat.
- **A collaborator** is an author whom GitHub calls `OWNER`, `MEMBER` or `COLLABORATOR` in `author_association`.
- **Checks come once for each app,** such as GitHub Actions, and not for each job. The text says how they ended, not which job failed. Checks that run again are a new event.
- **Dropped:** checks without a pull request of this repository. Those are checks of a branch that has none, such as `main`, and of every pull request from a fork. When a commit belongs to several pull requests, the first one gets the event.
- **Dropped too:** reviews, comments on a line of code, edits, and a pull request that is opened or marked ready without a request for a review.
- **The text** holds who did what, the address on GitHub, and the comment or the title of the pull request. A comment is cut at 8,000 characters. The description of a pull request is not in it.
- **The `data`** is `repository` (`owner/name`) and `number`.

## What the body does not say

`receive` has no network and no secret, so it knows only what GitHub wrote in the request.

- **Who a check belongs to.** The body does not say what its sender is to the repository, so a check always needs the allowlist. If you allow a bot or `ghost`, you allow every check that it sends.
- **Who asks for a review on someone else's pull request.** GitHub says only what the author is. Such a request needs the allowlist, also when a collaborator asks.
- **Whether a collaborator may write.** `MEMBER` is anyone in the organization that owns the repository, and a collaborator can have read access only.
- **Which account is your agent's.** A comment that it writes comes back as an event. Leave its account off the allowlist. With **Open to everyone** its comments start work if it is a collaborator, and one answer can start the next.
- **Whether the review is wanted of your agent.** The text names who is asked. The workflow has to look.

The list decides who starts work, not whose words an agent reads: on a public repository, a stranger writes the title of a pull request and the comments around it. An agent that strangers can write to belongs in a space of its own.

## When nothing comes

- **Redeliver does nothing for two days.** GitHub's button sends the same body again, and Polvo knows it by its signature for two days at least, also when reading it failed the first time. GitHub shows `200`, and no work starts. Make a new event instead: a new comment, a new request for a review, or checks that run again.
- **A request over 256 KiB** is refused with `413`. GitHub does not send it again by itself.

GitHub's list of recent deliveries, on the page of the webhook, shows what it sent and what Polvo answered.

## Not checked with a real webhook

- Who the sender of a finished check is: for GitHub Actions, for other apps, and when `ghost` comes.
- Whether `pull_requests` is filled when the checks finish, also for a pull request that was opened after the push.
- Whether checks that run again keep their suite and change its `updated_at`. If the time stays, they count as a repeat.
- Whether a member who hides their membership is `MEMBER` in the body. If not, their events need the allowlist.
- How large the bodies of the three events get.
