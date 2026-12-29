# Ticketing

How work on duster is tracked.
Lines marked *(defaulted)* are starting points the Maintainer may veto; the rest was stated by the Maintainer.

## Who Am I

Two sources must agree before any ticket is filed or filtered:

```sh
gh api user --jq .login     # the GitHub login that owns assigned issues and pull requests
git config user.name        # the author of local commits
```

The login is the identity for every `--assignee @me` and `--author @me` filter.
If `gh` is not logged in, or the login has no write access to `jpeakai/duster-cli`, stop and say so.

## Backlog

- **System:** GitHub issues on `jpeakai/duster-cli`.
- **Prefix:** `DSTR-`. Issue number 12 is written `DSTR-12` in branches, pull request titles, commits and conversation.
- **Title:** an imperative sentence with no prefix, such as `Retry failed uploads`. GitHub assigns the number, and the prefix is added wherever the issue is referred to.
- **Category:** exactly one label of `bug`, `enhancement` or `documentation` *(defaulted)*.
- **Other labels:** `dependencies` and `github_actions` belong to Dependabot. Add no new label without asking.
- **Assignee:** the current user, `@me` *(defaulted)*.

```sh
gh issue create --title "Retry failed uploads" --label enhancement --assignee @me --body "..."
```

The body states the problem, what done looks like, and anything already ruled out.

## Referring to tickets and PRs

- **Prefix, number and slug:** follow the number with a 3 to 6 word kebab-case description, such as `DSTR-12-retry-failed-uploads`.
- **One slug per piece of work:** reuse the branch name, else derive one from the issue title.
- **First mention in a conversation:** show the slug, then `DSTR-12` alone.
- **Every work in progress report, backlog list and cleanup plan:** show every slug again.
- **Pull requests** are named by their issue: `DSTR-12-retry-failed-uploads (PR #14)`.

## Deduplication

Search open and closed issues before filing:

```sh
gh issue list --state all --search "<keywords> in:title,body"
```

- **The older issue is canonical**, unless the newer one is clearly the better statement.
- **Record repeat demand** as a comment on the canonical issue, with what the duplicate adds.
- **Close the duplicate** with `gh issue close <n> --reason "not planned" --comment "Duplicate of #<canonical>"` and the `duplicate` label.
- **The canonical issue's body may be reworded** to absorb what a duplicate adds *(defaulted)*.

## Relationships

GitHub's own links carry the graph: sub-issues for parent and child, blocked-by for order.

```sh
gh issue create --parent 12 --blocked-by 13 --title "..."   # a new sub-issue
gh issue edit 14 --add-blocked-by 13                        # order two existing issues
```

- **Size rule:** [CONTRIBUTING.md](CONTRIBUTING.md#keep-each-pull-request-reviewable).
- **Oversized planned work** becomes a parent issue with sub-issues, each small enough for one pull request, ordered with blocked-by links.
- **Never close a parent** while a sub-issue is open.
- **Next piece of work:** the oldest open issue that is assigned to the current user and blocked by nothing open. Prefer one that unblocks others *(defaulted)*.

## Where the work happens

Always prefer the current working directory over worktrees, unless worktrees are explicitly requested.

| The Maintainer's request | Work happens |
|---|---|
| Says nothing about where | One issue at a time, in the current working directory |
| Says "one by one" or "one at a time" | One issue at a time, in the current working directory |
| Says "working dir" | In the current working directory |
| Says "worktrees" | In git worktrees, one per issue, beside the main checkout |

The Maintainer makes this choice; an Agent never picks worktrees on its own.

## Works In Progress

| Stage | Evidence |
|---|---|
| Backlog | Open issue, no branch |
| In progress | Branch `DSTR-<n>-<slug>` exists, no pull request or a draft one |
| In review | Pull request marked ready |
| Done | Pull request merged, issue closed |

- **Branch:** `DSTR-<n>-<slug>`, cut from an up-to-date `main`.
- **Pull request title:** `DSTR-<n>: <issue title>`.
- **Pull request body:** contains `Closes #<n>`, so the merge closes the issue.
- **Commits:** imperative subject; mention `DSTR-<n>` in the body when the commit serves one issue.
- **Gate:** `make check` passes locally before the pull request is marked ready.
- **Releases** are tags on `main` and follow [CONTRIBUTING.md](CONTRIBUTING.md#releasing), not this flow.

```sh
gh issue list --assignee @me --state open
gh pr list --author @me
git branch --list 'DSTR-*'
git worktree list
```

## Completed Work

Pull requests are squash merged *(defaulted)*.
`origin/main` is the source of truth for what is finished.

| Event | What follows |
|---|---|
| Pull request merged | The issue closes through `Closes #<n>`; GitHub deletes the remote branch itself; delete the local branch |
| Pull request closed unmerged | The issue stays open; keep the branch until the Maintainer decides |
| Issue closed without a pull request | Delete its branch only if it holds no commit missing from `origin/main` |

Cleanup commands, in order:

```sh
git fetch --prune origin
git switch main
git merge --ff-only origin/main
git branch -D DSTR-<n>-<slug>
```

The repository deletes a branch on merge, so a remote branch is deleted by hand only if it predates that setting.
Local branches whose pull request merged are always cleaned up.
`git branch -D` is allowed only for a squash-merged branch whose pull request holds every local commit.
Check with `gh pr view <pr> --json commits` against `git log origin/main..DSTR-<n>-<slug>`.
Never force a worktree removal.

Cleanup plan template:

```markdown
## Cleanup plan

1. Update `main`: `git fetch --prune origin`, `git switch main`, `git merge --ff-only origin/main`

### DSTR-12-retry-failed-uploads (PR #14, merged)

- Local branch: `git branch -D DSTR-12-retry-failed-uploads` (force: squash merged, PR #14 holds all 3 local commits)

Approve running exactly these commands?
```
