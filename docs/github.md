# GitHub

GitHub comes with Polvo as an extension ([`extensions/github`](../extensions/github); [the guide](extensions.md) says what an extension is). With it, a workflow can start when checks finish, when a review is wanted, or when someone comments. Agents and workflows can read a pull request and comment on it.

**The example may never start for what your agents push.** The workflow that the setup turns on, [a failed check, explained](#the-example-a-failed-check-explained), starts only when the sender of the finished check is allowed, and the agents' own account must not be. GitHub probably names that account after its push; a run with the real GitHub has to show it. Until then, when nothing starts, someone who is allowed runs the checks again on GitHub. Do not allow the agents' account instead: what it writes with `gh` would start work too.

**Never tried for real yet.** The tests use GitHub's own examples of a webhook and a stand-in for its API. What only the real one can show is under [Not checked with the real GitHub](#not-checked-with-the-real-github).

Polvo writes the folder `extensions/github` again at each start, as it does [with Slack's](slack.md#the-folder-is-polvos): a folder of your own with that name is replaced. A connection that a space has saved under the name `github` then belongs to this extension.

## Set up GitHub

You need a Polvo that GitHub can reach ([`--public-url`](install.md#run-on-a-vps)) and admin rights on the repository. In Polvo, open **Settings**, **Extensions**, **GitHub**. The page leads you through it:

1. **Make a token for the agents.** A link opens GitHub with the rights filled in.
2. **Make up a secret.** A long random text. Keep it until the next part is done: Polvo does not show it again.
3. **Add the webhook on GitHub,** with the address that the page shows now, the content type `application/json`, the same secret, and the single events **Check suites**, **Pull requests** and **Issue comments**. Several repositories can use the same address and secret.
4. **Choose the agent.** You pick an agent and approve the workflow [`explain-failed-checks`](#the-example-a-failed-check-explained).
5. **Say who may start work.** The setup ends on the page of GitHub, where nobody is allowed yet: see [Who may start work](#who-may-start-work).

**The first `ping` passes.** GitHub sends it as soon as the webhook exists. The token and the secret are in Polvo by then, so GitHub shows `200` at the first delivery, and the part on Polvo's page turns to done by itself. With another secret, GitHub shows `401` and the page says that the secret does not match: give it again, then press **Redeliver** at the `ping`. Until you press **Continue**, Polvo answers only the first signed request with `200`; a second webhook that you add before that shows `401` at its `ping`.

Without a public address, the page sets up the token alone: the actions work, and no event comes.

### The token

| Right on the repository | For |
| --- | --- |
| **Pull requests:** read and write | To read a pull request and its comments, and to comment |
| **Actions:** read | To see which job failed, with the link to its log |

- **Make it from the account that your agents use.** Polvo compares that account with the author of a pull request to know which ones are the agents' own.
- **Choose only the repositories that the agents work on.**
- **To comment on issues too,** add **Issues:** read and write.
- **Only the jobs of GitHub Actions are read.** GitHub takes no fine-grained token for the checks of other apps (its [Checks API](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens#fine-grained-personal-access-tokens-limitations)).
- **A repository of another person needs a classic token.** GitHub lets no fine-grained token work where its account is only a collaborator, or a guest of the organization. Either the repository moves to an organization that the agents' account is a member of, or you make a classic token: `public_repo` for public repositories, `repo` for private ones. A classic token reaches everything that its account can reach.
- **It expires** on the day that GitHub's form says. Then the actions fail with `401` and say so.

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
- **The text** holds who did what, the address on GitHub, and the comment or the title of the pull request. A comment is cut at 8,000 characters. The description of a pull request is not in it. What other people write in it, such as the comment, the title and the name of an app or a team, comes without characters that nobody sees on GitHub.
- **The `data`** is `repository` (`owner/name`) and `number`, and for a check the `commit`.

## The two actions

An agent calls them with `run_action`; a workflow runs them as `action` steps. Both take `repository` (`owner/name`) and `number`. Without the two, in a run that an event of GitHub started, they use those of the event.

**`github.read-pull-request`** answers with `title`, `text` (the description, cut at 6,000 characters), `url`, `state` (`open`, `closed` or `merged`), `draft`, `author`, `own` (it is of the token's account), `branch`, `commit` (the last one) and `checks`. Other people can write the title, the text and the names of the branch, the workflows, the jobs and the steps. All of it comes without characters that nobody sees on GitHub. The title is one line, and each of the names is one line of at most 100 characters. In `checks`:

- `state` is `failed` as soon as one job failed, also while others run. Else it is `running`, `passed`, `stopped` (cancelled, or waiting for a person) or `none`.
- `failed` has the first 20 failed jobs: `check` (workflow and job), `step` and `log`, the page of the job with its log. `failed_in_all` counts them all.
- A run that was skipped does not replace an older one of the same workflow, so a failure stays.
- The whole answer fits in the 12,000 characters that the next step reads: the description is cut further first, and failed jobs are left out last.
- With `only_unreported_failure: true` it skips unless there is a failure to report: the pull request is open and the account's own, a job failed on its last commit, the event was about that commit, and the account has not [reported it](#what-stops-a-loop) yet.

**`github.comment`** posts `text`, or without it the result of the step that `result` names, and answers with the `url`. Without a text it skips. With `once_per_commit: true` it skips when the account posted such a comment for this commit before, and the comment begins with the commit of the event. Without one in the event, as when an agent posts it from a chat, it counts for the last commit of the pull request and names none: the text can be about an older one.

**A comment notifies nobody by an `@name`,** because the text can quote a stranger, such as in a line of a log. Polvo puts a character that nobody sees behind each `@`, except after a letter or a digit, where GitHub sees no name. So `actions/checkout@v4`, `react@18.2.0` and links with them stay whole. `@types/node` has the character, also when you copy it, and a link with `/@types/` in it does not work.

When GitHub refuses, the error has its code and what to do. When no answer came to a comment, the error says that it may be posted. Nothing is tried again.

## The example: a failed check, explained

[`explain-failed-checks.yaml`](../extensions/github/workflows/explain-failed-checks.yaml) runs for `github.check-finished`:

1. `read` looks at the pull request and ends the run there, before an agent works, unless there is a failure to report.
2. The agent reads the logs and says what broke. It changes nothing.
3. `comment` posts that on the pull request.

**To read a log the agent needs `gh`,** signed in with a Git account of the space (Settings, Space). The token of the extension never reaches an agent. Without `gh` the comment can only name the job and its step.

**The first failure is reported, not each one.** GitHub sends an event for each workflow that ends. When a second one fails on the same commit, or the same one runs again, nothing more is posted.

[`skills/github/SKILL.md`](../extensions/github/skills/github/SKILL.md) tells an agent when to act and how to comment. It does not reach the agents by itself: add it to the space as a skill, and assign it.

## Who may start work

Only the accounts on the allowlist, which starts empty. Someone who is not on it shows under **Refused lately** after their first event, with **Allow**; while nobody is allowed, a notice at the top of the page leads there. Every event of GitHub is `restricted`, so **Open to everyone** changes nothing here.

- **Give the agent an account of its own, and never allow it,** also when it shows under **Refused lately**.
- **If you allow a bot or `ghost`,** you allow everything that GitHub sends in its name.
- **If you allow a person, you allow their apps too.** An app that someone authorized on GitHub can comment in their name, and that comment comes with their number.

**What the example needs from this.** It starts when the sender of a finished check is on the list, and it acts only on pull requests of the agents' account. So it may never start for their own pushes, as [the top of this page](#github) says; who the sender is then is [not checked](#not-checked-with-the-real-github).

The list decides who starts work, not whose words an agent reads: on a public repository, a stranger writes the title of a pull request and the comments around it. An agent that strangers can write to belongs in a space of its own.

The text of a request for a review names who is asked. Whether that is your agent, the workflow has to look.

## What stops a loop

What an agent does on GitHub comes back as an event. Three things keep that from starting the next answer:

| What comes back | What stops it |
| --- | --- |
| A comment of `github.comment` | It ends with a mark that GitHub does not show, `<!-- polvo:github.comment -->`. Polvo drops a comment whose whole last line is that mark, whoever wrote it |
| **A comment that the agent writes with `gh`** | **Only the allowlist.** It has no mark, and nothing in the event says that an agent wrote it |
| Checks that run after a push of the agent | The allowlist. And the example comments once for each commit at most, only when a job failed, and pushes nothing |

- **"Once for each commit" is read back from GitHub.** The mark of such a comment holds the commit, and only comments of the token's own account count. Polvo stores nothing. If you delete the comment, the next failure of that commit is reported again.
- **If the agent uses your account,** Polvo cannot tell what it writes with `gh` from what you write. Once you allow yourself, those comments start work too. Then turn no workflow on for `github.comment` whose agent may use `gh`. Only the limit of 60 runs an hour ends such a loop.
- **A workflow of your own that pushes a fix** can go round: the push starts the checks, and their end starts the workflow. The allowlist stops it only while the agent's account is not on it.

## When nothing comes

Look at GitHub's list of recent deliveries, on the page of the webhook, and at the extension's page in Polvo:

| GitHub shows | Polvo's page shows | What happened |
| --- | --- | --- |
| No delivery | Nothing new | The webhook does not send this kind. Choose it in the webhook's settings. |
| `200` | Nothing new: no later **Last event**, no **Last error**, nobody under **Refused lately** | It was dropped: it is none of the three events, it is a check without a pull request of this repository, `github.comment` wrote it, or Polvo knew it already. Compare the delivery's event and its `action` with [the table](#what-is-read). |
| `200` | The sender under **Refused lately** | They are not on the allowlist. |
| `200` | A new **Last error** | The body could not be read. The error says why, such as the wrong content type. |
| `401` | Maybe that the secret does not match | The secret differs or is missing, or the setup was not finished with **Continue**. For a webhook without a secret, the server's log says that the header `x-hub-signature-256` is missing. |
| `413` | Nothing new | The request is over 256 KiB. GitHub does not send it again by itself. |

- **The checks failed and no comment came:** look at **Refused lately** first. If the agents' account is there, do not allow it: someone who is allowed runs the checks again. Otherwise open the chat of the pull request in Polvo. The step that ended the run says why, such as that the pull request is not of the agent's own account.
- **Redeliver does nothing for two days.** GitHub's button sends the same body again, and Polvo knows it by its signature for two days at least, also when reading it failed the first time. GitHub shows `200`, and no work starts. Make a new event instead: a new comment, a new request for a review, or checks that run again. A delivery that was answered with `401` was not kept, so **Redeliver** works for it once the cause is gone.

## Not checked with the real GitHub

- Who the sender of a finished check is: for GitHub Actions after a push of the agents' account and after someone runs the checks again, for other apps, and when `ghost` comes.
- Who the sender of an automatic request for a review is, such as one by CODEOWNERS or to a team. If it is the author of the pull request, a stranger's is refused.
- Whether GitHub gives the comment back with its mark as the last line, in the webhook and in the list of comments.
- Whether the character behind an `@` keeps GitHub from notifying that person.
- Whether the two rights of the token are enough, also for a private repository, and whether GitHub's form takes them from the link.
- Whether the `ping` arrives and passes as the setup says.
- Whether an agent can read the log of a failed job with `gh`, and how good its explanation is.
- Whether `pull_requests` is filled when the checks finish, also for a pull request that was opened after the push.
- Whether checks that run again keep their suite and change its `updated_at`. If the time stays, they count as a repeat.
- Whether people expect **ready for review** to start a review without a request.
- How large the bodies of the three events get.
