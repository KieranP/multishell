# How data moves

Diagrams of the paths daemon/overview.md and app-architecture.md describe in
words. The first six and the last four each show one part of the app; those
between follow one action or one decision to its end. Each `.d2` file in
`diagrams/` is the source; the `.svg` beside it is rendered from it. After
editing one, render it again with D2 0.11 or later:

    d2 --layout elk docs/develop/diagrams/<name>.d2 docs/develop/diagrams/<name>.svg

A source that starts with `shape: sequence-diagram` uses D2's own layout, so it
takes no `--layout`.

## Hosts and processes

Every host runs one daemon. On this machine it runs inside the app's process,
and the app reaches it over an in-memory duplex carrying the same frames as ssh.
A remote host's daemon outlives the ssh connection, which only relays to it.

![Hosts and processes](diagrams/hosts-and-processes.svg)

## Terminal bytes

The daemon's libghostty-vt is the truth; the app's is a copy fed from a snapshot
and then the raw stream. Keys are encoded in the app, which knows the terminal's
modes. design/terminals/output.md says what is queued where, and how much.

![Terminal bytes](diagrams/terminal-bytes.svg)

## Agent status

Hooks and OSC 7501 land on the agent's own host, so a remote agent's state is
right while no app is connected. The app draws the summaries it is sent and
tells the daemon only what it shows.

![Agent status](diagrams/agent-status.svg)

## Agent states

A stronger source is not overruled by a weaker one: while a program reports for
itself, the agent's hooks only keep its list of workers. A pane left Waiting
goes idle with its process too, and Clear Status clears any state.

![Agent states](diagrams/agent-states.svg)

## Git state

The app sends the whole watch order each time; the daemon watches, paces its
reads and sends back what changed.

![Git state](diagrams/git-state.svg)

## Requests only a window answers

`ui show`, `debug screenshot` and their kind reach the daemon on the helper's
socket and go on to the last app that offered to answer them.

![Window requests](diagrams/window-requests.svg)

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

On this machine the steps are the same, with the in-memory duplex in place of
ssh. With no app connected the host's daemon keeps the state, and the next app
to connect is sent it.

![An agent on a host asks for permission](diagrams/an-agent-asks-on-a-host.svg)

## Opening a file

A remote file takes the same path, only over ssh. A row on the Changes page
opens the All changes tab instead. A hidden tab asks only whether its file is
gone, and reads it once it is in front again.

![Opening a file](diagrams/opening-a-file.svg)

## Prompting Claude Code

The app leaves Return to the user, so a review note waits at the prompt. For an
agent on this machine the app writes the note itself. Claude's other hooks, such
as `PermissionRequest`, report their states the same way.

![Prompting Claude Code](diagrams/prompting-an-agent.svg)

## Starting a tab

The program starts at the pane's first layout, because it needs a size, or at
800 by 600 points where the pane is out of sight. A worktree's saved tabs start
when it is first selected, or when something opens a tab in it. When an agent
quits, the shell takes the pane.

![Starting a tab](diagrams/starting-a-tab.svg)

## Reattaching

The state file keeps each pane's id, which finds a session still running on
another host. This machine's daemon ends with the app, so its tabs start again
in the folder they were in.

![Reattaching](diagrams/reattaching.svg)

## Making a worktree

The sheet stays up with the step and its Cancel until git lists the worktree,
which has no row before then. The app reads `.multishell.json` again before each
hook, the add and the file lists, so an edit made meanwhile counts. After a
failed setup the first tab waits until the user dismisses the message.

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

A change is saved once 300 ms pass with no other, and quitting saves once more
before the app ends. The daemon that reads `.multishell.json` is the one on the
project's host. Whatever the file would run or put on the disk counts only once
the user trusts it.

![Saving and reading settings](diagrams/saved-state.svg)

## Files panel

The panel lists files only while Files or Changes shows, and repeats a search
only while Search shows.

![Files panel](diagrams/files-panel.svg)

## Helper commands

On another host the helper reaches that host's daemon, which passes the request
to the app over ssh. The helper gives up after 30 seconds, except on slow git
requests such as `worktrees add`.

![Helper commands](diagrams/helper-commands.svg)

## Pull requests and CI

The app runs `gh` and `circleci` on its own machine, wherever the project is,
and only while it is in front. It polls projects with a row in view, and reads
again when the project's host sees a push. A host that is away stops no read. A
failed read keeps the last answer, and the row's tooltip says how old it is.

![Pull requests and CI](diagrams/pull-requests-and-ci.svg)
