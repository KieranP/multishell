# Matching a branch to its pull request and runs

A worktree's pull request and its newest CI run, matched to its branch by
upstream, and a merged pull request as proof the branch landed. A branch is
called **outgrown** where it holds commits of its own made after its pull
request merged.

## Which pull request and run are the branch's

- **They are matched by the branch's upstream**, its name on the remote and the
  owner and name the remote's URL gives, never by its local name. A local branch
  can track another name, and a fork's branch of the same name is someone
  else's. A run is matched the same way, by the `repository_url` CircleCI gives
  it. Where either side of a run names no repository, the branch name alone
  decides; a pull request then matches no branch.
- **A remote's push URL is asked once which repository it names today**, by
  `gh repo view <url>`. GitHub lists a renamed or moved repository's pull
  requests under its new name while the URL keeps the old (`zeit/next.js` heads
  `vercel/next.js`). A fork resolves to itself, so its parent's same-named
  branch stays someone else's.
- **A URL `gh` cannot resolve waits ten minutes before it is asked again**, as a
  GitLab mirror, an ssh host alias or a timeout does. A CI run matches the new
  name only once the pull request read has asked, as CircleCI's read asks
  nothing of GitHub.
- **The branch's upstream here is where it is published**: its own name on the
  remote its pushes go to, where that remote has it, else the branch it follows.
  One of another name, on a remote its pushes do not go to, is someone else's
  that it was cut from, and is no upstream. A fork's push remote then finds the
  fork's pull request, and a branch pushed without `-u` its own.
- **A remote branch of the same name that git does not track counts only if the
  local branch once held its tip**, as its reflog says. A new branch reusing the
  name of a merged one would otherwise take the old remote branch, left
  undeleted, with its pull request and runs. A branch with no reflog, or whose
  read fails, keeps its own name. Cost: a teammate's push to a branch this clone
  pushed without `-u` hides its pull request until the branch is pulled.
- **An upstream that is the trunk, on a branch that is not, is no upstream**, or
  a branch cut from `main` and still tracking it would take `main`'s pull
  request and runs. Nor is one on remote `.`, a local branch, as nothing was
  pushed.
- **A new worktree's branch started from another remote branch is made with
  `--no-track`**, as GitHub Desktop does, or it would take that branch's pull
  request and push into it. One started from the trunk tracks it, as git would.
- **A branch in the project's worktree folder that does track the one it was cut
  from has that upstream set aside**, known by its reflog's "Created from"
  entry. git logs the same entry for a branch a user made to follow a
  teammate's, so this is done nowhere else.
- **An open pull request wins over a newer closed one, then the newest.**
- **A remote a partial clone filters is still a remote**: git prints its fetch
  line with ` [blob:none]` after it.

## A merged pull request as proof

- **A merged pull request proves the branch landed only while its head is the
  branch's tip.** The merged badge then takes its word, and the removal dialog
  leads with deleting the branch.
- **A commit after the merge that is the branch's own makes it outgrown**, and
  git's own reads decide the merged badge. A commit is the branch's own where
  `git cherry <head> <tip>` lists it and no other remote or local branch holds
  it (`git rev-list --no-merges <tip> --not <head> --remotes --branches`, with
  an `--exclude` for the branch and for its own remote branch).
- **So an amend after the merge is outgrown, and bringing the branch up to date
  is not**: a host's Update branch rebase, or a sync from any branch, whether
  the trunk, another remote's trunk or a stacked base. Such a branch is still
  merged and is offered Open, as Create would push the deleted branch back.
- **A branch whose merged head this clone lacks counts as merged** until a fetch
  brings it. No trunk is asked, so a project with none resolved still finds a
  branch outgrown.
- **Only a pull request merged into the trunk is proof**: one merged into
  another branch, as a stacked one is, has not landed.
- **Removing a branch so proven deletes it with `-D`**, as after a squash merge
  `git branch -d` refuses it. Whether the branch is still at the pull request's
  head is read once its checkout is gone, so a commit made while the dialog was
  up keeps the branch.
- **A read that fails later leaves the proof standing**, as a merge cannot be
  undone.
