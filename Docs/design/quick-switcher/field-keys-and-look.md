# Field, keys and look

The quick switcher's box over the window: its keys and scopes, the field, its
look, focus and closing, and Return. The code is
`crates/multishell/src/quick_switcher/switcher_view.rs` and `row_view.rs`.
Newest at the bottom, above "Reviewed and left as is".

- **Cmd+P opens it on All, Shift+Cmd+P on Commands.** Cmd+K is what every Mac
  terminal clears the screen with, Ghostty included, and the people here come
  from those terminals; Cmd+P and Shift+Cmd+P are the editors' Go To and command
  palette. Off macOS they are Ctrl+Shift+P and Ctrl+Alt+Shift+P, since
  Ctrl+Alt+P is Filter Projects there (shortcuts.md).
- **One box with scopes, not two boxes.** A `>` typed into the empty field in
  All turns it to Commands, as an editor's palette takes it. The key of the
  scope in view closes it; on any other scope either key goes to its own.
- **Tab and Shift+Tab step the scope, wrapping; Up and Down step the row,
  stopping at the ends.** They are bound in the field's own context, so the
  field never sees Tab, and Backspace in an empty field goes back to All, which
  undoes a `>` typed by mistake, though the `>` itself is gone. So does each key
  that deletes a word or the line backward. On a Mac Ctrl+N and Ctrl+P step the
  row as well, as AppKit has them in every field.
- **Text an input method is still composing filters nothing** until it is kept,
  or the list would jump through matches for letters nobody means to type.
- **Typing is not undone.** Cmd+Z in a box that lives for a few keys does
  nothing, as it did in the Swift app.
- **The pointer moving over a row selects it**, so only one row is ever lit. A
  row moving under a still pointer as the text changes does not, since the move
  event fires only for a pointer that moved.
- **It sits below the tab strip**, so it covers neither the window's title nor
  its tabs: 600 wide, 24 from each side and the bottom, twelve rows tall at
  most. A longer list draws the app's own scroll bar (appearance/window-chrome.md),
  and in a short window the list alone gives way.
- **Its prompt names the scope**, and changes as the scope does.
- **It wears the find bar's look under a `ui.quick_switcher` section of its
  own.** Cost: a user's theme written before the section draws the switcher in
  its base theme's colours, as every new key falls back.
- **It closes when its field loses the keyboard to anything in its window**, and
  leaves the keyboard where it went. Left up, it stayed drawn while keys went to
  whatever had taken them. Another app or the Settings window in front closes
  nothing: the field has the keyboard again, its text kept, once the window is
  back. Escape or a click outside it closes it and gives the keyboard
  back to the selected worktree's pane.
- **It does not open over a sheet**, which holds the keyboard. A sheet asked for
  while it is up takes the keyboard and so closes it.
- **Return chooses the row selected as the key lands**, so Down or a letter
  typed hard before it acts first. Only the user's own moves scroll the list, so
  a report re-ranking it leaves the scroll where the user put it; the selection
  moving onto a section's first row scrolls its title into view too.
- **A row's state and wait keep their width and its title gives way**, its
  branch's folders first, `…/` then nothing, as the sidebar cuts one
  (worktrees/sidebar.md). The title then takes its room before the location,
  which goes when under three captions wide.
- **A title is drawn at its own width, capped at its room**, not at the width
  measured for it: that measure leaves out the bold matched letters and pixel
  rounding, and a box a fraction short cut `fix/parser-crash` to
  `fix/pa…r-crash`.
- **Each wait counts up while the box is up**, the list redrawn every ten
  seconds, as the Agents Dashboard's waits are.

## Reviewed and left as is

Raised by reviews and settled; a review need not raise these again.

- **Escape over the Agents Dashboard leaving the keyboard on nothing.** No pane
  is in view to take it, and none had it before the switcher opened.
- **User themes written before `ui.quick_switcher`.** They fall back to the base
  theme's colours, as every new key does; the cost is above.
- **Cmd+W and the other menu shortcuts acting on the pane behind the open
  switcher.** They act on the window as they always do.
- **Cmd+P after Tab going to All rather than closing.** Each key names a scope,
  and the one in view is what it closes.
- **A report re-ranking the rows in the instant between a redraw and Return.**
  Return then takes the new first row; taking the drawn one instead lost the
  user's own Down or letter typed in the same burst, which is the likelier.
- **The scope bar's pills drawn by hand rather than as a segmented control.**
  Its pills round at 6 with 9 by 3, as Swift's did.
- **No beep for a worktree that is not ready.** Its stage or an alert says why.
  A row whose place is gone, a project with no worktree and a menu item no
  longer there beep on a click; a request is told why instead.

## Checked by hand

What tests cannot reach, to check in `make run` before a release:

- A click on a row chooses it, and moving the pointer over rows moves the one
  highlight.
- A click on a scope in the scope bar changes scope and leaves it open.
- Cmd+P and Shift+Cmd+P open it from inside a terminal, and Tab in it steps
  the scope rather than reaching the shell.
- It sits below the tab strip and, in the shortest window, inside it.
