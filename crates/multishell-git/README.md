# multishell-git

What is asked of git, and how its answers read: worktrees, branches, merges,
status, changed files and text searches. It runs the `git` it is given and links
no git library.

## What it leaves out

It knows neither the daemon nor the protocol, though the protocol carries its
types. It never asks for the login shell's PATH and variables: the daemon does,
hands them over, and then names the git each call runs. It returns what git
said, and what a user reads of that is worded elsewhere.

## Main modules

- `git_run`: how every git is started, streamed and stopped, and the variables
  it has.
- `status` and `file_listing`: a worktree's changes and line counts, for the
  sidebar's badge and the Files panel.
- `committed_side`: what a file tab diffs its file against.
- `merges`: whether a branch has landed on the default branch.
- `branch_scan`, `branch_upstreams` and `branches`: every branch, where each is
  published, and deleting one.
- `executable`: git found on a search path, past Apple's shim.
- `worktree_list`: a project's worktrees. `worktree_records` tells whether that
  list has moved, and which record is a checkout's, without asking git.
- `text_search`: `git grep` for the Search page.
- `fetch` and `push`: the runs that wait on a network.
- `stopped_operation`: a merge or rebase left partway.
- `submodule_work`: whether removing a checkout would lose a submodule's work.
- `test_repository`: scratch repositories, behind the `test-support` feature.

## Read more

- [architecture.md](../../docs/design/architecture.md): why git is run and not
  linked.
- [merged-branch.md](../../docs/design/merged-branch.md): how "this branch
  landed" is decided.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
