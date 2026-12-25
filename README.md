<p align="center">
  <img src="resources/icon-256.png" width="128" alt="Multishell icon">
</p>

<h1 align="center">Multishell</h1>

<p align="center">
  A native terminal for macOS and Linux that runs coding agents across many git
  worktrees at once.
</p>

<p align="center">
  <a href="https://github.com/KieranP/multishell/actions/workflows/ci.yml"><img src="https://github.com/KieranP/multishell/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/macOS-26%2B-black?logo=apple" alt="macOS 26 or later">
  <img src="https://img.shields.io/badge/Linux-x86__64%20%7C%20arm64-black?logo=linux&logoColor=white" alt="Linux on x86_64 or arm64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue" alt="AGPL-3.0 license"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="CONFIG.md">Configuration</a> ·
  <a href="COMPAT.md">Compatibility</a> ·
  <a href="#contributing">Contributing</a>
</p>

<p align="center">
  <a href="screenshots/screenshot-light.png"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-dark.png">
    <img src="screenshots/small/screenshot-light.png" width="900" alt="Multishell with projects and worktrees in the sidebar, Claude Code split above a shell on the left, a second Claude Code on the right, pull request and CI marks on the worktree rows, and the Files panel's Changes page listing what the branch changed">
  </picture></a>
</p>

Five agents in five worktrees usually means five terminal windows and no idea
which one is waiting on you. Multishell puts every project and worktree in one
sidebar. Pick one and its tabs, splits and agents fill the window. Switch away
and they keep running, with a dot on each tab and row saying which agents are
working, waiting on you, or done.

