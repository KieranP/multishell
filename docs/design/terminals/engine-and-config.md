# Engine, input and Ghostty config

The embedded engine, how input reaches it, and what of a user's Ghostty config
it reads.

## The engine and the user's config

- **One terminal engine, libghostty-vt, named outright.** It parses what a
  program writes and encodes keys and the mouse. The pty is the daemon's and the
  drawing is the app's, through GPUI. Cost: a pinned build that misbehaves has
  nothing to fall back to.
- **A user's Ghostty config is the middle of three layers**: this app's terminal
  defaults first, their file over them, the theme over both. So their file
  decides cursor, scrollback and padding, and cannot decide the colours the
  chrome is painted to match or the font size a settings row owns.
- **An empty value goes back to the layer below, this app's default**, not
  Ghostty's, as if no line before it had set the key. The two differ for
  `window-padding-x` and `-y`, `cursor-style-blink`, and `middle-click-action`
  on a Mac, whose defaults here are chosen for this app. Cost: Ghostty's own
  value for one of those has to be written out.
- **A user's config is read through a list of what is allowed**, not a list of
  what to refuse. The keys worth refusing are about what runs and what a window
  is, the kind a Ghostty release is likeliest to add, so a refusal list is one
  release behind where an allowance list only ever misses a nicety.
- **What is allowed is what can only draw or drive a terminal.**
- **What is left out is window chrome, which this app draws itself**, and the
  keys that would take a decision the app has already made, such as the command,
  the working directory, the environment, the theme and the shell integration.
  `env` could set a variable that names a session and so break its reports.
- **Cost: a key we have not thought about is ignored in silence**, and so is one
  this app has no use for. Only a value it does not take, on a key it reads, is
  said, in `multishell debug log` (debug-tools.md).
- **Both places Ghostty reads on a Mac are read, under both names**, in its own
  order: the XDG folder, then Application Support. `XDG_CONFIG_HOME` counts
  where it is absolute, though an app the Finder launched is not given it. Read
  again each time the app comes to the front, the file being edited in another
  app. Cost: that read is off the main thread, so a changed file reaches the
  panes a moment after they are in front. The first pane waits for the first
  read, or it would open in the defaults and change.
- **A file is read as bytes, as Ghostty reads it**, so a Latin-1 comment costs
  nothing. A byte order mark is skipped, or it would join the first key. `"?x"`
  names an optional `x`, Ghostty's reader unquoting the line before its path
  parser reads the `?`.
- **A line Ghostty would refuse costs that line, not the file.**

## Fonts

- **A terminal font picked in Settings replaces their whole `font-family`
  list**, which would otherwise trail it as fallbacks. System monospace, the
  default, leaves the family to their file. The size has no such default, so
  their `font-size` never counts.
- **A family is matched without regard to case**, `menlo` being Menlo, as Core
  Text does for Ghostty.
- **A font picked in Settings draws bold and italic too**, so their
  `font-family-bold` and its siblings count only under System monospace. Their
  other `font-` and `adjust-` keys count under either.
- **A face `font-style` names is looked for in the font files**, GPUI finding
  one only by weight and slant, and the regular face draws until it is found.
  Cost: a name for a width, such as Condensed, gets the usual width, and one for
  a weight between Regular and Medium gets Regular.
- **`font-codepoint-map` goes before the characters this app draws itself**, as
  in Ghostty, so a box-drawing character can be given to a font. One that font
  lacks is drawn as if it were not mapped.
- **What GPUI has no call for is left out.** `font-variation` and its siblings,
  as its `Font` carries no axes. `font-synthetic-style`, as it slants and
  thickens no face itself, so italic is upright in a family without one.
  `font-thicken` and its strength, as it thickens all text on a Mac by the
  text's lightness and offers no switch. `freetype-load-flags`, for want of one
  too.
- **A pane sized by the font size keys keeps that size** when the one in
  Settings changes, as in Ghostty, until the reset key takes it back there.

## Keys

- **A key the command line presses is a key event, not text**, so Ctrl+C, Escape
  and the arrows are encoded as a keyboard's would be. Its modifier keys go down
  before it and up after, as a program that hears key releases expects.
- **It is a US keyboard's key whatever the layout**, so `a` types an a on every
  one. Option is Alt there, whatever `macos-option-as-alt` says: the accents
  Option types belong to a layout.
- **Names and menu items come from one shortcuts table** (shortcuts.md); a
  shortcut in only one list was a keystroke that worked everywhere but a pane.
- **Clipboard binds stay bound**: in a pane the copy key copies the terminal's
  selection.
- **A key let go while Cmd is held is reported then.** AppKit hands that release
  to no view, so an event monitor gives it to the pane. One still missed goes up
  with Cmd.
