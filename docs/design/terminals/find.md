# Find bar

Searching a pane's scrollback.

- **Find is the engine's search under a bar of ours**, run over the pane's own
  terminal in the app, whose scrollback the daemon's snapshot filled. No host is
  asked, so a remote pane finds as fast as a local one.
- **A bar is a pane's own**, with its own find text, so one left up in another
  worktree is still up when the user comes back. With one bar for the window,
  Find Next in a second worktree would pull the search out from under the first.
- **The find text is kept per pane across closes**, as the Mac's find field is.
  The bar comes back with it selected, so typing replaces it.
- **Every find keystroke and menu item acts on the bar whose field has the
  keyboard**, else on the focused pane. Clicking into a field moves the store's
  focus nowhere, so without the field's case a step typed in one pane's field
  stepped the other pane's search in a split.
- **The bar is drawn beside the terminal, not inside it**, or the keys typed in
  its field would bubble to the pane and reach the shell.
- **Typing in the bar counts as looking at the pane**, so an agent that finishes
  there leaves no dot.
- **Closing a bar hands the keyboard to the bar's own pane**, not the focused
  one, as the sidebar filter hands it back. `panes find --close` moves the
  keyboard only out of the field it takes down.
- **The field takes the keyboard on the open keystroke alone**; a bar a worktree
  switch brings back claims nothing.
- **Next walks towards the prompt and Previous away**, as a stock terminal does.
  The engine's own next walks the other way, so `Screen::step_find` crosses
  them.
- **Typing highlights and selects nothing**, and the first step after a new find
  text lands on the match nearest the prompt, the one nearest what is on screen.
  Cost: typing alone scrolls nowhere, and the first Next after the nearest match
  wraps to the top of the scrollback.
- **Cmd+F over a selection in the pane finds its text**, the keyboard in the
  sidebar or not. A Cmd+F from the field keeps what was typed there.
- **A selection is taken once.** It stays drawn after the bar opens, so a Cmd+F
  after typing over it, or after closing the bar, would take it again and lose
  the typed text. Cost: the same text selected again with no Cmd+F between is
  not taken.
- **Only a selection on one line with something in it is taken**: the engine
  matches within a line, and Cmd+A then Cmd+F would put the whole scrollback in
  the field. The spaces around it are dropped, a triple click taking a line with
  its indentation.
- **The bar numbers matches down the scrollback, as Chrome does down a page.**
  The engine numbers them from the prompt up, and `panes find` and `panes show`
  print the engine's number, from 0.
- **A search runs on the main thread in slices of about 4 ms**, the terminal
  being that thread's alone. The total in the bar grows while a long scrollback
  is read. `panes find` answers once it has all been read, or after two seconds
  with the count so far, so the helper polls nothing.
- **The engine learns of output only when fed**, so an open bar feeds it after
  each batch of output, and again as each frame is drawn for the matches in
  view. A pane with no bar up pays nothing.
- **The app tracks the selected match's place itself**: the engine names its
  selected match only as it selects it. A match written over, pruned or on the
  other screen shows as none selected, and the primary screen's comes back with
  it. The engine gives a match's number only by listing them all, 8 ms for
  100,000 of them, so for one that has left the screen the app counts those
  above it once and takes them from the total as output arrives.
- **Find text differing only in ASCII case is unchanged to the engine**, so the
  selection stands and the step after it moves on by one.
- **The user's own selection is drawn over a match**, as Ghostty draws it. The
  colours are the theme's, else Ghostty's defaults.
- **A reconnect starts the search again** with nothing selected, as the daemon's
  snapshot comes into a new screen.
