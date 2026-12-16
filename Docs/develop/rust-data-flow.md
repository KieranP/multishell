# How data moves in the Rust app

Diagrams of the paths rust-daemon/overview.md and rust-app-architecture.md
describe in words. The first five each show one part of the app; the rest follow
one action from the press to what the user sees. Each `.d2` file in `diagrams/`
is the source; the `.svg` beside it is rendered from it. After editing one,
render it again with D2 0.11 or later:

    d2 --layout elk Docs/develop/diagrams/<name>.d2 Docs/develop/diagrams/<name>.svg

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

## Git state

The app sends the whole watch order each time; the daemon watches, paces its
reads and sends back what changed.

![Git state](diagrams/git-state.svg)

## Requests only a window answers

`ui show`, `debug screenshot` and their kind reach the daemon on the helper's
socket and go on to the last app that offered to answer them.

![Window requests](diagrams/window-requests.svg)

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
when it is first selected, or when something opens a tab in it. When an agent quits, the shell takes the pane.

![Starting a tab](diagrams/starting-a-tab.svg)

## Reattaching

The state file keeps each pane's id, which finds a session still running on
another host. This machine's daemon ends with the app, so its tabs start again
in the folder they were in.

![Reattaching](diagrams/reattaching.svg)

## Making a worktree

The app reads `.multishell.json` again before each hook, the add and the file
lists, so an edit made meanwhile counts. After a failed setup the first tab
waits until the user dismisses the message.

![Making a worktree](diagrams/making-a-worktree.svg)

## Saving and reading settings

Each change saves at once, and quitting saves once more before the app ends. The
daemon that reads `.multishell.json` is the one on the project's host. Whatever
the file would run or put on the disk counts only once the user trusts it.

![Saving and reading settings](diagrams/saved-state.svg)

## Files panel

The panel lists files only while Files or Changes shows, and repeats a search
only while Search shows. A search ends at 5,000 matches.

![Files panel](diagrams/files-panel.svg)

## Helper commands

On another host the helper reaches that host's daemon, which passes the request
to the app over ssh. The helper gives up after 30 seconds, except on slow git
requests such as `worktrees add`.

![Helper commands](diagrams/helper-commands.svg)

## Pull requests and CI

The daemon reads only while the app is in front. It polls projects with a row in
view, and reads again when it sees a push. A failed read keeps the last answer,
and the row's tooltip says how old it is.

![Pull requests and CI](diagrams/pull-requests-and-ci.svg)
