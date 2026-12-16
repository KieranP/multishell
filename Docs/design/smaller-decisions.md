# Smaller decisions

- **Install CLI is the one thing run as root.** The shell command goes to
  osascript as an argument its constant script runs with `do shell script`,
  never into the script text; each path in it is single-quoted for the shell.
  Linux runs the same command through `pkexec /bin/sh -c`.
- **Swift once interpolated the paths into the AppleScript source**, escaped
  for the shell, not for AppleScript, so a quote in the home path ended the
  literal and ran the rest as root.
- **A dismissed password prompt raises no alert.** Swift showed "User
  canceled."; the user chose it, so there is nothing to tell them.
- **Return presses a dialog's lead button, Escape its Cancel.** SwiftUI gives a
  cancel-role button Escape on its own but binds Return to nothing, so the
  confirmations could only be answered with the mouse.
- **An open menu takes every key, as a native one does**: the arrows walk its
  items, letters find one, Return and Space choose, Escape closes. GPUI draws no
  native menu. It takes them ahead of the view that has the keyboard, which
  keeps it, so a pane's program hears of no focus lost and Copy still finds its
  view. So a screen reader is told of each item a key lights.
- **A submenu the pointer opened leaves the keys to the menu around it** until
  the pointer or Right goes in. Left and Escape close the submenu alone.
- **A pop-up's list opens on its chosen item, any other menu on none.**
- **A confirmation that removes something is an `NSAlert`, not a SwiftUI
  dialog.** `.defaultAction` answers Return and repaints the button as the blue
  default, losing the red that says what it does, and no styling brings it back.
- **AppKit's `layout()` takes Return off any button with
  `hasDestructiveAction`**, its way of keeping a destructive action from being
  the default, so `DestructiveAlert` puts the key back after presenting, the
  last layout there is. AppKit also draws a default button in the accent colour
  whatever its role, so `DestructiveAlert` paints the bezel `.systemRed` there
  and again a turn later: the sheet lays out once more on its way up, and until
  then the button opens blue and only flashes red as it is pressed.
- **macOS 27's alert button keeps no bezel colour**, and draws a destructive one
  red itself, the one taking Return solid in a key window and the rest pale; so
  the test of the red reads the drawing there, offscreen.
- **The Rust app reddens GPUI's alert once it is up**, found by its title, since
  GPUI marks no button destructive. Marking after AppKit's layout leaves Return
  where it was, but a layout after that takes it off, so `redden_alert` goes
  over the buttons three times in the alert's first half second. Linux's drawn
  alert gives the same buttons red text and edges.
- **Clearing the pending value takes the sheet down with it.** A worktree
  removed outside the app clears `pendingWorktreeRemoval`, and a sheet left
  standing would confirm a removal on a path git no longer knows
  (worktrees/creating-and-removing.md).
- **The shared-settings question stays a SwiftUI dialog.** Nothing it offers is
  destructive, so the blue default is right, and Return declines. Its other
  button runs what a repository committed, nobody asked for the question, and a
  keystroke meant for the window behind must not be what trusts it.
- **Create Pull Request's push question is a SwiftUI dialog too, and Return
  pushes.** A push removes nothing, so the blue default is right, and the
  question answers the user's own click on Create.
- **The quit and close questions are the system's own alerts.** GPUI gives Return
  to the first button, and Escape only to one it is told is Cancel or that reads
  "Cancel" in English, so `questions::choose` tells it. Otherwise a translated
  title would leave the alert with no way out.
- **One question stands at a time in the whole app, and a click for a second
  beeps.** Two on one window fought for it. Swift beeped only for a base update,
  an Abort, a push and the trust question; a close, a removal, a quit and an
  unsafe paste count too. An alert that only tells is no question.
- **A question goes with what it is about**: its worktree, project, tab or pane,
  or its window. GPUI cannot take an alert down, so on macOS AppKit ends the
  sheet that shows the question's title, and Linux draws its own alerts.
- **A window shows one alert or question at a time and the rest wait behind it.**
  AppKit queues sheets so; drawn on Linux, a second replaced the first, and a
  fetch that failed under a question answered it no.
- **An alert a click in Settings can cause goes over Settings while it is in
  front**; one about a worktree stays on the workspace window.
- **The quit question counts this machine's terminals only**; a host's outlive
  the app. Quitting from the Dock or by logging out asks nothing, as GPUI has no
  hook there. The window's close button quits even with Settings open.
