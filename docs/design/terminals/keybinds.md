# Ghostty's keybinds in a pane

What a `keybind` line of the user's Ghostty file does here, and where this app
leaves Ghostty's rules.

- **A binding is read as Ghostty reads it**: sequences (`ctrl+a>n`), chains, key
  tables, `catch_all`, the `performable:`, `unconsumed:` and `all:` prefixes,
  and a key named by its place (`key_a`, `KeyA`) or by the character it types.
  `equal` and `minus` are places, `=` and `-` characters, and so is `one` a
  character and Ghostty 1.1's `physical:one` a place. A line Ghostty would
  refuse costs that line.
- **Text keeps the spaces at its end where the line's value is in quotes**, as
  in Ghostty, whose file reader trims any other value.
- **`global:` acts in every pane, as `all:` does, and only in this app.** A key
  heard while another app is in front needs accessibility access, which a
  terminal setting is no reason to ask for.
- **This app's own keys win over a binding**, so a menu item always does what it
  says.
- **⌘ and ⇧⌘ with the backtick, and ⌃⌘Space, are macOS's**, to go between the
  app's windows and to open Emoji & Symbols, unless a binding names one. The
  pane takes every other ⌘ key, so no other item AppKit adds is reached from a
  terminal.
- **A sequence begun or a key table active comes before this app's keys**, for
  the keys it names. A binding to `ctrl+a>super+t` could otherwise never finish.
  Its `catch_all` takes none of them, where Ghostty's would: a table with no way
  out would leave no key to close the tab.
- **A sequence's keys are held back, and sent in full when another key breaks
  it**, the breaking key after them. A plain `catch_all=ignore` drops them all.
- **A sequence waits while the keyboard is elsewhere**, as in Ghostty, so the
  next key in that pane finishes or breaks it. Nothing is lost, only late.
- **A changed Ghostty file drops a sequence begun and leaves every key table**,
  as neither may exist in the new one.
- **Cost: nothing shows a sequence begun or a table active.** Ghostty's app
  draws a small overlay for both, and this one has no such place on a pane yet.
- **An `all:` binding opens one find bar**, in the pane it was pressed in. Only
  one pane can have the keyboard. It acts once on tabs, splits and the window
  too, where `all:close_surface` in Ghostty closes every pane.
- **Text a binding sends scrolls to the bottom**, as typing does.
- **`copy_to_clipboard:html` and `:mixed` copy plain text.** GPUI's clipboard
  holds text and images and has no place for HTML. `:vt` copies the colours as
  escape sequences.
- **`navigate_search:next` goes up the scrollback**, as in Ghostty, where this
  app's own Find Next goes down.
- **The files `write_screen_file`, `write_scrollback_file` and
  `write_selection_file` write go in the drops directory** (paste-and-drop.md),
  so the weekly sweep clears them. Only the user can read one, as a screen can
  show a secret. `paste` types the path as a dropped file's is, quoted or as an
  agent's mention, where Ghostty types it bare: the app's folder on macOS has a
  space in its name. They are on this machine even for a pane on another host,
  so the path pasted there names nothing.
- **An action on tabs, splits or the window runs the menu item that does the
  same**, so closing asks over a working agent, quitting asks over an open
  shell, and `new_tab` opens what Cmd+T does, an agent where auto-start is on.
  Only the pane the keyboard is in, or would be, can ask for one: a key the
  command line presses in a pane behind it does nothing to the window.
- **Moving a tab along its strip, stepping to the pane on one side, resizing and
  equalizing panes have no menu item.** They save what a drag would, so a pane
  never gets narrower than a drag can make it. Ghostty's pixels are points here.
- **`goto_split:next` and `previous` go in reading order**, as Focus Next Pane
  does, where Ghostty goes in the order the panes were made. A step to one side
  never wraps, so `performable:ctrl+h=goto_split:left` reaches the program at
  the tab's edge.
- **`goto_tab` past the last tab shows the last**, as in Ghostty. This app's own
  Cmd+1 to Cmd+8 do nothing past it.
- **`open_config` opens Settings**, and `reload_config` reads the Ghostty file
  again, as coming back to the app does.
- **Ghostty's default keys for these are not bound.** This app has keys of its
  own for most, which Settings lists, and one it does not list would be a
  surprise. A user's own `keybind` line is no surprise.

## Ghostty actions with nothing to do here

A binding to one of these is kept and its key does nothing, so a `chain=` after
it still lands where the user wrote it. With `performable:` the program gets the
key. A name Ghostty does not have is refused.

- **This app has one window**: `new_window`, `close_window`,
  `close_all_windows`, `goto_window`, `move_tab_to_new_window`,
  `reset_window_size`, `prompt_window_title`, `set_window_title`.
- **The window is this app's, not a Ghostty setting's**: `set_window_theme`
  (Settings has it), `toggle_window_decorations`, `toggle_window_float_on_top`,
  `toggle_background_opacity`.
- **This app has no such thing**: `toggle_quick_terminal`,
  `toggle_tab_overview`, `toggle_split_zoom`, `inspector`, `show_gtk_inspector`,
  `show_on_screen_keyboard`, `prompt_surface_title`, `set_surface_title`,
  `undo`, `redo`, `check_for_updates`.
- **`toggle_readonly`**: nothing would say why the pane had stopped typing.
- **`crash`** exists to test Ghostty's own crash reports.
- **`close_tab:other` and `close_tab:right`**: no item here closes several tabs,
  so none asks about several at once.
- **`new_split:left` and `:up`**: a split here always opens right or below.
- **`toggle_visibility` and `toggle_secure_input` on Linux**, where GPUI cannot
  hide an app and the desktop has no secure keyboard entry.
