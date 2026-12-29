# Contributing

Issues are open to anyone. Pull requests are not: GitHub lets only this
repository's collaborators open one here. That says nothing about your change.
Every line here was written by an AI under one person's direction, against
design notes that are binding, and reviewing outside work against those costs
more than writing it.

## What to send instead

Open an issue. A bug report that names the version, the shell and the steps is
worth more than a patch, and the same goes for a feature: say what you are
trying to do and what gets in the way. [SECURITY.md](SECURITY.md) covers a
vulnerability, which goes privately rather than into an issue.

If you want the change in your own hands, the licence is the GNU AGPL v3: fork
it, and keep the source of what you distribute open under the same terms.

## For collaborators

Start with [docs/DEVELOP.md](docs/DEVELOP.md), which names what to read first
and indexes the build, the tests and the code. [AGENTS.md](AGENTS.md) has the
coding rules, and [docs/DESIGN.md](docs/DESIGN.md) indexes why things are the
way they are. A file under `docs/design/` is binding: if a change contradicts
one, the change says why and the file is updated with it.

```sh
make format  # rewrite the Rust to cargo fmt's style
make lint    # cargo fmt, clippy and shellcheck, where a warning fails
make test    # every suite
make build   # the app and the command line
```

All four have to pass, and `make app` and `make release` too for a change to the
bundle or the scripts that make it.
[docs/develop/build/verifying-a-change.md](docs/develop/build/verifying-a-change.md)
covers driving a debug build from the `multishell` command line, which reads
panes and takes screenshots without Apple events, and what that still leaves
unverified. Say what you checked rather than that it works.

Fixing a bug starts with a test that fails on the bug and passes on the fix.
[docs/develop/tests/conventions.md](docs/develop/tests/conventions.md) has the
conventions a new one follows, and [docs/develop/adding/](docs/develop/adding/)
lists what an addition needs beyond its code, per kind of addition. User-visible
strings go in the catalogue, `crates/multishell/locales/en/multishell.ftl`,
never into a view; see [docs/design/translation.md](docs/design/translation.md).

## The crates

Everything is under `crates/`, in one Cargo workspace. Each has a README saying
what it holds, what it leaves out and why.

| Crate                                                                 | What it is for                                                                                                                                        |
| --------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`multishell`](crates/multishell/README.md)                           | The app: every feature a person sees, a module each                                                                                                   |
| [`multishell-cli`](crates/multishell-cli/README.md)                   | The `multishell` command, which drives the app and reports what agents are doing. A remote host runs its daemon from it                               |
| [`multishell-daemon`](crates/multishell-daemon/README.md)             | What happens on the machine a worktree is on: shells and their sessions, worktrees, file watching, agent hooks, and the protocol the app speaks to it |
| [`multishell-services`](crates/multishell-services/README.md)         | Pull requests and CI: all that runs `gh` and `circleci`, always on the machine the app is on                                                          |
| [`multishell-core`](crates/multishell-core/README.md)                 | The saved workspace and settings, the store that loads and saves them, and the lists of agents, editors and shells                                    |
| [`multishell-git`](crates/multishell-git/README.md)                   | What is asked of git, and how its answers read                                                                                                        |
| [`multishell-subprocess`](crates/multishell-subprocess/README.md)     | Finds a program, runs it, stops it and says how it ended                                                                                              |
| [`multishell-ui`](crates/multishell-ui/README.md)                     | The controls the window is made of, such as buttons, menus, text fields and the icon picker, and what they are drawn with: the theme, sizes and icons |
| [`multishell-terminal`](crates/multishell-terminal/README.md)         | The window's terminal: the screen a session's output is parsed into, keys, links, fonts, the user's Ghostty settings and the painting of it all       |
| [`multishell-platform`](crates/multishell-platform/README.md)         | What the app asks of macOS or Linux where GPUI has no call for it, such as notifications and secure keyboard entry                                    |
| [`multishell-highlight`](crates/multishell-highlight/README.md)       | Syntax highlighting for file tabs, diffs and Markdown code blocks                                                                                     |
| [`multishell-webview`](crates/multishell-webview/README.md)           | Turns a Markdown or SVG file into a page, and shows it in a web view on macOS                                                                         |
| [`multishell-packaging`](crates/multishell-packaging/README.md)       | Collects the licences a build carries and tests the packaging scripts. Never ships                                                                    |
| [`multishell-test-support`](crates/multishell-test-support/README.md) | Scratch folders, shells and waits the test suites share. Never ships                                                                                  |

Two rules decide where code goes. `multishell-daemon` and what it uses link no
GPUI, since a remote host may have no display, and never `multishell-services`,
since only the app runs `gh` and `circleci`. `multishell-ui`,
`multishell-platform` and `multishell-subprocess` know no feature of the app, so
a feature passes them plain values.
[docs/develop/layout.md](docs/develop/layout.md) has the rest, down to which
module.
