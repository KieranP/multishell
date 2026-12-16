# How data moves in the Rust app

Diagrams of the paths rust-daemon/overview.md and rust-app-architecture.md
describe in words. Each `.d2` file in `diagrams/` is the source; the `.svg`
beside it is rendered from it. After editing one, render it again with D2 0.11
or later:

    d2 --layout elk Docs/develop/diagrams/<name>.d2 Docs/develop/diagrams/<name>.svg

The two sequence diagrams use D2's own layout, so they take no `--layout`.

## Hosts and processes

Every host runs one daemon. On this machine it runs inside the app's process,
and the app reaches it over an in-memory duplex carrying the same frames as ssh.
A remote host's daemon outlives the ssh connection, which only relays to it.

![Hosts and processes](diagrams/hosts-and-processes.svg)

## Terminal bytes

The daemon's libghostty-vt is the truth; the app's is a copy fed from a snapshot
and then the raw stream. Keys are encoded in the app, which knows the terminal's
modes.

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
