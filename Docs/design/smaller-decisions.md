# Smaller decisions

- **Install CLI is the one thing run as root.** The shell command goes to
  osascript as an argument its constant script runs with `do shell script`,
  never into the script text, where a quote in the home path would end the
  literal and run the rest as root. Each path in it is single-quoted for the
  shell. Linux runs the same command through `pkexec /bin/sh -c`.
- **A dismissed password prompt raises no alert.** The user chose it, so there
  is nothing to tell them.
- **Return presses a dialog's lead button, Escape its Cancel**, so no question
  needs the mouse.
- **An open menu takes every key, as a native one does**: the arrows walk its
  items, letters find one, Return and Space choose, Escape closes. GPUI draws no
  native menu. It takes them ahead of the view that has the keyboard, which
  keeps it, so a pane's program hears of no focus lost and Copy still finds its
  view. So a screen reader is told of each item a key lights.
- **A submenu the pointer opened leaves the keys to the menu around it** until
  the pointer or Right goes in. Left and Escape close the submenu alone.
- **A pop-up's list opens on its chosen item, any other menu on none.**
- **A confirmation that removes something keeps its button red though Return
  presses it.** A blue default would lose the red that says what it does.
- **AppKit's `layout()` takes Return off any button with
  `hasDestructiveAction`**, its way of keeping a destructive action from being
  the default. It also draws a default button in the accent colour whatever its
  role, until it is painted.
- **macOS 27's alert button keeps no bezel colour**, and draws a destructive one
  red itself, the one taking Return solid in a key window and the rest pale.
- **The alert is reddened once it is up**, found by its title, since GPUI marks
  no button destructive. Marking after AppKit's layout leaves Return where it
  was, but a layout after that takes it off, so `redden_alert` goes over the
  buttons three times in the alert's first half second. Linux's drawn alert
  gives the same buttons red text and edges.
- **A question is asked of what is there now.** A worktree removed outside the
  app takes its question down, or a yes would confirm a removal on a path git no
  longer knows (worktrees/creating-and-removing.md).
- **The shared-settings question is not red, and Return declines.** Nothing it
  offers is destructive. Its other button runs what a repository committed,
  nobody asked for the question, and a keystroke meant for the window behind
  must not be what trusts it.
- **Create Pull Request's push question is not red either, and Return pushes.**
  A push removes nothing, and the question answers the user's own click on
  Create.
- **The quit and close questions are the system's own alerts.** GPUI gives Return
  to the first button, and Escape only to one it is told is Cancel or that reads
  "Cancel" in English, so `questions::choose` tells it. Otherwise a translated
  title would leave the alert with no way out.
- **One question stands at a time in the whole app, and a click for a second
  beeps.** Two on one window would fight for it. An unsafe paste counts as one.
  An alert that only tells is no question.
- **A question goes with what it is about**: its worktree, project, tab or pane,
  or its window. GPUI cannot take an alert down, so on macOS AppKit ends the
  sheet that shows the question's title, and Linux draws its own alerts.
- **A window shows one alert or question at a time and the rest wait behind it.**
  AppKit queues sheets so; drawn on Linux, a second replaced the first, and a
  fetch that failed under a question answered it no.
- **An alert a click in Settings can cause goes over Settings while it is in
  front**; one about a worktree stays on the workspace window.
- **The quit question counts this machine's terminals only**; a host's outlive
  the app. Quitting from the Dock or by logging out asks it too, and Cancel calls
  the log out off. The window's close button quits even with Settings open.
