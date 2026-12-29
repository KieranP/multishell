# Views the screenshots miss

capture.sh copies this file beside the screenshots. Each view below is one the
command line cannot show to `debug screenshot`, with the reason. None is filled
in with clicks, keystrokes or a screen capture.

## Dialogs, sheets and alerts

A sheet is drawn in the window, so a shot has it. capture.sh raises none yet:
`ui menu "File > New Worktree…"` raises the New Worktree sheet, `info` lists it
as `new-worktree`, and `ui dismiss` closes it.

- **An alert on macOS** is a window of AppKit's own, so in no shot.
- **New Project** opens the system's open panel, which another process draws and
  which reads the account's recent places.
- **Remove Worktree, Close Tab and Quit questions**: the helper's
  `worktrees remove`, `tabs close --force` and `quit --force` skip them by
  design, and the menu's Close Tab and Quit would close or quit for real where
  no agent is working.
- **The About panel** is a window of the system's.

## Drawn outside the app's windows

- **Open menus, context menus and tooltips**: `ui menu` chooses an item without
  opening its menu, and nothing hovers.
- **Notification banners and the Dock badge**: drawn by macOS.
- **A tab during a drag**: nothing drags without a pointer.

## Shown, with a stand-in

- **Agents**: every pane runs the fixture's shell. The dots, banners and Agents
  Dashboard cards come from `debug report`, not from a running agent, which
  would need typing into a pane run as the account.
- **Pull request and CI pages**: drawn from the fixture's `services.json`
  through `debug services stand-in`, not from GitHub or CircleCI.

## Appearance and theme

- **Settings window in the other eleven themes**: it follows the system
  appearance and not the theme (docs/design/appearance/themes.md), so its pages
  are shot under multishell.dark alone. A second run with
  `MULTISHELL_SETTINGS_APPEARANCE` shoots the other appearance.
