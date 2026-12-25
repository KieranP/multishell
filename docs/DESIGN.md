# Why it is like this, and the rules that follow

What the user sees and why, one file per concern and a folder where a subject
needs several. A file here is binding, not background. A section called
"Reviewed and left as is" lists findings already settled, so a review does not
raise them again.

## The app as a whole

| Read                                                | For                                                                                |
| --------------------------------------------------- | ---------------------------------------------------------------------------------- |
| [architecture.md](design/architecture.md)           | What the core does and the window does not, git and `PATH` lookups, what may block |
| [state-and-store.md](design/state-and-store.md)     | The state file: repair on load, saves, a debug build's own files                   |
| [remote-hosts.md](design/remote-hosts.md)           | A project on another machine, over ssh                                             |
| [translation.md](design/translation.md)             | Where words live, what is translated and what stays English                        |
| [signing.md](design/signing.md)                     | Certificates, the hardened runtime, entitlements                                   |
| [debug-tools.md](design/debug-tools.md)             | What the debug tools measure and how to read it                                    |
| [smaller-decisions.md](design/smaller-decisions.md) | The admin script, dialog keys, alerts and sheets                                   |

## Settings and projects

| Read                                                                | For                                                       |
| ------------------------------------------------------------------- | --------------------------------------------------------- |
| [settings/values-and-trust.md](design/settings/values-and-trust.md) | Global, project and repository-file values, trust, export |
| [settings/window-and-pages.md](design/settings/window-and-pages.md) | The settings window, its pages and controls               |
| [shortcuts.md](design/shortcuts.md)                                 | Changing a command's keys, and which are refused          |
| [hooks.md](design/hooks.md)                                         | Hooks, and the copy and link lists of a new worktree      |
| [actions.md](design/actions.md)                                     | A project's named commands and the tabs they run in       |

## Worktrees and git

| Read                                                                                    | For                                                               |
| --------------------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| [worktrees/sidebar.md](design/worktrees/sidebar.md)                                     | Projects and worktree rows: order, names, dots, menus, the filter |
| [worktrees/creating.md](design/worktrees/creating.md)                                   | The New Worktree sheet, branch names, the checkout and its Cancel |
| [worktrees/removing.md](design/worktrees/removing.md)                                   | What a removal asks and refuses, the Trash, the branch            |
| [worktrees/watching-and-status-reads.md](design/worktrees/watching-and-status-reads.md) | When git status is read again, and how reads are paced            |
| [worktrees/line-count-badge.md](design/worktrees/line-count-badge.md)                   | A row's line counts, ahead arrows and unpushed counts             |
| [worktrees/updating-from-base.md](design/worktrees/updating-from-base.md)               | Merge from Base, Rebase onto Base and their conflicts             |
| [worktrees/ports.md](design/worktrees/ports.md)                                         | Port blocks and `MULTISHELL_PORT`                                 |
| [merged-branch.md](design/merged-branch.md)                                             | How a branch is judged to have landed                             |

## Pull requests and CI

| Read                                                                | For                                                             |
| ------------------------------------------------------------------- | --------------------------------------------------------------- |
| [services/reads.md](design/services/reads.md)                       | What `gh` and `circleci` are asked, how often, and their logins |
| [services/branch-matching.md](design/services/branch-matching.md)   | Which pull request a branch has, and when it counts as merged   |
| [services/marks-and-pages.md](design/services/marks-and-pages.md)   | Row marks, and the panel's pull request and CI pages            |
| [services/merge-path.md](design/services/merge-path.md)             | The steps toward a merge on the pull request page               |
| [services/create-and-merge.md](design/services/create-and-merge.md) | Create Pull Request, the merge form, Merge When Ready           |
| [services/send-feedback.md](design/services/send-feedback.md)       | Sending failing checks, threads and job logs to an agent        |
| [services/debug-stand-in.md](design/services/debug-stand-in.md)     | The stand-in for both services, and its JSON                    |

## The Files panel and file tabs

| Read                                                                                  | For                                                                   |
| ------------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| [files/panel.md](design/files/panel.md)                                               | The panel's pages, what it lists, ignored files, its width and filter |
| [files/file-tabs.md](design/files/file-tabs.md)                                       | Which click opens a tab, the diff in it, re-reads, copy, find, Split  |
| [files/modified-and-branch.md](design/files/modified-and-branch.md)                   | What Changes and file tabs count from                                 |
| [files/all-changes-tab.md](design/files/all-changes-tab.md)                           | Every changed file in one tab                                         |
| [files/review-comments.md](design/files/review-comments.md)                           | Comments on lines, and sending them to an agent                       |
| [files/project-search.md](design/files/project-search.md)                             | The Search page and its `git grep`                                    |
| [files/rendered-tabs.md](design/files/rendered-tabs.md)                               | Markdown, SVG and PDF as pages: content policy, images, links         |
| [files/image-tabs.md](design/files/image-tabs.md)                                     | Images: formats, Before and After, limits                             |
| [files/syntax-highlighting.md](design/files/syntax-highlighting.md)                   | Grammars, colour roles, code inside other code                        |
| [files/syntax-highlighting-reviewed.md](design/files/syntax-highlighting-reviewed.md) | Highlighting findings settled without a change                        |

