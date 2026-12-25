# Compatibility

Shell integration is injected into this app's terminals, and agent hooks are
written into the agent's own config on your click. An unsupported shell is still
a working terminal, and an agent without hooks still launches and resumes. Its
state dot stays still unless it reports its own state, as Claude Code and Codex
do.

## Platform

| Item         | macOS                           | Linux                             |
| ------------ | ------------------------------- | --------------------------------- |
| Version      | 26 Tahoe and newer              | glibc, X11 or Wayland, Vulkan     |
| Architecture | Apple silicon; no Intel         | x86_64 and arm64                  |
| Build tools  | Rust 1.96, Zig 0.17, Xcode 26   | Rust 1.96, Zig 0.17, clang, CMake |
| git          | 2.39 or newer                   | 2.39 or newer                     |
| Release      | Source only, no notarised build | Source only, no package           |
| Language     | English                         | English                           |

`make release` builds for the machine it runs on. On a Mac the binary is
single-architecture rather than universal, and the app has never been built on
an Intel one. Only Xcode 27 has been built with. On Linux it has been built and
run only on Debian 12 and arm64, and needs the glibc of the machine that built
it, or newer.

A project's host needs Linux on x86_64 or arm64, of any distribution, or macOS
on Apple silicon where the app is on a Mac too, and `ssh HOST` working there
without a prompt. Its git has the same floor.

git 2.39 is required, not advised: Rebase onto Base passes `--no-update-refs`,
and no git read keeps a fallback for an older version. The Command Line Tools
for macOS 26 ship a later git, so there an older one comes from a version
manager. Debian 12 ships 2.39.

### On macOS, not on Linux

- **A Markdown or SVG page in the window**, with find, pinch zoom and its place
  kept. On Linux the Rendered side has a button that opens the page in your
  browser, where find is the browser's. A later save shows at the next press.
- **An image tab for HEIC, AVIF, JPEG XL, ICNS, PSD, camera raws and the other
  images macOS reads**, their colour profiles too. On Linux it draws BMP, GIF,
  ICO, JPEG, PNG, TIFF and WebP.
- **Copied files pasting as their paths.** On Linux the text beside them pastes,
  as GPUI reads no file list there. Dropped files give their paths on both.
- **Every image of a copy.** Linux pastes one. An office suite's cells can paste
  as a picture under X11, and blank text hides an image under Wayland.
- **Secure keyboard entry at a password prompt**, which keeps other apps from
  reading it, and Ghostty's `toggle_secure_input`. Linux shows the lock cursor
  alone.
- **A menu bar.** On Linux a command is run by its key, from the quick
  switcher's Commands or with `multishell ui menu`, which lists them all.
- **Hiding the app**, and Ghostty's `toggle_visibility`.
- **A sound with each banner.** On Linux the desktop decides.
- **An alert when no app opens a web or mail link.** On Linux nothing says so.
- **Editors with no command of their own**, Xcode and Zed Preview, in the editor
  list.
- **The right-hand modifier keys told apart from the left**, for a program that
  asks. On Linux each reads as the left one.
- **Mouse buttons past forward**, four of them, for a program that tracks the
  mouse. On Linux they do nothing.
- **The system's double-click speed.** On Linux it is 500 ms, unless your
  Ghostty config sets `click-repeat-interval`.
- **A project on a Mac host, with nothing to add.** A Linux app needs
  `multishell-macos-aarch64`, built on a Mac, put beside it by hand.
- **From `multishell`:** `window size` keeping the window on its screen, `info`
  telling a minimized window from a covered one, and `debug mark` reaching
  Instruments.
- **In Debug Info:** wakeups, and the app's GPU and heap memory.

### On Linux, not on macOS

- **The selection clipboard.** Selecting text in a terminal copies it there, and
  a middle click or Ghostty's `paste_from_selection` pastes it. A Mac has no
  such clipboard, so a middle click pastes the ordinary one, and selecting
  copies only where `copy-on-select` says so.
- **x86_64.** The Mac build is for Apple silicon alone.

Keys differ as well, since Ctrl belongs to the shell on Linux: most add Shift or
Alt. Settings > Shortcuts lists them. GNOME keeps Ctrl+Alt+Left and
Ctrl+Alt+Right for its workspaces, so Focus Previous Group and Focus Next Group
need other keys there. The Dock badge needs a dock that draws launcher counts,
such as Dash to Dock or Plasma's.

## Shells

| Shell              | State dots | Click-to-move | Marks a typed agent |
| ------------------ | ---------- | ------------- | ------------------- |
| zsh                | Yes        | Yes           | Yes                 |
| bash 3.2 and newer | Yes        | Yes           | Yes                 |
| fish 4.1 and newer | Yes        | Yes           | Yes                 |
| nu                 | No         | No            | No                  |
| Others             | No         | No            | No                  |

fish writes its own prompt marks, which came in fish 4.0, and its click-to-move
came in 4.1. A fish `alias` is a function, so an agent typed through one is not
marked. nu is found and offered in the shell picker, and runs as a terminal, but
nothing is injected into it. Under nu, a dropped file whose name holds a single
quote is pasted as a line nu cannot read.

A project hook is an sh script, started from the project's shell so its startup
files set the environment: interactive and login for sh, bash, zsh, dash, ksh,
mksh and fish, interactive only for csh and tcsh, which skips `.login`. Their
functions and aliases do not reach the script, only what they export. The first
failing line stops it under every shell. A shell not in that list, nu for one,
reads no startup files, and the script runs in `/bin/sh` alone.

