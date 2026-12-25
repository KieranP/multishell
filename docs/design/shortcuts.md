# Shortcuts

Changing a menu command's keys in Settings > Shortcuts, and what holds the menu
bar, the panes and the text that quotes keys to one answer.

## The page

- **The page is the project pages' override table**, with a Default and a Yours
  column, picked from mockups on 2026-11-18 as it matches the other settings
  pages. Not picked: one column of keys per row with no Default column, and a
  page listing only the changes with an Add Shortcut… picker.
- **Global only.** A project has no Shortcuts page; keys are the app's, not a
  repository's.
- **Four parts, File, Edit, View and Terminal, each card a run of a menu's items
  between two dividers**, so the cards read as the menus do. 35 rows at 36 pt do
  not fit the 608 pt window, and a page is split rather than scrolled
  (settings/window-and-pages.md).
- **Only a part's first card has a heading row**, Default and Yours over the
  columns the cards below share, as their widths are fixed. Four Terminal cards
  each with a heading needed 563 pt of a 558 pt column. The row has no title,
  the sidebar naming the part, and so no (i) on Edit's keys; the owner's call on
  2026-11-20.
- **Restore Defaults sits in the page header and asks once, inline**, before
  clearing every change in every part. Not per part: a part is a fit to the
  window, not a unit anyone restores.
- **A part's sidebar row counts the commands changed in it**, so a change made
  and forgotten is found without opening every part. A command left with no keys
  by Replace counts, holding a change of its own.

## What is stored

- **One table of defaults, `ShortcutCommand` in Core.** The menus, the settings
  rows and the command line all read it, so a default changed there reaches all
  three.
- **Only changes are stored**, keyed by the command's raw value, which never
  changes, so a default a later build changes still reaches a command the user
  left alone. Blank is "no keys", the menu item staying, as the four
  blank-is-none fields read it.
- **Punctuation is spelled by name in the file**, `cmd+backslash`, so `+` never
  parts a combination and a quote needs no escape.
- **The decode drops a bad entry alone**, a second claim on keys included, the
  earlier command in `ShortcutCommand` order keeping them.
- **Where a later build's new default lands on an override, the override wins**
  and the command with the new default has no keys. The user chose the override;
  the default was nobody's choice.
- **A change binds every key afresh** and draws the menus again, so it holds at
  once in every open window. No tooltip names a key for a command with none.
- **In `config global`, a command left to a default another's change took reads
  blank, not `none`**, which would write a change back.

## Fixed, refused and taken keys

- **Undo, Redo, Find, Cut, Copy, Paste and Select All are fixed**, the owner's
  call on 2026-11-19: every Mac app gives them these keys. Their keys count as
  held, so no command can take them.
- **Fixed is not kept by the pane.** Only the clipboard four are a pane's own
  (`pane_keeps_binding`), acting on the terminal's selection
  (terminals/engine-and-config.md); ⌘F opens this app's find over a pane as over
  a file.
