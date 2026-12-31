# Configuration

Every option Multishell has, in four sections:

1. [Global config](#global-config): for every project.
2. [Project config](#project-config): for one project, yours or shared with your
   team.
3. [Terminal config](#terminal-config): the terminal's, most of it from your
   Ghostty config file.
4. [Other config](#other-config): your own themes, and files other tools own.

## Global config

Set these in the Settings window, under All Projects. `multishell config global`
reads and changes the same settings from a terminal, by the key in the second
column:

```sh
multishell config global list
multishell config global get diffAlgorithm
multishell config global set diffAlgorithm patience
```

### General

| Setting           | Key                   | Default | Values                                                                         |
| ----------------- | --------------------- | ------- | ------------------------------------------------------------------------------ |
| Editor            | `preferredEditorID`   | none    | An installed editor, `custom`, or `none`, which opens files in the text editor |
| Editor command    | `customEditorCommand` | none    | For `custom`, such as `code-insiders {path}`                                   |
| Show hidden files | `showsIgnoredFiles`   | `true`  | Whether the Files panel lists what git ignores                                 |

### Appearance

| Setting       | Key            | Default           | Values                                            |
| ------------- | -------------- | ----------------- | ------------------------------------------------- |
| Theme         | `themeID`      | `multishell.dark` | A built-in theme, or [your own](#your-own-themes) |
| UI font       | `uiFontName`   | System            | Any installed font                                |
| UI size       | `uiFontSize`   | `13`              | 10 to 18                                          |
| Terminal font | `fontName`     | System monospace  | Any installed font                                |
| Terminal size | `fontSize`     | `13`              | 9 to 24                                           |
| File font     | `fileFontName` | System monospace  | Any installed font                                |
| File size     | `fileFontSize` | `12`              | 9 to 24                                           |

### Worktrees

| Setting                                    | Key                                  | Default                  | Values                                                  |
| ------------------------------------------ | ------------------------------------ | ------------------------ | ------------------------------------------------------- |
| Worktree path                              | `worktreeDefaults.worktreeDirectory` | `../{project}-worktrees` | Absolute, or from the repository. `~` works             |
| Branch prefix                              | `worktreeDefaults.branchPrefix`      | none                     | Goes before a new branch's name                         |
| Hook timeout                               | `hookTimeoutSeconds`                 | `60`                     | Seconds. 0 is no limit                                  |
| Starting port                              | `portBlockStart`                     | `3000`                   | 1024 to 65535                                           |
| Port block size                            | `portBlockSize`                      | `10`                     | Ports for each worktree, the first in `MULTISHELL_PORT` |
| Ask before removing a worktree             | `confirmsWorktreeRemoval`            | `true`                   | `true`, `false`                                         |
| Always delete the branch with its worktree | `deletesBranchWithWorktree`          | `false`                  | `true`, `false`                                         |
| Move a removed worktree to the Trash       | `trashesRemovedWorktrees`            | `true`                   | `true`, `false`                                         |
| Send conflicts to the agent                | `sendConflictsToPreferredAgent`      | `false`                  | `true`, `false`                                         |
| Git status indicator                       | `gitStatusIndicator`                 | `stagedAndUnstaged`      | `stagedAndUnstaged`, `stagedOnly`                       |
| Diff algorithm                             | `diffAlgorithm`                      | `histogram`              | `histogram`, `minimal`, `myers`, `patience`             |

### Terminal

| Setting                     | Key                     | Default     | Values                                       |
| --------------------------- | ----------------------- | ----------- | -------------------------------------------- |
| Default shell               | `defaultShell`          | Login shell | A shell's full path, or `custom`             |
| Path                        | `customShellPath`       | none        | For `custom`, such as `/opt/homebrew/bin/nu` |
| When a worktree is selected | `opensTerminalOnSelect` | `true`      | Whether it opens a terminal                  |
| When a worktree is created  | `opensTerminalOnCreate` | `true`      | Whether it opens a terminal                  |

### Agents

| Setting                     | Key                           | Default             | Values                                  |
| --------------------------- | ----------------------------- | ------------------- | --------------------------------------- |
| Preferred agent             | `preferredAgentID`            | none                | An agent, `custom` or `none`            |
| Agent command               | `customAgentCommand`          | none                | For `custom`, such as `my-agent --flag` |
| CLI flags                   | `agentFlags.claude` and so on | none                | Added each time that agent starts       |
| Auto-start on tab open      | `autoStartAgent`              | `false`             | `true`, `false`                         |
| Auto-start in new worktrees | `autoStartAgentOnCreate`      | `false`             | `true`, `false`                         |
| Rename agent                | `renameAgentID`               | The project's agent | The agent Auto Rename asks              |
| Rename model                | `renameModel`                 | The agent's default | A model that agent lists                |
| Rename effort               | `renameEffort`                | The agent's default | An effort that model takes              |

Settings > Agents > Agent hooks adds each agent's hooks and installs the
`multishell` command. [COMPAT.md](COMPAT.md) lists the files that changes.

### Notifications

| Setting        | Key                       | Default | Notifies when                                    |
| -------------- | ------------------------- | ------- | ------------------------------------------------ |
| Waiting on you | `notifications.attention` | `false` | An agent asks a question or for permission       |
| Failed         | `notifications.error`     | `false` | An agent's turn or a long shell command fails    |
| Done           | `notifications.done`      | `false` | An agent's turn or a long shell command finishes |

### Shortcuts

Settings > Shortcuts changes the menu commands' keys, less seven that are fixed:
Undo, Redo, Cut, Copy, Paste, Select All and Find. From a terminal the keys are
`shortcuts.split-right` and so on:

```sh
multishell config global set shortcuts.split-right cmd+backslash
multishell config global set shortcuts.split-right none
```

An empty value puts the default back.

### Set outside the Settings window

The app keeps these as you use its menus and panels. `multishell config global`
sets them too.

| Where                         | Key                         | Default        | Values                                                                                                     |
| ----------------------------- | --------------------------- | -------------- | ---------------------------------------------------------------------------------------------------------- |
| A project's sort menu         | `worktreeSortOrder`         | `alphabetical` | `alphabetical`, `createdNewestFirst`, `createdOldestFirst`, `committedNewestFirst`, `committedOldestFirst` |
| Show active at the top        | `showsActiveWorktreesFirst` | `false`        | `true`, `false`                                                                                            |
| A changed file's layout       | `fileTabLayout`             | `unified`      | `unified`, `split`                                                                                         |
| A Markdown or SVG file's view | `fileTabRendering`          | `source`       | `source`, `rendered`                                                                                       |
| The Files panel's page        | `filesPanelMode`            | `files`        | `files`, `search`, `git`, `pull-request`, `ci`, `review`                                                   |
| What Changes counts against   | `changeScope`               | `modified`     | `modified`, `branch`                                                                                       |

## Project config

A project's value wins over the one its repository ships, which wins over the
global one.

### Your own

Pick the project in the Settings window's list. Turn Override on beside a
setting to use your own value. From a terminal, `multishell projects list` gives
the id:

```sh
multishell config project PROJECT_ID list
multishell config project PROJECT_ID set branchPrefix me/
multishell config project PROJECT_ID set branchPrefix null
```

`null` goes back to the repository's or the global value.

| Setting                     | Key                             | Can be shared | Values                                                         |
| --------------------------- | ------------------------------- | ------------- | -------------------------------------------------------------- |
| Worktree path               | `worktreeDirectory`             | Yes           | As the global one                                              |
| Branch prefix               | `branchPrefix`                  | Yes           | Blank is no prefix                                             |
| Default branch              | `defaultBranch`                 | Yes           | Found from `origin/HEAD`, then `main` or `master`, where unset |
| Sort worktrees              | `worktreeSortOrder`             | Yes           | As the global one                                              |
| Show active at the top      | `showsActiveWorktreesFirst`     | Yes           | `true`, `false`                                                |
| Default shell               | `defaultShell`                  | No            | As the global one                                              |
| When a worktree is selected | `opensTerminalOnSelect`         | Yes           | `true`, `false`                                                |
| When a worktree is created  | `opensTerminalOnCreate`         | Yes           | `true`, `false`                                                |
| Preferred agent             | `preferredAgentID`              | No            | As the global one                                              |
| CLI flags                   | `agentFlags`                    | No            | Used in place of the global flags                              |
| Auto-start on tab open      | `autoStartAgent`                | Yes           | `true`, `false`                                                |
| Auto-start in new worktrees | `autoStartAgentOnCreate`        | Yes           | `true`, `false`                                                |
| Send conflicts to the agent | `sendConflictsToPreferredAgent` | No            | `true`, `false`                                                |
| Pre-create hook             | `preCreateHook`                 | Yes           | A script, run in the repository before `git worktree add`      |
| Post-create hook            | `postCreateHook`                | Yes           | A script, run in the new worktree                              |
| Pre-delete hook             | `preDeleteHook`                 | Yes           | A script, run in the worktree before it is removed             |
| Post-delete hook            | `postDeleteHook`                | Yes           | A script, run in the repository afterwards                     |
| Link into new worktrees     | `linkedPaths`                   | Yes           | One path a line, such as `node_modules`                        |
| Copy into new worktrees     | `copiedPaths`                   | Yes           | One path a line, such as `.env`                                |
| Actions                     | `actions`                       | Yes           | Named commands. Set on the Actions page only                   |
| Action keys                 | `actionShortcuts`               | No            | Set on the Actions page only                                   |
| Icon                        | `iconGlyph`                     | Yes           | A symbol's name                                                |
| Tint                        | `iconTint`                      | Yes           | 0 to 15, one of the theme's colours, or -1 for none            |
| Integrations                | `disabledIntegrations`          | No            | `github`, `circleci`, for those turned off                     |

### Shared with your team

`.multishell.json` at the repository's root gives everyone who adds the project
the same defaults. The Export button on the project's page writes it from the
settings in force, or write it by hand with the keys marked Yes above:

```json
{
  "branchPrefix": "feature/",
  "postCreateHook": "npm install",
  "copiedPaths": ".env\n.env.local",
  "linkedPaths": "node_modules",
  "autoStartAgent": true,
  "actions": [{ "name": "Start Server", "command": "npm run dev" }]
}
```

Each person is asked to trust the file before its worktree path, hooks, file
lists, actions or automatic starts of an agent or terminal are used, and again
when it changes. Its worktree path and file lists must stay inside the
repository, and one that leads out is dropped. A key of the wrong type is
skipped and the rest of the file still counts.

## Terminal config

### Set in the Settings window

| Setting       | Where                 | What it decides                                                                      |
| ------------- | --------------------- | ------------------------------------------------------------------------------------ |
| Terminal font | Settings > Appearance | The font. Leave it at System monospace to use `font-family` from your Ghostty config |
| Terminal size | Settings > Appearance | The text size                                                                        |
| Theme         | Settings > Appearance | The text, background, cursor, selection and search colours, and the first 16 colours |
| Default shell | Settings > Terminal   | The shell new terminals run                                                          |
| Shortcuts     | Settings > Shortcuts  | The app's keys, which win over a `keybind` on the same keys                          |

The font size keys in a pane change that pane only, until you reset it.

### The Ghostty config file

You do not need Ghostty installed. Multishell reads these files in this order,
and a later line wins:

1. `~/.config/ghostty/config`
2. `~/.config/ghostty/config.ghostty`
3. On a Mac, `~/Library/Application Support/com.mitchellh.ghostty/config`
4. On a Mac, `config.ghostty` in that same folder

`XDG_CONFIG_HOME` replaces `~/.config` where it is set. `config-file` lines are
followed. The files are read again each time you come back to the app, or when
you press a key bound to `reload_config`. Open panes change at once.

A line is `key = value`. An empty value puts back the default the tables below
give. Put the value in double quotes to keep spaces at its end. A count of
bytes, lines or milliseconds can be written `100_000_000`, `0x10`, `0o17` or
`0b11`. A line Multishell cannot read is skipped. `multishell debug log` names
one with a key from the tables below and a value it does not take. Nothing tells
you of any other.

```
cursor-style = bar
cursor-style-blink = false
scrollback-limit = 100000000
background-image = ~/Pictures/hills.png
background-image-opacity = 0.2
keybind = ctrl+a>n=new_tab
```

[Ghostty's reference](https://ghostty.org/docs/config/reference) explains each
key in full. The tables below list every key Multishell supports. A default
marked \* differs from Ghostty's.

#### Text

| Key                                               | Default   | Values                                                                          |
| ------------------------------------------------- | --------- | ------------------------------------------------------------------------------- |
| `font-family`, `-bold`, `-italic`, `-bold-italic` | none      | A font's name. Repeat it for fallbacks                                          |
| `font-style`, `-bold`, `-italic`, `-bold-italic`  | `default` | A style's name, such as `Light`, or `false` for none                            |
| `font-feature`                                    | none      | `-calt`, `ss01` and the like                                                    |
| `font-codepoint-map`                              | none      | `U+E000-U+F8FF=Font Name`                                                       |
| `font-shaping-break`                              | `cursor`  | `cursor`, `no-cursor`                                                           |
| `bold-color`                                      | none      | A colour, or `bright`. Either one also turns bold text in colours 0 to 7 bright |
| `faint-opacity`                                   | `0.5`     | 0 to 1                                                                          |
| `minimum-contrast`                                | `1`       | 1 to 21                                                                         |
| `grapheme-width-method`                           | `unicode` | `unicode`, `legacy`                                                             |

These take pixels (`2`) or a percentage (`10%`): `adjust-cell-width`,
`adjust-cell-height`, `adjust-font-baseline`, `adjust-underline-position`,
`adjust-underline-thickness`, `adjust-strikethrough-position`,
`adjust-strikethrough-thickness`, `adjust-overline-position`,
`adjust-overline-thickness`, `adjust-box-thickness`, `adjust-cursor-thickness`,
`adjust-cursor-height` and `adjust-icon-height`.

#### Cursor

| Key                    | Default  | Values                                                           |
| ---------------------- | -------- | ---------------------------------------------------------------- |
| `cursor-style`         | `block`  | `block`, `bar`, `underline`, `block_hollow`                      |
| `cursor-style-blink`   | `true`\* | `true`, `false`                                                  |
| `cursor-text`          | none     | A colour, `cell-foreground` or `cell-background`                 |
| `cursor-invert-fg-bg`  | `false`  | `true` is the older way to write `cursor-text = cell-background` |
| `cursor-opacity`       | `1`      | 0 to 1                                                           |
| `cursor-click-to-move` | `true`   | Whether a click in the prompt moves the cursor there             |

#### Colours and background

| Key                         | Default      | Values                                                                    |
| --------------------------- | ------------ | ------------------------------------------------------------------------- |
| `palette`                   | none         | `100=#ff8800`, for the colours 16 to 255                                  |
| `palette-generate`          | `false`      | Mixes colours 16 to 255 from the theme's 16                               |
| `palette-harmonious`        | `false`      | Whether a light theme's mixed colours run light to dark                   |
| `selection-foreground`      | none         | A colour, `cell-foreground` or `cell-background`                          |
| `selection-invert-fg-bg`    | `false`      | `true` is the older way to write `selection-foreground = cell-background` |
| `background-opacity`        | `1`          | 0 to 1. The app's own background shows through, not the desktop           |
| `background-opacity-cells`  | `false`      | Whether backgrounds that programs set are see-through too                 |
| `background-image`          | none         | A PNG or JPEG. A relative path starts at the config file's folder         |
| `background-image-opacity`  | `1`          | 0 and up, multiplied by `background-opacity`                              |
| `background-image-fit`      | `contain`    | `contain`, `cover`, `stretch`, `none`                                     |
| `background-image-position` | `center`     | `top-left`, `top-center`, `center-right`, `bottom-left` and so on         |
| `background-image-repeat`   | `false`      | `true`, `false`                                                           |
| `window-padding-x`, `-y`    | `8`\*, `6`\* | Points on both sides, or two numbers such as `8,12`                       |
| `window-padding-balance`    | `false`      | `false`, `true`, `equal`                                                  |
| `window-padding-color`      | `background` | `background`, `extend`, `extend-always`                                   |

#### Scrollback and images

| Key                      | Default     | Values                                                                        |
| ------------------------ | ----------- | ----------------------------------------------------------------------------- |
| `scrollback-limit`       | `50000000`  | Bytes for each terminal, or `unlimited`. `scrollback-limit-bytes` is the same |
| `scrollback-limit-lines` | none        | Lines for each terminal                                                       |
| `scrollback-compression` | `true`      | `true`, `false`. Off, long histories take more memory                         |
| `image-storage-limit`    | `320000000` | Bytes of images for each terminal. 0 turns images off                         |
| `scroll-to-bottom`       | `keystroke` | `keystroke`, `output`, each with `no-` before it to turn it off               |

The scrollback limits hold on remote hosts too, and a reconnect brings all of it
back.

#### Selection and clipboard

| Key                              | Default                            | Values                                               |
| -------------------------------- | ---------------------------------- | ---------------------------------------------------- |
| `copy-on-select`                 | `none` on a Mac\*, `true` on Linux | `none`, `true`, `primary`, `clipboard`, `both`       |
| `selection-clear-on-typing`      | `true`                             | `true`, `false`                                      |
| `selection-clear-on-copy`        | `false`                            | `true`, `false`                                      |
| `selection-word-chars`           | Ghostty's                          | The characters that end a word for a double click    |
| `clipboard-read`                 | `ask`                              | `ask`, `allow`, `deny`                               |
| `clipboard-write`                | `allow`                            | `ask`, `allow`, `deny`                               |
| `clipboard-paste-protection`     | `true`                             | Asks before a paste that could run a command         |
| `clipboard-paste-bracketed-safe` | `true`                             | Does not ask where the program handles pastes itself |
| `clipboard-trim-trailing-spaces` | `true`                             | `true`, `false`                                      |
| `clipboard-codepoint-map`        | none                               | `U+2500-U+257F=U+002D`, or text after the `=`        |
| `clipboard-write-limit-bytes`    | `67108864`                         | Bytes in one kitty (OSC 5522) write, or `unlimited`  |

`ask` refuses the program, as Multishell shows no question for either key. So a
program reads the clipboard only under `clipboard-read = allow`, or as you paste
into one that asked to be told of pastes.

A `clipboard-codepoint-map` line has the characters it names copied as another
one or as the text given. The key can be repeated, and the last line that names
a character wins. `clipboard-write-limit-bytes` does not count an OSC 52 write,
as in Ghostty, and `0` refuses every kitty write that holds anything.

#### Mouse

| Key                       | Default                                                | Values                                                     |
| ------------------------- | ------------------------------------------------------ | ---------------------------------------------------------- |
| `mouse-reporting`         | `true`                                                 | Whether programs may take the mouse                        |
| `mouse-shift-capture`     | `false`                                                | `false`, `true`, `always`, `never`                         |
| `mouse-scroll-multiplier` | Ghostty's                                              | A number, or `precision:1,discrete:3`                      |
| `mouse-hide-while-typing` | `false`                                                | `true`, `false`                                            |
| `middle-click-action`     | `clipboard-paste` on a Mac\*, `primary-paste` on Linux | Those two, or `ignore`                                     |
| `right-click-action`      | `context-menu`, which only selects the word            | `context-menu`, `copy`, `paste`, `copy-or-paste`, `ignore` |
| `click-repeat-interval`   | The Mac's own, 500 on Linux                            | Milliseconds between the clicks of a double click          |
| `focus-follows-mouse`     | `false`                                                | `true`, `false`                                            |
| `link-url`                | `true`                                                 | Whether web addresses and paths are links                  |
| `link-osc8`               | `true`                                                 | Whether links that programs mark (OSC 8) are links         |

#### Keyboard

| Key                       | Default | Values                                                                                            |
| ------------------------- | ------- | ------------------------------------------------------------------------------------------------- |
| `keybind`                 | none    | `keys=action`. [keybinds.md](docs/design/terminals/keybinds.md) says what differs from Ghostty    |
| `key-remap`               | none    | `ctrl=super`, `left_alt=ctrl` and the like. It changes keys in a terminal, not in the app's menus |
| `macos-option-as-alt`     | layout  | `false`, `true`, `left`, `right`. Unset, it is `true` on the U.S. and U.S. International layouts  |
| `macos-auto-secure-input` | `true`  | Whether a password prompt keeps other Mac apps from reading the keyboard                          |
| `vt-kam-allowed`          | `false` | Whether a program may turn the keyboard off                                                       |

#### What programs are told

| Key                             | Default      | Values                                                                                       |
| ------------------------------- | ------------ | -------------------------------------------------------------------------------------------- |
| `term`                          | Multishell's | The `TERM` of new shells                                                                     |
| `title-report`                  | `false`      | Whether a program may read its title back                                                    |
| `enquiry-response`              | none         | The answer to an ENQ character                                                               |
| `osc-color-report-format`       | `16-bit`     | `16-bit`, `8-bit`, `none`                                                                    |
| `shell-integration-features`    | Ghostty's    | `cursor`, `sudo`, `title`, `ssh-env`, `ssh-terminfo`, `path`, each with `no-` to turn it off |
| `abnormal-command-exit-runtime` | `250`        | Milliseconds. A program that fails sooner keeps its pane open with the reason                |

## Other config

### Your own themes

Settings > Appearance > Theme files > Open Folder opens the folder. It is
`themes` in [the folder the settings are in](#where-settings-are-kept).

Copy a file from `examples/` into the folder above it and edit the copy. It
appears in the Theme list and is drawn again at each save. A key you leave out
keeps the colour of Multishell Dark or Light. Changes inside `examples/` are
lost.

### Files other tools own

- **`~/.ssh/config`** names your remote hosts, with their keys, ports and jumps.
  Multishell runs your own `ssh`.
- **Your shell's startup files** give terminals, hooks and agents their `PATH`
  and environment. Multishell never edits them.
- **`gh auth login` and `circleci`** hold the logins for pull requests and CI.
  Multishell stores no token.
- **Your git config** applies to what Multishell runs, except to its diffs,
  which follow the diff algorithm above.

### Where settings are kept

Settings are in `state.json`, in `~/Library/Application Support/Multishell` on a
Mac. On Linux that is `$XDG_DATA_HOME/multishell`, or
`~/.local/share/multishell` where the variable is unset. Change them through the
app or `multishell config`: the app writes over an edit made by hand while it
runs.
