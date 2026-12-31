# How data moves

Diagrams of paths and decisions that cross several modules, or two machines, so
that no one file shows them. Each `.d2` file in `diagrams/` is the source; the
`.svg` beside it is rendered from it. After editing one, render it again with D2
0.11 or later:

    d2 --layout elk docs/develop/diagrams/<name>.d2 docs/develop/diagrams/<name>.svg

A source that starts with `shape: sequence-diagram` uses D2's own layout, so it
takes no `--layout`.

## Hosts and processes

![Hosts and processes](diagrams/hosts-and-processes.svg)

## Terminal bytes

design/terminals/output.md says what is queued where, and how much.

![Terminal bytes](diagrams/terminal-bytes.svg)

## Agent status

![Agent status](diagrams/agent-status.svg)

## Agent states

A stronger source is not overruled by a weaker one: while a program reports for
itself, the agent's hooks only keep its list of workers.

![Agent states](diagrams/agent-states.svg)

## Git state

![Git state](diagrams/git-state.svg)

## What a line on the helper's socket gets

helper.md says why a report is never answered, and why a request the app drops
is refused.

![What a line on the helper's socket gets](diagrams/window-requests.svg)

## Connecting to a host

Nothing is installed on a host by hand: the app copies its own build there over
the user's ssh and starts the daemon. A new build of the app is a new folder, so
the two always speak the same protocol.

![Connecting to a host](diagrams/connecting-to-a-host.svg)

## The life of a host's daemon

It outlives the app, so shells and agents go on without one, and it leaves
nothing running once they are done. No service starts it on boot, as a reboot
has already ended the shells it would hold.

![The life of a host's daemon](diagrams/life-of-a-hosts-daemon.svg)

## An agent on a host asks for permission

![An agent on a host asks for permission](diagrams/an-agent-asks-on-a-host.svg)

## What a file opens as

The file's host decides, so a remote file opens the same way.
design/files/file-tabs.md has the reasons. A link clicked in a pane has rules of
its own, in design/terminals/links.md, as whatever runs there wrote it.

![What a file opens as](diagrams/opening-a-file.svg)

## Sending to an agent

The pane is looked at twice, as an agent can leave while its host writes the
note. design/services/send-feedback.md has the rest.

![Sending to an agent](diagrams/sending-to-an-agent.svg)

## Starting a tab

The program starts at the pane's first layout, because it needs a size.

![Starting a tab](diagrams/starting-a-tab.svg)

## Reattaching

The state file keeps each pane's id, which finds a session still running on
another host. This machine's daemon ends with the app, so its tabs start again
in the folder they were in.

![Reattaching](diagrams/reattaching.svg)

## Making a worktree

The app reads `.multishell.json` again before each hook, the add and the file
lists, so an edit made meanwhile counts.

![Making a worktree](diagrams/making-a-worktree.svg)

## Removing a worktree

The branch goes last, so a post-delete hook can still push it.
design/worktrees/removing.md gives the reason for each step.

![Removing a worktree](diagrams/removing-a-worktree.svg)

## Whether a branch is merged

Git's own proof is taken first, then a merged pull request, then what git can
only infer. A failed read gives no verdict. design/merged-branch.md says how
each sign is read.

![Whether a branch is merged](diagrams/is-a-branch-merged.svg)

## Saving and reading settings

design/state-and-store.md says why a save waits, and
design/settings/values-and-trust.md what of a repository's file needs trust.

![Saving and reading settings](diagrams/saved-state.svg)

## When the Files panel reads again

A list is paced by what it costs, so files that keep changing never have two
reads at once. A new query stops the search under way, whose answer is of no use
by then.
design/files/panel.md and design/files/project-search.md have the figures.

![When the Files panel reads again](diagrams/files-panel.svg)

## Helper commands

![Helper commands](diagrams/helper-commands.svg)

## Pull requests and CI

services.md says why the tools run on the app's machine, and
design/services/reads.md how often.

![Pull requests and CI](diagrams/pull-requests-and-ci.svg)