## Terminals

| Read                                                                    | For                                                                 |
| ----------------------------------------------------------------------- | ------------------------------------------------------------------- |
| [terminals/sessions.md](design/terminals/sessions.md)                   | A session's life: starting, Done and Failed, closing, banners       |
| [terminals/output.md](design/terminals/output.md)                       | From a program's output to the screen, and the bounds on it         |
| [terminals/reattaching.md](design/terminals/reattaching.md)             | What a pane shows of a session already running                      |
| [terminals/shell-integration.md](design/terminals/shell-integration.md) | What is injected into zsh, bash and fish, and what it reports       |
| [terminals/bash-integration.md](design/terminals/bash-integration.md)   | bash alone: `PROMPT_COMMAND`, the DEBUG trap, the relay             |
| [terminals/engine-and-config.md](design/terminals/engine-and-config.md) | The user's Ghostty config, secure input, Option keys, input methods |
| [terminals/keybinds.md](design/terminals/keybinds.md)                   | The user's Ghostty keybinds in a pane                               |
| [terminals/drawing.md](design/terminals/drawing.md)                     | Characters the app draws itself, lines, the cost of a paint         |
| [terminals/images.md](design/terminals/images.md)                       | The Kitty graphics protocol                                         |
| [terminals/find.md](design/terminals/find.md)                           | The find bar and its keys                                           |
| [terminals/paste-and-drop.md](design/terminals/paste-and-drop.md)       | Dropped files, quoting, unsafe paste, clipboard reads               |
| [terminals/links.md](design/terminals/links.md)                         | What Cmd+click opens                                                |

## Agents

| Read                                                                                | For                                                                |
| ----------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| [agents/reports-and-hooks.md](design/agents/reports-and-hooks.md)                   | Each agent's hooks, and what the socket accepts                    |
| [agents/hook-files.md](design/agents/hook-files.md)                                 | The hook line, and what Add, Update and Remove do to a user's file |
| [agents/program-status.md](design/agents/program-status.md)                         | A program's own OSC 7501 status report                             |
| [agents/subagents.md](design/agents/subagents.md)                                   | The roster of subagents and the chip that shows it                 |
| [agents/background-work.md](design/agents/background-work.md)                       | Background shells as workers, and what holds a Done                |
| [agents/board-and-pane-rows.md](design/agents/board-and-pane-rows.md)               | The Agents Dashboard, the sidebar's pane rows, agent marks         |
| [agents/launch-arguments.md](design/agents/launch-arguments.md)                     | Flags, placeholders, the custom command, a worktree's task         |
| [agents/auto-rename.md](design/agents/auto-rename.md)                               | Naming a branch by asking the agent                                |
| [agents/command-line.md](design/agents/command-line.md)                             | The `multishell` requests: shape, scope, ids, waits, output        |
| [agents/opencode-plugin.md](design/agents/opencode-plugin.md)                       | OpenCode 2 and its plugin                                          |
| [agents/opencode-session-placement.md](design/agents/opencode-session-placement.md) | Which OpenCode sessions belong to a directory                      |

## Tabs, the quick switcher and the look

| Read                                                                                    | For                                                     |
| --------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| [tabs-and-groups/tab-strip.md](design/tabs-and-groups/tab-strip.md)                     | The strip out of room, its buttons, tab titles          |
| [tabs-and-groups/groups-and-dragging.md](design/tabs-and-groups/groups-and-dragging.md) | Split panes, groups, dragging a tab                     |
| [quick-switcher/lists-and-matching.md](design/quick-switcher/lists-and-matching.md)     | What Cmd+P lists, and how it ranks                      |
| [quick-switcher/field-keys-and-look.md](design/quick-switcher/field-keys-and-look.md)   | Its field, scopes, keys and look                        |
| [appearance/themes.md](design/appearance/themes.md)                                     | Theme files, built-in themes, contrast                  |
| [appearance/window-chrome.md](design/appearance/window-chrome.md)                       | Window frame, headers, fonts, icons, dots, focus rings  |
| [appearance/moving-glyphs.md](design/appearance/moving-glyphs.md)                       | What turns a dot or a CI ring, and what may lie over it |
| [appearance/screen-reader.md](design/appearance/screen-reader.md)                       | What VoiceOver and Orca are given                       |