Your shell configuration continues to work, and no file of yours is written to.
Click-to-move puts the cursor where you click in the prompt, in terminals that
support it. A typed agent is one you ran yourself, marked from the command
rather than from its hooks. Any other shell reports only what you send it with
`multishell state`.

## Agents

| Agent            | Hooks | Waiting | Failed | Workers | `@` |
| ---------------- | ----- | ------- | ------ | ------- | --- |
| Claude Code      | Yes   | Yes     | Yes    | Yes     | Yes |
| Codex            | Yes   | Yes     | Yes    | Yes     | No  |
| Gemini CLI       | Yes   | Yes     | No     | Shells  | No  |
| Antigravity CLI  | Yes   | No      | Yes    | No      | No  |
| Copilot CLI      | Yes   | Yes     | No     | Yes     | No  |
| OpenCode         | Yes   | Yes     | Yes    | Yes     | No  |
| A custom command | No    | No      | No     | No      | No  |

Waiting is a dot for an agent stopped at a permission prompt or a question,
Workers the chip counting the subagents and background shells it has out, `@` a
dropped or pasted file arriving as `@path` rather than a quoted one.

- **Codex** runs no hook until you trust it once with `/hooks`, and says it
  failed through the terminal, not a hook.
- **Gemini CLI** has no subagent hooks, so its chip counts only the shells it
  backgrounded.
- **Antigravity CLI** runs no hook while it waits for you, so by its hooks its
  pane shows Working through a permission prompt, and its chip counts nothing.
  Its 1.5.3 binary can also report the wait to the terminal, which has not been
  seen working here.
- **OpenCode** 2 is given a plugin, and is the only one that reports your answer
  to a permission prompt, so its Waiting clears then rather than at the next
  tool call. One running in its background service, as it does unless started
  with `--standalone`, marks the worktree rather than the tab.

| Agent       | File                                      | Ours alone |
| ----------- | ----------------------------------------- | ---------- |
| Claude Code | `~/.claude/settings.json`                 | No         |
| Codex       | `~/.codex/hooks.json`                     | No         |
| Gemini CLI  | `~/.gemini/settings.json`                 | No         |
| Antigravity | `~/.gemini/config/hooks.json`             | No         |
| Copilot CLI | `~/.copilot/hooks/multishell.json`        | Yes        |
| OpenCode    | `~/.config/opencode/plugin/multishell.js` | Yes        |

A file of yours is merged into, with a `.before-multishell` copy kept the first
time and Remove taking out only our own entries; in Antigravity's, ours is the
set named `multishell`. Where your login shell sets `CLAUDE_CONFIG_DIR`, Claude
Code's file is `settings.json` in that folder; where it sets `GEMINI_CLI_HOME`,
Gemini CLI's is `.gemini/settings.json` under that folder. One holding comments
or a trailing comma, as Gemini's may, is refused rather than rewritten; add the
entries by hand. A file of ours alone is written whole and deleted again. Where
either holds hooks an older build wrote, Settings > Agents > Agent hooks offers
Update, which puts this build's in their place. Nothing rewrites them unasked.

An agent is listed once its executable is on the login shell's PATH, and a saved
tab resumes it, or runs the custom line again. Typing an agent at a supported
shell's prompt marks the pane with no hooks installed, from the command alone:
`codex` marks it, `npx codex` does not.

Any of the six can be the Rename agent for Auto Rename, run once with no tool
able to change the worktree. Gemini CLI and OpenCode take no effort flag, so
they run at their own default. A custom command has no one-shot form, so with it
as the project's agent Auto Rename is off until Settings > Agents names a Rename
agent.

## Pull requests and CI

| Service  | Tool       | Version         | Read where                             |
| -------- | ---------- | --------------- | -------------------------------------- |
| GitHub   | `gh`       | 2.97.0 or newer | A remote `gh` says is its own          |
| CircleCI | `circleci` | 1.0 or newer    | A checkout with `.circleci/config.yml` |
| Others   | None       | None            | Nowhere, the row shows no marks        |

Both tools are optional and never shipped. They are found on the login shell's
PATH and run with its environment, so `GH_TOKEN` or `CIRCLE_TOKEN` set there
reaches them; the app never reads or stores a token. A project on another host
is read with this machine's tools and logins, so the host needs neither. A
GitHub Enterprise host counts once `gh auth login` names it. An older `gh` is
still read, less a failed job's log. Reads run while the app is in front: one
call per project for the newest hundred pull requests, and one more for each
pushed worktree branch the hundred left out. The writes to a remote are the push
for Create Pull Request, which asks every time, a merge or auto-merge sent from
the pull request page's form, and Cancel Auto-Merge.

## Reporting from anything else

Every terminal carries `MULTISHELL_PANE_ID`, `MULTISHELL_TAB_ID`,
`MULTISHELL_WORKTREE_ID`, `MULTISHELL_WORKTREE_PATH`, `MULTISHELL_SOCKET` and
`MULTISHELL_APP_PID`, plus `MULTISHELL_PORT` where its worktree holds a port
block; `multishell help environment` lists them all. The helper sits at
`~/Library/Application Support/Multishell/bin/multishell`, or on Linux at
`$XDG_DATA_HOME/multishell/bin/multishell`, under `~/.local/share` where that is
unset. The states are `running`, `attention`, `done`, `error` and `idle`:

```sh
multishell state running --message "building"
```