- **On a Mac a key already down is a repeat**, as GPUI hands a held arrow,
  Backspace or Escape back as new presses. Cmd can hide a release, so the first
  press after it is one, not a repeat.
- **Keys still down as a pane loses the keyboard are released then**, before the
  focus report, as their releases go to whatever has it next.
- **Costs of hearing keys through GPUI.** The second of two like modifiers, both
  Shifts say, is not heard while the first is down. On Linux a lone modifier is
  always the left one, a keypad key is the main one, and a symbol typed with
  Shift is named by itself, `!` and not Shift with `1`, in a keybind and under
  the Kitty protocol's report of all keys.
- **On a Mac a pane asks AppKit which key it was**, by its place on the keyboard
  and with its text. GPUI gives neither with Control held, so Control+Shift+-
  sent nothing. Text typed plainly still comes through GPUI, which composes it.
  On Linux nothing else can be asked, so the text of a key pressed with Control
  is taken from GPUI's name for it.
- **The right-hand Option key is told apart**, so `macos-option-as-alt = left`
  leaves the right one typing accents. One already down as the pane takes the
  keyboard counts as the left. Unset, both are Alt on the U.S. and U.S.
  International layouts and type accents on any other, as in Ghostty.
- **`key-remap` changes keys in a pane, not in the app's menus**, which AppKit
  and GPUI match before a pane hears the key. A side named, `left_` or `right_`,
  needs the modifier heard on its own, so on Linux each counts as the left.
- **Under linefeed mode (ANSI mode 20) every CR sent to a program gets an LF**,
  Return's and a paste's alike, as in Ghostty. The host adds it, as its copy of
  the terminal is the one that knows the mode as the bytes go in.
- **Escape clears a selection even where `selection-clear-on-typing` is off**,
  as in Ghostty.

## The mouse

- **The app has no context menu over a pane.** A right click goes to a program
  that holds the mouse. Elsewhere Ghostty's `right-click-action` decides, and
  its default, the context menu, only selects the word under it. Right and
  middle clicks take the keyboard as a left one does, or a paste landed in one
  pane and the typing stayed in another.
- **A click in a command being typed moves the cursor there**, unless
  `cursor-click-to-move` is off. A shell that asked for clicks is sent the cell,
  and any other an arrow key for each character passed, so a wide one counts
  once. libghostty-vt keeps which of the two a shell asked for to itself, so the
  pane reads the prompt marks (OSC 133) as well. Cost: a pane joining a session
  partway through a prompt moves nothing until the next prompt.
- **A double click on a link selects the whole link**, and a right click does
  with the link key down. Cost: only the rows in view, for a link scrolled half
  out.
- **`focus-follows-mouse` moves the keyboard between panes only**, so a pointer
  crossing a pane never ends a rename or a find being typed.
- **The pointer is the one the program names** (OSC 22). Shift shows a text
  pointer and the rectangle keys a crosshair, over any program, as those are
  what a drag would do. A shape GPUI has no cursor for, such as `wait`, leaves
  the one before it.
- **A program holding the mouse starts with an arrow**, as in Ghostty, where a
  click selects no text. Cost: one that then names the text pointer gets the
  arrow too, the terminal library not telling that from naming none.
- **A double click is as quick as System Settings says on a Mac**, unless
  `click-repeat-interval` gives a time. Linux has no setting every desktop
  shares, so there it is Ghostty's 500 ms.
- **Four mouse buttons past forward are reported on a Mac**, as Ghostty numbers
  them, and two more only give the pane the keyboard. GPUI drops them, so an
  event monitor hears them, and a drag with one held reports no motion. Linux
  has no such monitor, so there they do nothing.
- **On a Mac a click that brings the window forward does only that**, in
  Settings too, but a pane under it takes the keyboard, or a split's other pane
  would keep it. GPUI hands that click on as any other, so the window stops it
  before a button hears it. A right click still acts.
- **A Control-click in a pane is a left click with Control**, as in Ghostty.
  GPUI makes every one on a Mac a right click, for the menu a pane has none of.
- **A trackpad scrolls a pane by the points macOS gives.** Ghostty's own app
  doubles them, by what felt better to its author, so a pane there goes twice as
  far. `mouse-scroll-multiplier = precision:2` does the same here.
- **What a trackpad scrolls past a whole row counts toward the next**, where
  Ghostty's own app drops it and a slow scroll falls behind the fingers.
- **On a Mac `copy-on-select = true` copies to the clipboard**, as a Mac has no
  selection clipboard. Ghostty's default and a blank value copy nothing there,
  so a clipboard is never replaced by a user who did not ask.

## Password prompts

- **The cursor is a lock at a password prompt**, as in Ghostty, even where the
  program hid it. Nothing announces a program that reads a line it does not
  echo, so the session's host looks for one while the pane has the keyboard. It
  looks every 200 ms, and once a second after two seconds with nothing printed
  or typed, as each look wakes a thread for every idle shell with the keyboard.
