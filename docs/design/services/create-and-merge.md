# Create Pull Request and merging

A worktree's pull request, pushed and opened with Create Pull Request and merged
from its page through `gh`.

Pushing, merging and turning auto-merge off are the app's only writes to a
remote. The first two ask every time. The third takes back only a merge not yet
made, so it asks nothing.

## Create Pull Request

- **It works as GitHub Desktop's does**: push after asking, then open the host's
  new pull request page. The page opens from what was pushed even where the scan
  after the push fails.
- **It is busy while it counts the commits and asks the remote**, so a second
  click on a slow network asks nothing again.
- **A closed pull request stays shown, and Create Pull Request is offered**
  beside it: the host takes a new one from the same branch.
- **The question says which of three things the remote lacks**: the branch, some
  of its commits, or only this branch's tracking of one it already has by that
  name, which must not be called new.
- **What git could not say is an alert, never taken for none**: remotes it did
  not list, config it could not read for the push remote, or commits it did not
  count, push and open nothing.
- **The push sets the upstream**, which is how the next scan finds what was
  pushed. The exception is a push to a `pushRemote` or `remote.pushDefault`
  other than the remote the branch follows, a fork's triangular setup, as `-u`
  would turn its `git pull` to the fork.
- **The push remote is read from those two keys, not `%(push:remotename)`**,
  which falls back to the remote the branch follows: a branch cut from
  `upstream/main` would push to `upstream`, not to `origin`.
- **A remote's name goes to git after `--`**, in the push and the lookup alike.
  It comes from the repository's config, which a repository unpacked from an
  archive brings with it, and git would take a name such as
  `--upload-pack=<command>;` as an option and run the command.

## The merge form

- **Merge is not offered on GitHub's CLEAN alone.** Where the page holds a pull
  request back, for a required review or for checks not yet read, there is no
  Merge, though GitHub would let an admin past. A newer checks read outranks the
  list's CLEAN too. See [merge-path.md](merge-path.md).
- **Merge turns the page into a form**, not a dialog, and the form is the
  question asked every time.
- **The form opens on GitHub's own default**, `viewerDefaultMergeMethod`, with
  no setting per project. Each method's message is GitHub's own,
  `viewerMergeHeadlineText` and `viewerMergeBodyText`.
- **One `gh api graphql` call reads the options**, as no `gh pr` command prints
  GitHub's messages, and `gh api` still keeps the login. It names the host,
  owner and name from the pull request's page, as `gh api` fills `{owner}` and
  `{repo}` its own way, apart from `gh pr`, which honours `gh repo set-default`.
- **The form itself says when the repository's auto-merge is off or your role
  may not merge**, as the offer is made before the options are read. Only a read
  or triage role refuses; a role not answered is left for GitHub to judge.
- **The merge is `gh pr merge --match-head-commit`** with the listed head whose
  checks decided the offer, not the one the form's read found.
- **A form is dropped once its pull request no longer passes the offer's own
  rule.** That is judged as the list or the checks change, not on each read, or
  a dropped form would come back when its conditions held again.
- **Auto-merge is held to the head only as it is turned on.** GitHub keeps it on
  for a later push by anyone who may write, and merges that too. The form says
  so, as nothing can hold it.
- **Each value is joined to its flag**, so a subject starting with `-` is not
  read as one.
- **A merge gets two minutes, as a push does**: one killed after GitHub took it
  would leave nobody knowing.
- **After the host answers, the project's pull requests are read again**, after
  a refusal too, as one may have landed past its timeout or met a push.
- **The form then says the host took it, not that it merged**, as a merge queue
  only queues it, and holds until a list read begun afterwards answers. Done
  hides it sooner, the page offering nothing until then.
- **A merge with no answer is not called refused.** GitHub may have made it, so
  the alert and the form say it gave no answer, and nothing is offered again
  until the list is read.
- **A list that failed to read is said on the pull request page too**, as on the
  row's tooltip, since the page offers Merge from it.
- **The merge and the cancel name the pull request by its page**,
  `gh pr merge <url>`, so they act on the repository the options were read of,
  not on the number in whichever repository `gh repo set-default` names. A
  checkout onto another branch then neither ends them nor lends them to the new
  branch's pull request.
- **Cancel Auto-Merge stays off until a list read begun after `gh` returned
  answers**, not just until `gh` returns: a read begun before it would turn the
  button back on beside auto-merge still on.

## Reviewed and left as is

- **A pull request in a merge queue is offered Merge again after Done.**
  `gh pr list` names no queue entry in 2.103, and asking GitHub's GraphQL on
  every poll would cost a call per project each round. A second merge is refused
  by GitHub, and the form already says the host took it rather than that it
  merged.
- **A merge or a cancel reads the project's CI runs again with its pull
  requests.** A read of the pull requests alone would need its own re-read
  bookkeeping, for a write made a few times a day.
- **A form opened as Merge When Ready sends `--auto` if its checks pass before a
  read shows it.** `gh` then merges at once, its source says, where GitHub calls
  the pull request mergeable. So the form says the host took it to merge now or
  once its checks pass, rather than that auto-merge is on. A re-read of the
  checks before each send would cost a call on every confirm.
- **The options read names the host without a port.** Unproven whether `gh`
  keeps an Enterprise login under `host:port`; adding the port would break the
  usual case to guess at the rare one.
- **A sent merge and a cancel each wait for a later list answer their own way**,
  `PendingMerge`'s sent phase and `AutoMergeCancellation`. One ends a form with
  the writer's words, the other a disabled button, and auto-merge shown on ends
  the first early and off the second; one type would tie them.
- **Confirm and Cancel Auto-Merge each mark, call `gh`, say a refusal and read
  the list again in their own lines.** One marks a form's phase and ends in it,
  the other a cancel's token; a shared helper would take both as parameters for
  two callers.
- **`config_value` trimming git's answer, not taking its first line** (cleanup,
  2026-12-30): a remote's name may hold outer spaces or a line break, and the
  first line of it would name another remote to push to.
