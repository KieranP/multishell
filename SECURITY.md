# Security

## Reporting a vulnerability

Report privately through GitHub: the Security tab of
[KieranP/multishell](https://github.com/KieranP/multishell/security/advisories),
"Report a vulnerability". Please do not open a public issue for one.

Include what an attacker gets, the steps that got you there, and the build you
saw it on: the version string is in About Multishell, and it names the commit.
That is in the Multishell menu on a Mac, and in the quick switcher's Commands on
Linux.

There is no service to attack. Multishell runs on your own machine, and on the
hosts you name in it, which it reaches as you over your own `ssh`. This is one
person's project worked on in spare time, so a report is read when it is read;
there is no response time to hold me to and no bounty.

## What leaves your machine

Multishell has no account, no telemetry and no tracking. It reaches the network
in these ways:

- **`git`, `ssh`, `gh` and `circleci`**, run as you and with your own logins. It
  never reads or stores a token. `gh` and `circleci` run on this machine alone,
  for a project on another host too.
- **The images a Markdown file names.** A tab showing it rendered, or its page
  opened in the browser on Linux, has the app fetch them over HTTPS, from public
  addresses only and with no cookie or referrer.
- **Auto Rename, when you ask for it.** It runs the Rename agent's CLI on the
  worktree's machine with your own login, giving it the branch's name, commit
  subjects and up to 20,000 bytes of its diff.

What you run in a pane, an agent included, makes its own connections.

## What counts

The app spawns shells, reads and writes files in your repositories, runs hooks
from a project's `.multishell.json`, writes its hooks into an agent's own config
under your home folder when you install them, and listens on a unix socket for
state reports from agents and shells and for requests from the `multishell`
command line. The socket is in `~/Library/Application Support/Multishell/` on
macOS and `$XDG_DATA_HOME/multishell/` on Linux, `~/.local/share/multishell/`
where that is unset. On a host a project names, it copies a build of itself to
`~/.multishell-server/` and leaves a daemon running there, on a socket of the
same kind. What would interest me:

- Anything a cloned repository can make happen without a click. A hook from a
  `.multishell.json` someone else committed is meant to need the trust prompt
  first; see `docs/design/settings/values-and-trust.md`.
- Anything another user can do through the socket, a request that answers the
  trust prompt or drives another build's app, or a report that reaches somewhere
  it should not. See `docs/design/agents/command-line.md` and
  `docs/design/agents/reports-and-hooks.md`.
- A rendered Markdown or SVG page running a script, or reaching your machine or
  its network. See `docs/design/files/rendered-tabs.md`.
- Reading or writing outside the worktree from a branch name, a path or a theme
  file.
- A privilege escalation out of the one script that asks for administrator
  rights, through `pkexec` on Linux, which links the `multishell` CLI into
  `/usr/local/bin`.

Out of scope: a command you typed into a pane doing what you typed, a process
running as you driving the app through the socket, which can run a command in a
pane by design, and the absence of notarisation, which COMPAT.md already states.

## Supported versions

The latest commit on `main`. There is no release to patch yet.