- **Secure keyboard entry goes on while a pane at a password prompt has the
  keyboard**, so no other app on the Mac can read the password. It stays off
  where `macos-auto-secure-input` says so, as accessibility and snippet tools
  need. `toggle_secure_input` holds only until the next prompt comes or goes.
- **It is one switch for the whole Mac**, so it goes off while another app is in
  front, or it would hide that app's keys from every other. It goes off too as
  the pane closes, its program ends, its host is lost or the app quits. Linux
  has no such thing, and the lock cursor there only marks the prompt.

## Input methods and wide characters

- **An input method's window goes by the text it is composing**: under all of
  it, or at the caret it asks for, counted in cells where Ghostty counts UTF-16
  units and so stops halfway through Chinese. It goes by the cursor even where
  the program hid it, as agents do to draw their own.
- **Both halves of a wide character are lit or neither is**, by its first, as in
  Ghostty: a drag or a match can end on the first alone.
- **"fi", "fl" and "st" are never drawn as one glyph**, as in Ghostty, though a
  font such as Fira Code joins them. Its other ligatures stay.
- **Composed text takes the cursor's place in the row**, as in Ghostty, shown
  over a hidden cursor too.
- **A Tab or an Escape that ends what is being composed is the input method's**
  and never reaches the program, which would complete a word or leave a mode.
- **Eisu and Kana on a Japanese keyboard go to macOS**, which switches the input
  source on them, and never to the program. AppKit spells both as Ctrl+P's
  character, which a shell takes for the last command.
- **Option with a key that types nothing goes to macOS too**, unless Option is
  Alt. On the Unicode Hex Input layout Option with 0, 0, e and 9 types é, and
  each digit alone types nothing.
- **A plain Left that makes an input method commit sends the text alone**, on a
  Mac, as the Korean input methods leave the caret where it is. The other arrows
  commit and move.
- **Text being composed goes as the keyboard moves to another part of the
  window**, sending nothing, as a click ends it. A window has one input context,
  which would bring the text to wherever the keyboard went. A text field keeps
  the text as typed, and a pane left for another app keeps it for the return.
  Linux's input methods are not told, as GPUI has no call for it there.
- **A digit or a mark an input method passes on as typed is its key**, so a
  keybind on it runs. GPUI gives it to the input method alone, and a pane asks
  AppKit which key it was. One it changes, as to a full-width comma, is text.
- **An emoji an input method commits in two UTF-16 halves is lost**, where
  Ghostty's app joins them. GPUI reads the text as UTF-8, which has no halves,
  and hands on an empty string for each, so nothing is left here to join.
- **A joined emoji takes two cells, as Unicode says**, and not two for each of
  its parts, unless `grapheme-width-method` is `legacy`. The terminal library
  starts the other way. The host's copy of the screen and the app's are told the
  same, or the program's idea of a column would not be the one drawn. Cost:
  unlike in Ghostty, a change to the key reaches the panes open.

## Colours and drawing

- **A program asking whether the terminal is light or dark is told the theme's
  answer**, not the system's, and one that asked to hear of it (mode 2031) is
  told as any colour changes, so between two dark themes it hears dark again and
  can ask for the new colours. Cost: with two apps on one session, the last to
  set a theme is the one a program hears.
- **Colours are told to a program as `osc-color-report-format` says**, by the
  session's host rewriting the library's reply, which has no setting for it.
- **A pane has its own width back once a program is done with 132 columns**, at
  each change of mode 40, as in Ghostty.
- **A program cannot stop the cursor's blink by mode 12**, as in Ghostty where
  `cursor-style-blink` is set, and this app sets it. Our own terminfo sends that
  mode with every `cnorm` and has no way back. A cursor style (`DECSCUSR`) still
  decides, as it can be put back to the user's.
- **`background-opacity` shows the app's own background through a pane**, not
  the desktop, as the window itself is opaque. So `background-blur` has nothing
  to blur and does nothing.
- **A `background-image` is drawn behind each pane, not once across the
  window**, as each of Ghostty's surfaces draws its own. It is read once for all
  of them, and again only when the file names another, so an image changed in
  place is seen after a restart.
- **`cell-foreground` and `cell-background` work for `cursor-text` and
  `selection-foreground` only.** Every theme sets the cursor's, the selection's
  and the search colours, so there the user's file never counts. Ghostty's
  former `cursor-invert-fg-bg` and `selection-invert-fg-bg` are read as
  `cell-background` for those two. Cost: a selection inverted by half, its text
  in the cell's background colour on the theme's selection colour.
- **`link`, `alpha-blending`, `window-colorspace` and `window-vsync` do
  nothing.** Ghostty's own parser takes no `link` line yet, and GPUI has no call
  for the others.
