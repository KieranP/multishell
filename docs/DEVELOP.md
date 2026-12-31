# Working on the code

New to the code? Read these four, in this order:

1. [build/building-locally.md](develop/build/building-locally.md): what to
   install, and `make run`.
2. [layout.md](develop/layout.md): the crates, and where code goes.
3. [app-architecture.md](develop/app-architecture.md): where the app keeps its
   state.
4. [build/verifying-a-change.md](develop/build/verifying-a-change.md): what a
   change must pass, and how to drive a debug build.

After that pull in the file for what you are changing; do not read them all.
[DESIGN.md](DESIGN.md) indexes what each feature does and why, which binds.

## How it is built

| Read                                                     | For                                                                 |
| -------------------------------------------------------- | ------------------------------------------------------------------- |
| [layout.md](develop/layout.md)                           | Which crate and module code goes in, what a view may call, style    |
| [app-architecture.md](develop/app-architecture.md)       | Where the app keeps its state and who may change it                 |
| [data-flow.md](develop/data-flow.md)                     | Diagrams of how data moves, and how to render them                  |
| [daemon/overview.md](develop/daemon/overview.md)         | What runs on a host, what crosses the wire, and why                 |
| [daemon/remote-hosts.md](develop/daemon/remote-hosts.md) | The daemon on another machine: ssh, its install, its life           |
| [daemon/other-builds.md](develop/daemon/other-builds.md) | Shells left running by the build before an update                   |
| [helper.md](develop/helper.md)                           | The `multishell` command, its socket, driving the app from a script |
| [services.md](develop/services.md)                       | Pull requests and CI: who runs `gh` and `circleci`, and when        |
| [starting-programs.md](develop/starting-programs.md)     | Sessions, groups, forks, ptys and exits                             |
| [how-the-work-runs.md](develop/how-the-work-runs.md)     | Slices, commits, agents, builds, and rules from incidents           |
| [macos-and-linux.md](develop/macos-and-linux.md)         | Where an OS branch goes, and checking Linux from a Mac              |
| [unsafe-code.md](develop/unsafe-code.md)                 | What an `unsafe` file keeps to, and the list of them                |
| [state-on-disk.md](develop/state-on-disk.md)             | Every file the app keeps, and how it is written                     |
| [dependencies.md](develop/dependencies.md)               | The libraries and why these, licences, the programs it runs         |

## Building and checking

| Read                                                                                   | For                                                             |
| -------------------------------------------------------------------------------------- | --------------------------------------------------------------- |
| [build/verifying-a-change.md](develop/build/verifying-a-change.md)                     | What every change must pass. Read before saying something works |
| [build/building-locally.md](develop/build/building-locally.md)                         | Requirements, the Makefile, bundles, installing                 |
| [build/helper-builds.md](develop/build/helper-builds.md)                               | The builds of `multishell` for remote hosts                     |
| [build/compiler-and-lint-strictness.md](develop/build/compiler-and-lint-strictness.md) | What the lints deny, and how to break one                       |
| [build/continuous-integration.md](develop/build/continuous-integration.md)             | What CI runs, its runners and its cache                         |
| [tests/conventions.md](develop/tests/conventions.md)                                   | How a test is written, and what it never touches                |
| [tests/running-side-by-side.md](develop/tests/running-side-by-side.md)                 | How `make test` runs the suites, and what makes a test slow     |
| [memory.md](develop/memory.md)                                                         | Measuring the footprint, and what misleads in it                |
| [measuring.md](develop/measuring.md)                                                   | Speed and memory of a build, or two side by side                |
| [measured-causes.md](develop/measured-causes.md)                                       | Why the figures are as they are, and what was tried             |
| [permissions.md](develop/permissions.md)                                               | What macOS asks on the app's behalf                             |

## Adding something

| Read                                                                                           | For                                                                               |
| ---------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| [adding/agents-hooks-and-services.md](develop/adding/agents-hooks-and-services.md)             | An agent, an editor, a service, a worktree stage, an agent's hooks                |
| [adding/interface.md](develop/adding/interface.md)                                             | A theme, a colour, a board card, a Debug Info tile, a shortcut, a dialog, an icon |
| [adding/state-settings-and-command-line.md](develop/adding/state-settings-and-command-line.md) | A command-line request, a saved field, a setting, runtime state                   |
| [adding/strings-and-languages.md](develop/adding/strings-and-languages.md)                     | A string, a translation, a highlighted language                                   |
| [adding/terminals-shells-and-frontends.md](develop/adding/terminals-shells-and-frontends.md)   | Another terminal engine, a shell, a command wrapper                               |

## Open work

[GitHub issues](https://github.com/KieranP/multishell/issues) hold reports and
queued features.

- **`bug` is for a defect**, with `severity: high`, `medium` or `low`, or `ci`
  where it fails the build or tests or blocks a release. A Perf, UI/UX, Code or
  Docs gap takes no `bug` label.
- **`unconfirmed` marks reasoning nobody has watched go either way.** Its issue
  names the step that would settle it.
- **Queued work is `enhancement` or `packaging`.**
- **Finishing work moves its note**: a decision, or a gap left rather than fixed
  with its reason, to the right file under `docs/design/` or `docs/develop/`.
