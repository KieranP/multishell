# What a screen reader is given

VoiceOver on macOS and Orca on Linux, both through GPUI's AccessKit tree.

- **Drawn text is silent unless it is asked for.** GPUI gives a screen reader
  only elements with an id and a role, so a header's name or a placeholder's
  caption needs `reads_as` beside its text.
- **What Swift gave a row as a named action is an undrawn button inside it.**
  GPUI 0.3 has no named accessibility actions, and the app does not patch GPUI
  for them. So a worktree holds Rename and Show Modified Files, a terminal tab
  Rename, an action on its Settings page Move Up and Move Down, and a comment on
  the Review page Delete or Dismiss, found by moving into the row. Cost: they
  are stops among a row's children, where an action was behind the actions menu.
  Move Up stays on the first action, dimmed, as a button that went as it was
  pressed would take the reader's place with it.
- **An undrawn button is one point wide.** AccessKit answers what is under the
  pointer with the last child there, so one covering its row would be named
  wherever the pointer rested on it. The keyboard cannot reach one, as each
  repeats something the keyboard or a menu already does.
- **A label says "selected" in words.** AccessKit's macOS side reports no
  selection on a button.
- **A tab group says its position on its strip, and only beside another.** A
  worktree's only group would say "1 of 1" before every tab.
- **A text field says its row's name, and its prompt as an example.** A prompt
  such as `feat/tabs` or None says nothing of what the field is for.
- **The quick switcher says a row only as an arrow reaches it.** The keyboard
  stays in the field, so nothing else would. Typing says nothing, as each key
  moves the selection to the first match and would be talked over. An arrow at
  either end says its row again, and a wait ticking on says nothing.
- **The play button's value is "Working" while an action runs.** Swift's badge
  said nothing there. A menu item says its run and keys after its name.
- **A worker chip says each worker and no times**, as each would need a clock
  to stay true.
- **Set keys are their button's value.** The button's name is what a press does,
  which alone, as in Swift, leaves the keys unsaid.
- **The icon field's value is the icon drawn**, and that icon's cell in the grid
  says it is selected. The cell the arrows reach is announced, the keyboard
  staying on the grid.
- **An update from the base is the row's value, not part of its label**, so a
  label being read does not change under the reader.
- **A step to a change says the change's first line**, in place of Swift's
  rotor of changes. The keyboard's focus stays on the file, so nothing else
  would say where the step went.
- **A diff's lines are words only while a screen reader is on**, and only for
  the rows in view. A long file redraws its rows on every scroll. Moving past
  the last row in view needs a scroll or a step first.
- **A split reads an unchanged line once, on its right side.** Both sides hold
  the same text.
- **A held header and the file's own are read as one.** The file's own speaks
  while any of it is in the list, as its buttons always work.
- **A Debug Info row says its figures with their columns' names**, and where an
  indented one belongs, since the indent and the arrow are only drawn.
- **Files, Changes and Search rows are buttons, not an outline.** An outline row
  needs a tree around it that holds every row, and the lists hold only those
  in view. A folder says it is one and whether it is expanded.
- **Not given, as GPUI 0.3 has no way to**: a rotor of one's own, an action that
  opens a row's or a card's context menu, the caret and selection in a text
  field, and a terminal's text. A worktree's menu is also behind its header's
  button.