- **Refused, the row saying why and still recording**:
  - a key with no ⌘, ⌃ or ⌥, F-keys excepted: every text field would lose it;
  - ⌥ with a character key and neither ⌘ nor ⌃: it types a character on many
    layouts (⌥L is @ on a German one) in every text field;
  - the reserved table, `ReservedShortcut`: the quit, hide, minimise, settings,
    full screen and window or app switching keys every Mac app shares, ⌥⌘D (the
    Dock's hiding, which the WindowServer takes before a menu bar sees it), ⌘↩,
    which is also the review composer's Send, the Apple menu's, and the system's
    own hotkeys, which no menu sees: screenshots, Spaces and Mission Control,
    Finder search, VoiceOver and the Accessibility Shortcuts panel, Look Up, and
    input sources. The page cannot record those, but the command line and a hand
    edit could set them;
  - ⌃C, ⌃D, ⌃Z, ⌃\\ and ⌃[, which a pane's program needs, ⌃[ being Escape;
  - ⌃↩, alone or with another modifier, and ⌃/ alone, which the pane types
    before any menu sees them, so a menu item on them would never fire over a
    terminal;
  - ⌥ with Delete, Forward Delete, an arrow, Page Up or Down, Return or Tab and
    neither ⌘ nor ⌃: they move, delete or break a line in every text field, as ⌥
    with a character types one. ⌥Home and ⌥End do nothing there, so they are
    allowed with the pane warning;
  - ⌘., AppKit's Cancel for a sheet, an alert or a field's edit;
  - ⌘ or ⇧⌘ with an arrow or Delete, and ⌃⇧ with a sideways arrow, which every
    text field uses to move, select or delete to a line's or the text's ends;
  - AppKit's own items, ⇧⌘\\ for Show All Tabs, ⇧⌘/ for Help's search and
    ⌃⌘Space for Emoji & Symbols, which nothing of ours declares. Unproven here:
    AppKit adds them as a menu opens, so `multishell ui menu` never lists them.
- **Allowed with a warning: keys without ⌘ are taken from every pane.** The row
  says so for as long as the change stands, and names what the shell's emacs
  line editor loses where it is known, "⌃R, the shell's history search".
- **Keys another command holds ask first**: Replace leaves that command with no
  keys, Cancel keeps both as they were. The reset arrow asks the same where the
  default now belongs to another command, so no path leaves two commands on one
  key.
- **One judge**, for the page, the reset arrow and `config global`, so none lets
  through what another refuses. It is `settings::shortcuts::judge` over Core's
  `KeyCombination::refusal` and `ShortcutOverrides::command_holding`.
- **Off macOS the same judge has Linux's rules.** Held: the fixed commands'
  keys, a pane's Ctrl+Shift+C, V and A and a file tab's Ctrl+F among them.
  Reserved: F11, Ctrl+Shift+Q, Ctrl+, and Ctrl+Enter. Refused: Ctrl or
  Ctrl+Shift with a key that moves or deletes in a field, and Alt+Enter, which
  breaks a line there. Alt with a character types nothing there, so it is
  allowed with the pane warning, as Ctrl alone is; Ctrl+Shift and Super are not
  a pane's.
- **Three choices are the owner's** (2026-12-23): keys without ⌘ are allowed
  with the warning rather than refused, a bare F-key is allowed, and Restore
  Defaults is once for the page.
- **A command whose default another's change holds says so under its row**, or
  it read "Same" while having no keys.
- **An open question, a row's or Restore Defaults', ends when the overrides
  change**, as Restore Defaults or the command line can change them under it,
  and when the page goes. A click elsewhere ends a recording but not a question.
- **Keypad Enter is not recorded on a Mac**, being another key than Return; like
  any key no shortcut can be, it does nothing. GPUI names both `enter`, so a
  shortcut on Return fires on either, and only a Mac's key code tells them
  apart: on Linux Keypad Enter records as Return.

## The recorder

- **The recorder is a keystroke interceptor** (gpui's `intercept_keystrokes`),
  which sees a key before any binding does and stops it, so typing ⌘W records ⌘W
  rather than closing the window. Core's `KeyCombination::label` draws the
  page's keys as the menus do: `⇧⌘D`, or `Ctrl+Shift+D` on Linux.
- **A named key's glyph spelled as the key is that key**: `cmd+←` from the
  command line is the arrow, not a character no key types. A glyph for a key
  with no case here, ⏎ or ⎋, is refused rather than kept as a character.
- **The key is the layout's character with no modifier pressed**, as a menu's
  key equivalent matches: gpui's keystroke key, shifted back for a capital, with
  F-keys and arrows read by name (`settings::shortcuts::combination_of`).
- **On a Mac GPUI gives what Shift made, `cmd-{`, and drops Shift**, so the
  recorder looks up the key it is on in the layout in use, and a key saved with
  Shift is bound to that character too (`keyboard_layout`). Every key is bound
  again when the layout changes. GPUI's Linux platforms drop Shift the same way
  and say nothing of the layout: there ⇧ and [ records as `Ctrl+{`, which fires,
  and a hand-written `ctrl+shift+[` never does.
- **The recorder takes keys typed in its own window only**, the interceptor
  comparing window ids; a key in another window ends the recording and goes
  through, or a Delete in a pane cleared the command.

## Defaults

- **Focus Next and Previous Pane are ⌘] and ⌘[**, Ghostty's own `goto_split`
  keys and iTerm's, so they take the keys a pane already had for this. They walk
  the tab's panes in reading order and wrap, as the group pair does; a direction
  per arrow would take ⌘⌥← and ⌘⌥→ from the groups.
- **Filter Projects is ⌥⌘P**, P for projects beside the switcher's ⌘P; ⌥⌘F is
  Close Find. It opens the sidebar's field or, already open, takes the keyboard
  back to it, keeping the text. The Files panel has no such command: the quick
  switcher reaches its files.
- **Off macOS the pane and group keys are Ghostty's Linux ones**, the Mac's with
  Ctrl for ⌘ and Shift added where Ctrl alone belongs to the shell. Close Pane
  is Ctrl+Shift+W and Close Tab Ctrl+Alt+W; Split Right Ctrl+Shift+D and Split
  Down Ctrl+Alt+D; Focus Next and Previous Pane Ctrl+Super+] and [, as Ghostty's
  `goto_split`; Focus Next and Previous Group Ctrl+Alt+→ and ←; Move Tab to New
  Group Ctrl+Alt+G. Cost: GNOME's default workspace keys take Ctrl+Alt+← and →,
  so under GNOME the group pair never reaches the app.
- **Off macOS the finds are Ctrl+Shift+F, Ctrl+Shift+G for Next and Ctrl+Shift+H
  for Previous**, GNOME Terminal's keys, over a pane and a file alike: Ctrl+F is
  the shell's, and Shift is already spent on Next. One set, so a key never steps
  forward in a pane and back in a file. Close Find has no key; Escape in the
  field closes it.
- **Off macOS a file tab also takes Ctrl+F, Ctrl+C and Ctrl+A**, as it runs no
  shell to want Ctrl alone. A text field takes Ctrl+C, X, V, A and Z.
- **Off macOS the quick switcher is Ctrl+Shift+P and its Commands
  Ctrl+Alt+Shift+P**, the Mac's with Shift added: Ctrl+P belongs to the shell,
  and Ctrl+Alt+P is already Filter Projects there.
- **Off macOS New Worktree is Ctrl+Shift+N and New Project Ctrl+Shift+O**, the
  Mac's with Shift, and Open in Editor Ctrl+Alt+O. New Shell Tab is
  Ctrl+Alt+Shift+T and New Agent Tab Ctrl+Super+T: Ctrl+Alt+T opens a terminal
  under Ubuntu's GNOME and would never arrive. Full screen is F11, as in GNOME
  Terminal. Minimize, Zoom, Show Hidden Files and the themes have none, and
  Bring All to Front is the Mac's alone.

## Text fields

- **Undo and Redo are a text field's alone**, and greyed where the field with
  the keyboard has no step to take. Off macOS they are Ctrl+Z and Ctrl+Shift+Z,
  bound in a field and nowhere else, so a pane's program keeps Ctrl+Z.
- **A word typed is one step**, where AppKit takes back the whole run since the
  caret last moved: a review comment is long, and one undo would empty it. A run
  of deletions, a paste and an input method's phrase are a step each.
- **Text the app puts in a field starts a new history**, and so does a field
  that changes worktree, as the Files panel's three do. Undo in one worktree's
  filter would otherwise bring back another's.
- **A view's own keys win over a menu command given the same ones**: ⌥← moves a
  word in a text field though a hand-edited file gave it to a command. A command
  given a tab's number, ⌘1 say, has it and that tab has none.
- **A text field's and a file tab's keys are not in Settings**, nor the finds'
  Return and Escape, so no change can leave a field unable to edit or close. On
  a Mac a field has AppKit's own too, bound by hand as GPUI passes none on: ⌃A,
  E, B, F, H, D, K, T and Y, ⌘ and ⌥ with an arrow, ⌘⌫, ⌘. for Escape, and ⌃N, P
  and V and the page keys where it has lines. Cost: ⌘⌫, ⌘← and ⌘→ reach the
  paragraph's ends, not the wrapped line's.
  - ⌃Y puts back what ⌃K and ⌘⌫ took, in any field, apart from the clipboard.
  - ⇧ with a key that goes to an end keeps all that was selected on a Mac, so
    ⇧⌘→ then ⇧⌘← selects the line. Linux moves the caret's end, as GTK does.
  - The page keys scroll on a Mac and leave the caret; ⌥ or ⇧ takes it along. On
    Linux they move it.
- **Tab types a tab where Return breaks a line**: a hook script, a file list,
  the merge message and a review comment. ⇧Tab still leaves for the field
  before. In Settings ⌃Tab and ⌃⇧Tab go on and back, as in AppKit; in the main
  window those are Next and Previous Tab.
- **A one-line field reached by Tab, ⌘F, Filter Projects or the Search page has
  its text selected**, as an AppKit field does. One that already has the
  keyboard keeps its caret, and so does one whose window comes back to the
  front.
- **A right click in a field offers Cut, Copy and Paste**, on the word under it
  unless it falls on the selection. Text that takes no edit offers Copy alone.
  AppKit's other items, Look Up and Services among them, are left out.
- **A file dropped on a field types its path where it falls**, unquoted and with
  no space after, as a Mac's own fields do. Several go a line each, or a space
  apart in a one-line field. Cost: no caret shows where it will land.
- **Text cannot be dropped on a field, nor dragged out of one**, GPUI handing
  over no dragged text and offering none to another app.
- **Text selected in a field or a file tab is not offered to the Mac's Services
  menu**, as GPUI answers no request for it. Copy it first.
- **A drag held still past a field's edge scrolls its text on**, a line's height
  every 15 ms as in a pane.
- **A field's caret blinks on the terminal cursor's timing**, lit again by an
  edit or a move. Its timer runs only while the caret shows: not without the
  keyboard, behind another window, or with text selected.

## The menus

- **The menus' groups are the owner's, set on 2026-11-20**: File is New Project
  and New Worktree, the three new tabs, Open in Editor, then the closes; View is
  Agents Dashboard, the Files panel's pages with Show Hidden Files, the quick
  switcher and Filter Projects, then Theme and Enable Debug Tools; Terminal is
  the splits, pane focus, tabs, Move Tab to New Group with group focus, then the
  project's Actions where it has any. New Project's key in the state file is
  `add-project`.
- **The menus are one table, `menus`**: words, keys, whether each item can act,
  and ticks. The bar, the bindings, the tooltips, the quick switcher and
  `ui menu` read it, so none names a key another does not bind.
- **A menu's keys work wherever the keyboard is**, on the tab in view, and a
  command that opens or moves something hands the keyboard to where it ends.
  Under a sheet, or with the Agents Dashboard over the tabs, they do nothing
  rather than act on tabs nobody sees.
- **With Settings in front, Close Pane and Close Tab close Settings**, and the
  finds and the quick switcher do nothing, as they would open unseen behind it.
- **A greyed item carries an action nothing listens for.** AppKit asks GPUI
  whether an item's action has a listener each time a menu opens, which undoes
  GPUI's own `disabled`. The bar is built again as a greying or a tick changes.
- **Copy is greyed over a pane with nothing selected, and its keys then reach
  the program**, as Ghostty's `performable:` copy does: the pane listens for
  Copy only while something is selected.
- **Paste is greyed while the clipboard holds no file, text or image**, told by
  the types on it as the app comes to the front, never as the menus are drawn.
  The app's own copies count at once, and Cmd+V pastes whatever the item says.
  Cost: where another app fills an empty clipboard with this one still in front,
  the item stays greyed until the app is left and returned to.
- **The Mac's bar ends in an empty Help menu**, which AppKit fills with its
  search of the other menus' items.
- **macOS adds Enter Full Screen to View itself**, so the table leaves it out
  there and only binds ⌃⌘F, the key AppKit gives it.
- **Linux draws no menu bar.** Every item but macOS's own, Services, the Hide
  ones and Bring All to Front, is reached by its key, by the quick switcher's
  Commands, or by `multishell ui menu`, which lists them all with their keys.
- **About is the Mac's own panel, with the commit beside the build number**,
  `-dirty` where the tree was changed. Linux, and a Mac build outside a bundle,
  has no Info.plist to fill one and gets an alert: the version, and the commit
  build.rs read from git where there was one.

## Reviewed and left as is

- Filter Projects stays ⌥⌘P, the owner's call on 2026-11-20, though ⌥⌘F is the
  Mac's "go to the search field" and ⌥⌘J Xcode's Filter in Navigator. ⌥⌘F would
  mean moving Close Find off it.
- Searching a command's title opens Shortcuts' first part, File, not the part
  listing it, as a split Agents or Hooks page opens its first part.
- Keys are judged as spelled: `cmd+?` from the command line or a hand edit is
  the character ?, which a US layout types as ⇧/, so it passes where ⇧⌘/ is
  refused. Mapping it needs the keyboard layout, which Core cannot read, and on
  a German layout # is a key of its own. On a Mac the recorder writes the
  unshifted key with Shift, so the page never makes one.
- Shortcuts has no whole-page `--page` word, its four parts each having one, as
  Hooks has none (settings/window-and-pages.md).
- A ⌘ combination that is Ghostty's own pane action, ⌘K's clear or ⌘='s zoom, is
  taken from the pane without a warning: the judge is in Core, which does not
  read Ghostty's keys.
- ⌃ and a letter is allowed with the pane warning, though a text field keeps its
  own emacs key: the issue allows it, naming "⌃R … history search".
- Unproven: that holding keys just recorded, ⌘W say, lets the key's repeat reach
  the menu once the recorder has gone. Holding a key cannot be driven here, and
  the fix, committing on the key's release, would go untested.
- Unproven: F11 for Show Desktop and ⌃F1 to ⌃F8 for keyboard navigation, which
  some Macs turn on, are not reserved; whether they are on by default varies by
  machine.
- A bare F-key stays allowed though F5 is completion in a text field: few use
  it, and F-keys are the one no-modifier key the issue keeps.
- Unproven: that on a non-Latin layout, Russian say, ⌘ and the K key records as
  ⌘к, which might never fire. Switching the layout in a test would change the
  account's input sources.
- Unproven: why the system owns ⇧⌘N. The refusal says only that macOS keeps it.
