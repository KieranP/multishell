# What a screen reader is given

VoiceOver on macOS and Orca on Linux, both through GPUI's AccessKit tree.

- **Drawn text is silent unless it is asked for.** GPUI gives a screen reader
  only elements with an id and a role, so a header's name or a placeholder's
  caption needs `reads_as` beside its text.
- **What Swift gave a row as a named action is an undrawn button inside it.**
  GPUI 0.3 has no named accessibility actions, and the app does not patch GPUI
  for them. So a worktree holds Rename and Show Modified Files, and a terminal
  tab Rename, found by moving into the row. Cost: they are stops among a row's
  children, where an action was behind the actions menu.
- **An undrawn button is one point wide.** AccessKit answers what is under the
  pointer with the last child there, so one covering its row would be named
  wherever the pointer rested on it. The keyboard cannot reach one, as each
  repeats something the keyboard or a menu already does.
- **A label says "selected" in words.** AccessKit's macOS side reports no
  selection on a button.
- **A tab group says its position on its strip, and only beside another.** A
  worktree's only group would say "1 of 1" before every tab.
- **An update from the base is the row's value, not part of its label**, so a
  label being read does not change under the reader.
- **Not given, as GPUI 0.3 has no way to**: a rotor of one's own, an action that
  opens a row's context menu, the caret and selection in a text field, and a
  terminal's text. A worktree's menu is also behind its header's button.
