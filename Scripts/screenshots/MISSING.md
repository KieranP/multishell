# Views the screenshots miss

capture.sh copies this file beside the screenshots. Each view below is one the
command line cannot show to `debug screenshot`, with the reason. None is filled
in with clicks, keystrokes or a screen capture.

## Dialogs, sheets and alerts

`debug screenshot` draws the main window, one pane or the settings window. A
sheet or alert is a window of its own, so it is not in the shot: with the New
Worktree sheet up (`ui menu "File > New Worktree…"`, which `info` lists as
`new-worktree`), the shot showed the main window without it.

- **New Worktree sheet**: raised by `ui menu "File > New Worktree…"`, closed by
  `ui dismiss`, never drawn into a shot.
- **New Project**: `ui menu "File > New Project…"` opens the system open panel,
  which another process draws and which reads the account's recent places. Not
  raised.
- **Remove Worktree, Close Tab and Quit confirmations**: the helper's
  `worktrees remove`, `tabs close --force` and `quit --force` skip them by
  design, and the menu's Close Tab and Quit would close or quit for real where
  no agent is working.
- **Rename name field, About panel and any error alert**: a field or panel
  outside the shot, as above.

## Drawn outside the app's windows

- **Open menus, context menus and tooltips**: `ui menu` chooses an item without
  opening its menu, and nothing hovers.
- **Notification banners and the Dock badge**: drawn by macOS.
- **A tab band during a drag**: drawn outside the AppKit hierarchy, so in no
  bitmap (Docs/develop/build/verifying-a-change.md).

## Shown, with a stand-in

- **Agents**: every pane runs the fixture's shell. The dots, banners and Agents
  Dashboard cards come from `debug report`, not from a running agent, which
  would need typing into a pane run as the account.
- **Pull request and CI pages**: drawn from the fixture's `services.json`
  through `debug services stand-in`, not from GitHub or CircleCI.

## Appearance and theme

- **The dark system appearance**: nothing at launch switches it. Both
  `-AppleInterfaceStyle Dark` and `AppleInterfaceStyle = Dark` in the scratch
  home's `.GlobalPreferences.plist` left the settings window light, and
  `CFFIXED_USER_HOME` does not move preferences. capture.sh shoots the
  appearance macOS is in, so the dark set needs System Settings > Appearance >
  Dark, set by the account's owner, and a second run.
- **Settings window in the other eleven themes**: it follows the system
  appearance and not the theme (Docs/design/appearance/themes.md), so its pages
  are shot under multishell.dark alone, once per appearance.

## Caught mid-read

- **Pull request page in the Swift baseline of 2026-12-10**: every
  `panel-pull-request` shot shows "Reading the checks" in place of the three
  checks. capture.sh then waited 3 s after `ui show pull-request`; 8 s drew the
  checks in a hand-run check, and capture.sh now waits 8 s, not yet rerun.
