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

| On GitHub | Event | `from` | Conversation |
| --- | --- | --- | --- |
| All checks of one app finished on a commit of a pull request (`check_suite`, `completed`) | `github.check-finished` | The sender that GitHub names: a person, a bot, or `ghost` for what nobody did | The pull request |
| Someone asks a person or a team for a review (`pull_request`, `review_requested`) | `github.review-requested` | Who asks | The pull request |
| Someone comments on an issue or a pull request (`issue_comment`, `created`) | `github.comment` | Who wrote it, which can be a bot | The issue or the pull request |

- **`from` is the number of the account,** not its name, which can change. The text has the name near its start, so **Refused lately** shows both. `ghost` is `10137`.
- **A conversation is one number in one repository,** so a check, a request for a review and a comment on the same pull request go on in one chat.
- **Checks come once for each app,** such as GitHub Actions, and not for each job. The text says how they ended, not which job failed. Checks that run again are a new event.
- **Dropped:** checks without a pull request of this repository. Those are checks of a branch that has none, such as `main`, and of every pull request from a fork. When a commit belongs to several pull requests, the first one gets the event.
- **Not read:**
  - a pull request that is opened, or marked **ready for review**, without a request for a review: only the explicit request counts;
  - reviews, and comments on a line of code;
  - edits of a comment, and deleted ones.
- **The kind comes from the body.** GitHub names it in the header `x-github-event`, which is not signed. The keys of the signed body and its `action` tell the three apart.
- **The text** holds who did what, the address on GitHub, and the comment or the title of the pull request. A comment is cut at 8,000 characters. The description of a pull request is not in it.
- **The `data`** is `repository` (`owner/name`) and `number`.

## Who may start work

Only the accounts on the allowlist, which starts empty. Someone who is not on it shows under **Refused lately** after their first event, with **Allow**. Every event of GitHub is `restricted`, so **Open to everyone** changes nothing here.

**That is what stops a loop.** A comment that your agent writes with `gh` comes back as an event, and one answer could start the next. Nothing in the body says that an agent wrote it: an account made for an agent is a `User` like any other, and often a collaborator.

- **Give the agent an account of its own, and never allow it,** also when it shows under **Refused lately**.
- **If the agent uses your account,** Polvo cannot tell its comments from yours. Once you allow yourself, its comments start work too. Then turn no workflow on for `github.comment` whose agent may comment. Only the limit of 60 runs an hour ends such a loop.
- **Checks can go round as well:** an agent that pushes a fix makes the checks run again. With its account allowed, each end of them starts work.
- **If you allow a bot or `ghost`,** you allow everything that GitHub sends in its name.

The list decides who starts work, not whose words an agent reads: on a public repository, a stranger writes the title of a pull request and the comments around it. An agent that strangers can write to belongs in a space of its own.

The text of a request for a review names who is asked. Whether that is your agent, the workflow has to look.

## When nothing comes

Look at GitHub's list of recent deliveries, on the page of the webhook, and at the extension's page in Polvo:

| GitHub shows | Polvo's page shows | What happened |
| --- | --- | --- |
| No delivery | Nothing new | The webhook does not send this kind. Choose it in the webhook's settings. |
| `200` | Nothing new: no later **Last event**, no **Last error**, nobody under **Refused lately** | It was dropped: it is none of the three events, it is a check without a pull request of this repository, or Polvo knew it already. Compare the delivery's event and its `action` with [the table](#what-is-read). |
| `200` | The sender under **Refused lately** | They are not on the allowlist. |
| `200` | A new **Last error** | The body could not be read. The error says why, such as the wrong content type. |
| `401` | Maybe that the secret does not match | The secret differs or is missing, or the space is not connected. |
| `413` | Nothing new | The request is over 256 KiB. GitHub does not send it again by itself. |

- **The first `ping` shows as failed (`401`) when the space is not connected yet.** If its signature is right, Polvo still counts it as the check of the address. Nothing is lost: connect the space, and the next event comes through.
- **Redeliver does nothing for two days.** GitHub's button sends the same body again, and Polvo knows it by its signature for two days at least, also when reading it failed the first time. GitHub shows `200`, and no work starts. Make a new event instead: a new comment, a new request for a review, or checks that run again. A delivery that was answered with `401` was not kept, so **Redeliver** works for it once the cause is gone.

## Not checked with a real webhook

- Who the sender of a finished check is: for GitHub Actions, for other apps, and when `ghost` comes.
- Whether `pull_requests` is filled when the checks finish, also for a pull request that was opened after the push.
- Whether checks that run again keep their suite and change its `updated_at`. If the time stays, they count as a repeat.
- Whether people expect **ready for review** to start a review without a request.
- How large the bodies of the three events get.
