# Smaller decisions

- **Install CLI is the one thing run as root.** The shell command goes to
  osascript as an argument its constant script runs with `do shell script`,
  never into the script text, where a quote in the home path would end the
  literal and run the rest as root. Each path in it is single-quoted for the
  shell. Linux runs the same command through `pkexec /bin/sh -c`.
- **A dismissed password prompt raises no alert.** The user chose it, so there
  is nothing to tell them.
- **Return presses a dialog's lead button, Escape its Cancel**, so no question
  needs the mouse. On a Mac ⌘. is Escape's twin, as in AppKit.
- **An open menu takes every key, as a native one does**, GPUI drawing no native
  menu. It takes them ahead of the view that has the keyboard, which keeps it,
  so a pane's program hears of no focus lost and Copy still finds its view. The
  menu itself never has the keyboard, so a screen reader has to be told of each
  item a key lights.
- **A menu has AppKit's measures and the theme's own solid colour.** GPUI blurs
  what is behind a window and nothing within one, so a see-through menu waits on
  <https://github.com/zed-industries/gpui/discussions/374>.
- **A press that opens a menu takes the item it is let go over**, as AppKit's
  does. Let go within 4 pt of where it went down it was a click, which leaves
  the menu open: near a window's foot the menu opens under the pointer.
- **A menu taller than its window scrolls inside it**, with no arrows at its
  ends as AppKit's has.
- **A confirmation that removes something keeps its button red though Return
  presses it.** A blue default would lose the red that says what it does.
- **AppKit's `layout()` takes Return off any button with
  `hasDestructiveAction`**, its way of keeping a destructive action from being
  the default. It also draws a default button in the accent colour whatever its
  role, until it is painted.
- **macOS 27's alert button keeps no bezel colour**, and draws a destructive one
  red itself, the one taking Return solid in a key window and the rest pale.
- **The alert is reddened once it is up**, found by its window and title, since
  GPUI marks no button destructive. Marking after AppKit's layout leaves Return
  where it was, but a layout after that takes it off, so `RaisedAlert::redden`
  goes over the buttons three times in the alert's first half second. Linux's
  drawn alert fills the same buttons as AppKit does: solid red for the one
  taking Return, pale red for the rest.
- **Quit asks in a sheet over the window it was asked from**, not in an alert of
  its own with the app's icon. GPUI raises every alert as a sheet, and an
  app-modal one would run a loop of its own inside GPUI's.
- **A question is asked of what is there now.** A worktree removed outside the
  app takes its question down, or a yes would confirm a removal on a path git no
  longer knows (worktrees/removing.md).
- **The shared-settings question is not red, and Return declines.** Nothing it
  offers is destructive. Its other button runs what a repository committed,
  nobody asked for the question, and a keystroke meant for the window behind
  must not be what trusts it.
- **Create Pull Request's push question is not red either, and Return pushes.**
  A push removes nothing, and the question answers the user's own click on
  Create.
- **The quit and close questions are the system's own alerts.** GPUI gives
  Return to the first button, and Escape only to one it is told is Cancel or
  that reads "Cancel" in English, so `questions::choose` tells it. Otherwise a
  translated title would leave the alert with no way out.
- **One question stands at a time in the whole app, and a click for a second
  beeps.** Two on one window would fight for it. An unsafe paste counts as one.
  An alert that only tells is no question.
- **A question goes with what it is about**: its worktree, project, tab or pane,
  or its window. GPUI cannot take an alert down, so on macOS AppKit ends the
  sheet over that window that shows the question's title, and Linux draws its
  own alerts.
- **A window shows one alert or question at a time and the rest wait behind
  it.** AppKit queues sheets so; drawn on Linux, a second replaced the first,
  and a fetch that failed under a question answered it no.
- **Nothing under an alert or a question acts**, as under a sheet, or Cmd+W
  would end the pane behind one.
- **An alert drawn on Linux keeps the keyboard until it is answered.** A tab or
  worktree the command line opens under it has the keyboard after that.
- **An alert a click in Settings can cause goes over Settings while it is in
  front**; one about a worktree stays on the workspace window.
- **The quit question counts this machine's terminals only**; a host's outlive
  the app. Quitting from the Dock or by logging out asks it too, and Cancel
  calls the log out off. The window's close button quits even with Settings
  open.
- **On a Mac, moves and double clicks go by the words of the system's dictionary
  in Chinese, Japanese, Thai, Lao, Burmese and Khmer**, which are written
  without spaces. Foundation finds them, as AppKit's own calls for it end the
  app where AppKit has not loaded. Cost: it takes a suffix as a word, so 日本語
  is two where a Mac field takes one. Linux has no dictionary to ask, so there a
  move takes one Chinese character.