- **Cost**: a worktree behind the head it was merged at falls back to git's
  reads too, which a fetch usually settles.
- **A merge without a pull request is git's to see**, through the merged badge's
  own reads.

## Reviewed and left as is

- **A shown pull request replaces the merged badge, closed ones too**, even
  where git proves the branch landed some other way.
- **Recent runs are keyed by branch name alone, before the repository check.** A
  CircleCI project lists only its own repository's runs, so two repositories
  never share one branch's key; the check only turns a fork's upstream away.
- **A branch whose reflog lost its creation entry keeps its upstream.** git gc
  expires reflog entries, by default after 90 days, and nothing else records
  what a branch was made from.
- **A branch pushed without `-u` to a remote other than `origin` has no
  upstream** where nothing names a push remote: git's own default is `origin`,
  and Create Pull Request asks about the remote's same-named branch as that.
- **The changes past a merged head are asked before the merge reads plan.**
  Answers are kept per head and tip, so a scan asks only where one moved, and
  `git cherry` runs only where `rev-list` found commits of the branch's own. A
  branch synced since its merge costs the `rev-list` alone.
- **A commit after the merge that another branch also holds is not the branch's
  own**, as one a stacked child or a follow-up branch holds: the rule that lets
  a sync from any branch count as merged cannot tell the two apart, and that
  work has a pull request of its own.
- **A rebase that changed a patch's context, or a squash before the merge, reads
  as outgrown.** Patch ids hash the context lines, as the merged badge's own
  patch proof does. Create then asks before it pushes, so the wrong answer costs
  a question declined. See "Asked both ways" for the rules weighed against it.
- **A trunk commit cherry-picked onto a branch after its merge reads as
  outgrown.** The copy's hash is on no other branch, and its patch is not the
  head's. Seeing it on the trunk means reading the patch of every trunk commit
  since the fork, which costs too much for each read. Create asks first.
- **A services read leaves a question a scan is asking to that ask.** Should a
  remote branch move during its few milliseconds of `rev-list`, the answer is a
  poll late; a re-read flag per question would cost more than that window.
- **Another branch made, moved or deleted, local or by a fetch in a terminal, is
  weighed at the next services read**, not at once: it moves no upstream of the
  row's, so schedules none, and a poll is at most two minutes off. The menu's
  Fetch schedules a read of its own.
- **A row that really is outgrown asks git again on each services read**, a
  `rev-list` and a `cherry`, each over the commits since the merged head: a few
  rows at most, every two minutes. Keying the answer on every ref's tip to skip
  that would cost more than it saves.
- **A checkout onto another branch shows no pull request until the next scan
  matches the new branch**, a quarter second and a scan in front, with Create
  offered meanwhile. Showing the old branch's would be worse; Create asks before
  it pushes.
- **A branch pushed from a single-branch or shallow clone has no upstream.**
  Such a clone fetches no ref for it, so git names none, and a branch nobody
  pushed looks the same; telling them apart would ask the remote on each scan.
- **A branch following its own name elsewhere than it pushes opens the page on
  the branch it follows when nothing is unpushed**, and asks to push to the push
  remote once something is. The scan calls a same-named followed branch the
  branch's own, so its commits are already where the page reads them.

### Asked both ways

- **When a merged pull request is outgrown.** Each other rule asked for gets a
  case wrong. The head in the tip's history misses an amend. The tip in the
  head's history calls a host's rebase outgrown. Patches against the head alone
  call a branch synced to the trunk outgrown. Patches against the head and the
  trunk miss other remotes' trunks and stacked bases, and need a resolved trunk.
  Kept: patches against the head, limited to commits no other branch, remote or
  local, holds. It fails only a rebase that changed a patch's context.
- **A commit another branch held, once that branch goes, is the branch's own.**
  A stacked child's going should leave its parent outgrown, and a synced-in
  branch's going should leave the branch merged, but git sees the same thing in
  both, a commit no branch holds but this one. Create asks before it pushes.
- **The pull request read and the row disagree on a remote whose URL names no
  repository**: the read counts any same-named pull request as listed, the row
  matches none. Both show the branch with no pull request, and tests rely on
  such a branch being asked alone where the list has none.