<!-- prettier-ignore -->
> [!NOTE]
> There is no packaged or notarised release yet. Multishell builds from source
> in a few commands; see [Install](#install).

## Why Multishell

- **Agents run in a real terminal.** Each one is its own CLI in a pane read by
  Ghostty's terminal library, so its slash commands and keys work as they do
  anywhere else.
- **A worktree per task.** Each agent gets its own branch, checkout, ports and
  environment files, so two of them never share a checkout or bind the same
  port.
- **You see who needs you.** Dots on every tab and row, an Agents Dashboard, a
  Dock badge and notifications. ⌘P opens on the agents waiting on you, longest
  first.
- **Native and local.** Rust, drawn on the GPU with GPUI, not Electron. No
  account and no telemetry or tracking, and agents use your own logins.
- **Worktrees on another machine too.** A project can live on any host you reach
  with `ssh`, its terminals and agents running there and going on when the
  connection drops.

## Features

<table>
<tr>
<td width="45%" valign="middle">
<h3>Every worktree, and what its agents are doing</h3>
Each project has its own symbol and colour, with its worktrees and their tabs
under it. A dot says working, waiting on you, done or failed. Rows add the lines
changed, the branch's pull request and its latest CI run.
</td>
<td width="55%" align="center">
<a href="screenshots/screenshot-sidebar-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-sidebar-dark.png">
  <img src="screenshots/small/screenshot-sidebar-light.png" width="240" alt="The sidebar: three projects, their worktrees with state dots, line counts, pull request and CI marks, and the agent tabs of the selected worktree">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Terminals that keep running</h3>
Tabs, splits and side-by-side groups per worktree. Every terminal keeps running
while you look at another worktree, and a tab dragged to another worktree moves
without restarting.
</td>
<td width="55%" align="center">
<a href="screenshots/screenshot-panes-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-panes-dark.png">
  <img src="screenshots/small/screenshot-panes-light.png" width="320" alt="A tab group with Claude Code split above a shell">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>See what the branch changed</h3>
Modified counts from <code>HEAD</code>. Branch counts from where the branch left
its base, so an agent's commits stay listed. Every file shows the lines it
gained and lost.
</td>
<td width="55%" align="center">
<a href="screenshots/screenshot-git-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-git-dark.png">
  <img src="screenshots/small/screenshot-git-light.png" width="280" alt="The Files panel's Changes page under Branch, listing changed files with their line counts">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Review the diff beside the agents</h3>
A changed file opens as a tab beside the terminals, highlighted, unified or side
by side. Arrows step from one change to the next. An image opens too, its
committed copy beside the new one.
</td>
<td width="55%">
<a href="screenshots/screenshot-diff-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-diff-dark.png">
  <img src="screenshots/small/screenshot-diff-light.png" width="100%" alt="A file tab showing rate-limit.js side by side, the committed lines on the left and the new ones on the right, highlighted as JavaScript">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Send review comments to an agent</h3>
Comment on any lines of a diff from its gutter. Review in the Files panel gathers
every comment, and Send writes them to one file and mentions it in the prompt of
the agent you pick, leaving Return to you. A comment follows its lines through
later edits.
</td>
<td width="55%">
<a href="screenshots/screenshot-review-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-review-dark.png">
  <img src="screenshots/small/screenshot-review-light.png" width="100%" alt="A side-by-side diff of rate-limit.js with two comment cards under the lines they are on, each marked To send">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Every change in one scroll</h3>
All changes shows each file the branch touched as one list of diffs, in the
Changes list's order. Step, find and comment across files as in a file tab, and
collapse any file you have already read.
</td>
<td width="55%">
<a href="screenshots/screenshot-all-changes-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-all-changes-dark.png">
  <img src="screenshots/small/screenshot-all-changes-light.png" width="100%" alt="The All changes tab listing five files' diffs one under another: auth.js, token.js, orders.js, token.test.js and README.md">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Merge once the checks pass</h3>
A row's pull request or CI mark opens its page in the side panel: each step left
before the merge and what clears it, every check, and the failing job's log.
Merge from there with GitHub's own commit message, or turn on auto-merge while
required checks still run.
</td>
<td width="55%" align="center">
<a href="screenshots/screenshot-pr-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-pr-dark.png">
  <img src="screenshots/small/screenshot-pr-light.png" width="48%" alt="A pull request page as steps toward its merge: no conflicts, four of four required checks passed, review approved, and a Merge button">
</picture></a>
<a href="screenshots/screenshot-ci-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-ci-dark.png">
  <img src="screenshots/small/screenshot-ci-light.png" width="48%" alt="A CircleCI page for a failed run, with the failing test job's log excerpt">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Hand failures to an agent</h3>
Failing checks, unresolved review threads and failed CI jobs each get a box.
Send writes the ones you tick, with the end of each failure's log, to one file
and mentions it in the prompt of the agent you pick.
</td>
<td width="55%" align="center">
<a href="screenshots/screenshot-handoff-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-handoff-dark.png">
  <img src="screenshots/small/screenshot-handoff-light.png" width="240" alt="A pull request page with its failing test check and two unresolved review comments ticked, and Send to Claude Code at the foot">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Jump to whoever is waiting</h3>
The quick switcher lists the agents waiting on you first, longest wait at the
top, then those still working. Type to reach any worktree, tab or file, or start
with <code>&gt;</code> to run a menu command.
</td>
<td width="55%" align="center">
<a href="screenshots/screenshot-switcher-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-switcher-dark.png">
  <img src="screenshots/small/screenshot-switcher-light.png" width="100%" alt="The quick switcher on its Agents scope: two agents waiting on you, two working, one done, then those with nothing running">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Every agent on one board</h3>
The Agents Dashboard lays every agent out by state: waiting on you, working,
done or idle. Each card names its project and worktree, the lines it changed and
how long it has been in that state.
</td>
<td width="55%">
<a href="screenshots/screenshot-board-light.png"><picture>
  <source media="(prefers-color-scheme: dark)" srcset="screenshots/small/screenshot-board-dark.png">
  <img src="screenshots/small/screenshot-board-light.png" width="100%" alt="The Agents Dashboard: columns for waiting, working, done and idle, each card naming its project, worktree, lines changed and how long it has been in that state">
</picture></a>
</td>
</tr>
<tr>
<td width="45%" valign="middle">
<h3>Your keys, not ours</h3>
Settings > Shortcuts lists the menu commands beside their defaults. Click one and
press the keys you want; a clash with another command asks before it takes them.
</td>
<td width="55%" align="center">
<a href="screenshots/screenshot-shortcuts.png"><img src="screenshots/small/screenshot-shortcuts.png" width="100%" alt="Settings > Shortcuts on its Terminal page, Split Right changed from Command-D to Command-Backslash with a button to put it back"></a>
</td>
</tr>
</table>

### Agents

- **The agent you already use.** Claude Code, Codex, Gemini CLI, Antigravity
  CLI, Copilot CLI and OpenCode, each marked on its tab, or any command you
  name.
- **An Agents Dashboard** of every running agent, with a chip counting the
  subagents and background shells each has out.
- **A Dock badge** for the agents waiting on you, and **notifications** for tabs
  you are not looking at, toggled per state.
- **Your preferred agent** one shortcut away, with its flags set globally or per
  project.
- **Sessions resume.** Saved agent tabs pick up their session on the next
  launch.

### Worktrees

- **A branch and worktree in one step**, with a shell or agent already running
  in it. Bare clones work too.
- **Rows show ahead and behind**, and a badge once the branch has landed. Sort,
  filter and rename them.
- **`.env`, `node_modules` and the like** copied or symlinked into each new
  worktree.
- **Hooks before and after create and remove**, shared with your team in
  `.multishell.json`.
- **A block of ports per worktree**, in `MULTISHELL_PORT` and `{{port}}`, so dev
  servers in two worktrees never collide.
- **Merge from or rebase onto the base** from a worktree's menu, its remote
  fetched first. Nothing is stashed, and conflicts wait for you or go to an
  agent, which a setting can do on its own.
- **Named actions per project**, such as Start Server or Run Migrations, run
  from the header's play button, the quick switcher, their own keys or
  `multishell actions run`, each in a tab of its own. Share them in
  `.multishell.json`.
- **Auto Rename** asks an agent's CLI to name a worktree from its branch's
  changes. No API key, and the git branch keeps its name.
- **Removing a worktree moves it to the Trash**, or deletes it if you prefer.

### Remote hosts

- **A project on any machine you can `ssh` to**, with your own config, keys and
  agent, from the globe button at the top of the sidebar. The host needs only
  `git`: the first connect copies a small helper over.
- **Its worktrees, terminals, hooks and git run on that host**, whatever the app
  runs on. A host is Linux on x86_64 or arm64, or a Mac on Apple silicon when
  the app is on a Mac too.
- **A dropped connection loses nothing.** The shells go on and the panes pick
  their screens up again, and quitting the app leaves them running.

### Pull requests and CI

- **Read through your own machine's `gh` and `circleci`**, both optional, for a
  remote project too. A row's pull request or CI mark opens its full page in the
  side panel.
- **Create Pull Request** pushes the branch after asking, then opens GitHub's
  page for it.
- **Merge from the pull request page**, with GitHub's own commit message to edit
  first, or turn auto-merge on while required checks still run.
- **Send failures to an agent**: failing checks, review threads and failed CI
  jobs, from either page.
- **Settings > (a project) > Integrations** shows each tool's version and login,
  and turns either off per project.

### Terminals and files

- **Themes colour the whole window.** Multishell's light and dark, ten editor
  ports such as Dracula, Nord and Catppuccin, or your own in JSON.
- **Drop or paste files** onto a terminal as `@` mentions or quoted paths. A
  copied image is saved to a file and pasted the same way.
- **Click in the prompt** to move the cursor there.
- **Syntax highlighting follows embedded code**, such as a Svelte file's scripts
  and styles or a Markdown fence in the language it names.
- **Arrows in a file tab** step from one change to the next.
- **All changes** shows the whole diff as one tab.
- **Review comments** on a diff's lines go to an agent all at once.
- **Search the worktree's files** from the Files panel, by text or regular
  expression.
- **Markdown and SVG files rendered**, in their tab on a Mac and in your browser
  on Linux.
- **Show Hidden Files** off keeps what git ignores out of the Files panel.
- **Your shell rc files are never edited.**

### Keyboard

| macOS | Linux             | Action                                                         |
| ----- | ----------------- | -------------------------------------------------------------- |
| ⌘P    | Ctrl+Shift+P      | Go to any agent, worktree, tab, project or file, waiting first |
| ⇧⌘P   | Ctrl+Alt+Shift+P  | Run any menu command                                           |
| ⌘N    | Ctrl+Shift+N      | New worktree                                                   |
| ⌥⌘T   | Ctrl+Super+T      | New tab with your preferred agent                              |
| ⇧⌘T   | Ctrl+Alt+Shift+T  | New shell tab                                                  |
| ⌘D    | Ctrl+Shift+D      | Split right                                                    |
| ⇧⌘D   | Ctrl+Alt+D        | Split down                                                     |
| ⌘] ⌘[ | Ctrl+Super+] or [ | Next or previous pane in the tab                               |
| ⌥⌘G   | Ctrl+Alt+G        | Move the tab to a new group                                    |
| ⇧⌘A   | Ctrl+Alt+A        | Agents Dashboard                                               |
| ⌥⌘P   | Ctrl+Alt+P        | Filter the sidebar's projects                                  |
| ⌘F    | Ctrl+Shift+F      | Find in the pane or file                                       |
| ⇧⌘O   | Ctrl+Alt+O        | Open the worktree in your editor                               |

These are the defaults. Settings > Shortcuts changes a command's keys or removes
them, bar Find and the system's editing keys such as Undo and Copy, and
`multishell config global set shortcuts.split-right cmd+backslash` does the same
from a script.

### Scripting

The `multishell` command drives the app: projects, worktrees, tabs, panes,
review comments, settings and screenshots. Multishell's own terminals have it on
their `PATH`, and Settings > Agents > Agent hooks > Install CLI links it into
`/usr/local/bin`.

```sh
multishell tabs open WORKTREE_ID --agent claude --prompt "Plan the auth fix"
multishell panes wait PANE_ID --state done
multishell state running --message "building"   # set this tab's dot from any script
```

`multishell help` lists every command. View > Enable Debug Tools shows CPU,
memory and disk use in the sidebar, and Debug Info breaks them down by thread,
by kind of memory and by each `git`, `gh` or `circleci` run.

## Install

You need `git` 2.39 or newer, [Rust](https://rustup.rs) 1.96 or newer and Zig
0.17, which compiles Ghostty's terminal library. With
[mise](https://mise.jdx.dev), `mise install` in the checkout gets both.

### On a Mac

Apple silicon and macOS 26 Tahoe or later, with Xcode 26 or later, not only the
command line tools. Set the toolchain up once, and again after each Xcode
update. Skip `xcode-select` if Xcode is already the active developer directory.

```sh
brew install zig@0.17
sudo xcode-select -s /Applications/Xcode.app
sudo xcodebuild -license
sudo xcodebuild -runFirstLaunch
xcodebuild -downloadComponent MetalToolchain
```

Then clone, build and install into `/Applications`:

```sh
git clone https://github.com/KieranP/multishell.git
cd multishell
make signing-identity   # once per machine, so macOS keeps your permission grants across rebuilds
make install
```

### On Linux

x86_64 or arm64, under X11 or Wayland, with a Vulkan driver. Zig comes from
[ziglang.org](https://ziglang.org/download/). On Debian or Ubuntu the rest is:

```sh
sudo apt install git clang cmake pkg-config python3 libxkbcommon-dev \
  libxkbcommon-x11-dev libwayland-dev libvulkan-dev libx11-xcb-dev libxcb1-dev \
  libfontconfig-dev libfreetype-dev libzstd-dev libssl-dev
```

Then clone, build and install into `~/.local`, or elsewhere with
`make install PREFIX=/opt/multishell`:

```sh
git clone https://github.com/KieranP/multishell.git
cd multishell
make install
```

Multishell then has an entry in your desktop's application menu. Add a
repository with the folder button at the top of the sidebar, or ⌘O or
Ctrl+Shift+O.

<details>
<summary>Debug builds and remote hosts</summary>

- `make run` builds and opens a debug copy with its own state, so it can run
  beside the installed one.
- A remote host on Linux gets a helper built for it. `make install` builds one
  for x86_64 and one for arm64 where Rust has their targets, and says how to add
  a target it lacks.

The full build notes are in
[docs/develop/build/building-locally.md](docs/develop/build/building-locally.md).

</details>

### Agent hooks

zsh, bash and fish report their state with no setup, and Claude Code and Codex
report theirs to the terminal themselves. Hooks add the subagents and background
shells those two have out. The other agents report through their hooks, so their
dots stay still until you add them:

1. Open Settings > Agents > Agent hooks.
2. Click Add beside each agent. Multishell adds its entries to the agent's
   config, keeping a copy of the file the first time, or writes a file of its
   own. Remove takes out only what it added.
3. In Codex, trust the new hooks once with `/hooks`.

[COMPAT.md](COMPAT.md) lists every file Multishell touches and how far each
shell and agent goes.

## Status

- macOS 26 and later on Apple silicon, and Linux on x86_64 and arm64. Intel Macs
  are not supported.
- English only.

Every line of code was written by an AI (Claude), directed by a human who set
the requirements and reviewed the results in the running app. The design
decisions under `docs/design/` were argued out in that conversation; the
architecture, the trade-offs and what shipped were human calls.

## Contributing

Issues are open to anyone. Pull requests are from collaborators only, as
[CONTRIBUTING.md](CONTRIBUTING.md) explains. To work on the code, start with
[docs/DEVELOP.md](docs/DEVELOP.md). Report a vulnerability through
[SECURITY.md](SECURITY.md) instead of an issue.

## License

Copyright (C) 2026 Kieran Pilkington. GNU Affero General Public License v3.0;
see [LICENSE](LICENSE). Third party notices are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
