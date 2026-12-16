# Engine, input and Ghostty config

The embedded engine, how input reaches it, and what of a user's Ghostty config
it reads. Newest at the bottom.

- **A user's Ghostty config is the middle of three layers**: this app's terminal
  defaults first, their file over them, the theme over both. So their file
  decides cursor, scrollback and padding, and cannot decide the colours the
  chrome is painted to match or the font size a settings row owns.
- **A terminal font picked in Settings replaces their whole `font-family`
  list**, which would otherwise trail it as fallbacks. System monospace, the
  default, leaves the family to their file. The size has no such default, so
  their `font-size` never counts.
- **A pane sized by the font size keys keeps that size** when the one in
  Settings changes, as in Ghostty, until the reset key takes it back there.
- **Their keybinds** have a file of their own, keybinds.md.
- **Both places the engine reads on a Mac are read, under both names**, in its
  own order. The XDG variable is not read, an app the Finder launched not being
  given it. Read again each time the app comes to the front, the file being
  edited in another app.
- **Their `config-file` includes are followed here**, in the engine's order.
  Left to the engine they would resolve from the temp directory the merged text
  is in.
- **A relative `background-image` or `bell-audio-path` is made absolute** from
  the file naming it, for the same reason: the image was looked for in the temp
  directory.
- **A line ends at `\n` or `\r\n`**, as in Ghostty. Swift reads `\r\n` as one
  character, so a CRLF file split on `\n` was one line: its includes were lost
  and every key after the first rode through the allow list behind it.
- **A file is read as bytes, as Ghostty reads it**: a Latin-1 comment made a
  strict UTF-8 read drop the whole file and its includes. A byte order mark is
  skipped, as Ghostty skips it; kept, it joined the first key. `"?x"` names an
  optional `x`, Ghostty's reader unquoting the line before its path parser reads
  the `?`; read the other way round it named a file called `?x`.
- **The merged text reaches the engine through a file under the temp
  directory**, libghostty reading config from nothing else. The file goes the
  moment it is read, so no copy of the build leaves one for another to sweep.
- **A line the engine refuses costs that line, not the file**, as in Ghostty.
  The wrapper before it refused the whole file over one complaint, which the app
  undid by blanking lines and retrying.
- **A config that could not be loaded at all is tried again** at the next
  activation or theme change. The runtime keeps the text libghostty runs apart
  from what it was offered; recording the offer first skipped every retry until
  the file changed again.
- **A user's config is read through a list of what is allowed**, not a list of
  what to refuse. The embedded build is not the Ghostty a user runs, and each
  carries keys the other lacks. The keys worth refusing are about what runs and
  what a window is, the kind a release is likeliest to add, so a refusal list is
  one release behind where an allowance list only ever misses a nicety.
- **The bump to Ghostty 0538f75 bore that out.** It brought
  `vt-window-resize-allowed`, which lets a program resize the window, and the
  key stayed out with no edit here.
- **What is allowed is families that can only draw or drive a surface**, plus a
  short list named one at a time. A family also carries a rename, so a limit key
  that was split in two keeps every spelling whichever build is pinned.
- **What is left out is chrome that does nothing in an embedding**, and the keys
  that would take a decision the app has already made, such as the command, the
  working directory, the environment, the theme and the shell integration.
- **Cost: a key we have not thought about is ignored in silence**, and nothing
  says which lines of a user's file did not count.
- **A key the command line presses is a key event, not text**, so libghostty
  encodes Ctrl+C, Escape and the arrows as a keyboard would. Its modifier keys
  go down before it and up after: libghostty keeps the last modifiers it saw for
  the mouse, so a Cmd left held kept a link under the pointer lit.
- **Cost: a key is named by its place on a US keyboard**, so on another layout
  `a` types what that key types there. `GhosttyKeyInputControlKeyTests` runs
  only under the US layout.
- **Names and menu items come from one shortcuts table** (shortcuts.md); a
  shortcut in only one list was a keystroke that worked everywhere but a pane.
- **Clipboard binds stay bound**: in a pane the copy key is Ghostty's copy of
  the terminal's selection, and unbinding it hands the keystroke to a menu item
  with nothing to copy.
- **One terminal engine, embedded and named outright.** It owns the pty, the
  renderer and the config, so a pane's surface is Metal-backed.
- **Cost of one engine**: a pinned build that misbehaves has nothing to fall
  back to, the unfocused fade is a scrim rather than view opacity, and nothing
  tests the host against a real shell, a test's surface running `/bin/sleep`.
- **The app talks to libghostty's C API itself**, after Ghostty's own macOS app,
  built from source with our patches (develop/dependencies.md).
- **libghostty draws on its own thread**, paced to the display the window is on,
  so the view keeps no display link.
- **A command key goes to the menus before the terminal**, and is typed only
  when AppKit offers the same event again, which it does when no menu took it.
  The event's timestamp is the identity, events comparing no other way. A key
  libghostty binds goes to the pane first, which is why the menus' keys are
  unbound.
- **The app has no context menu over a pane.** A right click goes to a program
  that holds the mouse. Elsewhere Ghostty's `right-click-action` decides, and
  its default, the context menu, only selects the word under it. Right and
  middle clicks take the keyboard as a left one does, or a paste landed in one
  pane and the typing stayed in another.
- **A click in a command being typed moves the cursor there**, unless
  `cursor-click-to-move` is off. A shell that asked for clicks is sent the cell,
  and any other an arrow key for each character passed, so a wide one counts
  once. libghostty keeps which of the two a shell asked for to itself, so the
  pane reads the prompt marks (OSC 133) as well. Cost: a pane joining a session
  partway through a prompt moves nothing until the next prompt.
- **A double click on a link selects the whole link**, and a right click does
  with the link key down. Cost: only the rows in view, for a link scrolled half
  out. A triple click with that key selects a command's output.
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
- **Mouse buttons past forward do nothing**, where Ghostty reports six more.
  GPUI drops them before any view hears, and past it only an event monitor does,
  as for the keys below.
- **A click on a pane in a window not in front takes the keyboard too.** AppKit
  spends that click on bringing the window forward and never delivers it, so a
  split's other pane kept the keyboard.
- **A key pressed with Cmd is reported released as Cmd goes up**, AppKit handing
  its own release to no view. Catching it takes an event monitor, which no crate
  wraps safely. Cost: a program hears that release late when Cmd is held on.
- **Keys still down as a pane loses the keyboard are released then**, before the
  focus report, as their releases go to whatever has it next.
- **Costs of hearing keys through GPUI.** The second of two like modifiers, both
  Shifts say, is not heard while the first is down. On Linux a lone modifier is
  always the left one. A symbol typed with Shift is named by itself, `!` and not
  Shift with `1`, under the Kitty protocol's report of all keys.
- **A program asking whether the terminal is light or dark is told the theme's
  answer**, not the system's, and one that asked to hear of it (mode 2031) is
  told as the theme turns. One asking for the colours themselves gets those its
  pane is drawn in. Cost: with two apps on one session, the last to set a theme
  is the one a program hears.
- **The cursor is a lock at a password prompt**, as in Ghostty, even where the
  program hid it. The session's host looks for a program reading a line it does
  not echo, every 200 ms while the pane has the keyboard, nothing announcing it.
- **Secure keyboard entry goes on while a pane at a password prompt has the
  keyboard**, so no other app on the Mac can read the password. It stays off
  where `macos-auto-secure-input` says so, as accessibility and snippet tools
  need. `toggle_secure_input` turns it either way in a pane, and the next prompt
  to come or go sets it outright. No menu item or setting offers it.
- **It is one switch for the whole Mac**, so it goes off while another app is in
  front, or it would hide that app's keys from every other. It goes off too as
  the pane closes, its program ends, its host is lost or the app quits. Linux has
  no such thing, and the lock cursor there only marks the prompt.
- **The right-hand Option key is told apart**, so `macos-option-as-alt = left`
  leaves the right one typing accents. One already down as the pane takes the
  keyboard counts as the left.
- **An input method's window goes by the text it is composing**: under all of it,
  or at the caret it asks for, counted in cells where Ghostty counts UTF-16
  units and so stops halfway through Chinese. It goes by the cursor even where
  the program hid it, as agents do to draw their own.
- **Composed text takes the cursor's place in the row**, as in Ghostty, shown
  over a hidden cursor too. At the right edge it moves left to fit, and of text
  too long for the row the end shows.
- **An emoji an input method commits in two UTF-16 halves is lost**, where
  Ghostty's app joins them. GPUI reads the text as UTF-8, which has no halves,
  and hands on an empty string for each, so nothing is left here to join.
- **A joined emoji takes two cells, as Unicode says**, and not two for each of
  its parts, unless `grapheme-width-method` is `legacy`. The terminal library
  starts the other way. The host's copy of the screen and the app's are told the
  same, or the program's idea of a column would not be the one drawn. Cost:
  unlike in Ghostty, a change to the key reaches the panes open.
- **Colours are told to a program as `osc-color-report-format` says**, by the
  session's host rewriting the library's reply, which has no setting for it.
- **`vt-kam-allowed` lets a program stop the keyboard** (ANSI mode 2). The
  bound keys still work, and so does a paste.
- **The runtime is built on first use**, so a copy that hands over at launch
  never starts one.
- **Each pane's view holds the runtime**, so libghostty's app is freed after the
  last surface made in it. A view holding only the runtime's secure input let
  releasing the host free the app before its surfaces, a crash.
- **Copy-on-select never lands on a selection clipboard the user did not name.**
  On a Mac, Ghostty's `true` and its default mean a private selection
  pasteboard, which this app tells libghostty it lacks: every selection is
  formatted as text and HTML that the clipboard callback then drops, and nothing
  is copied. A user who writes `primary` or `both` asked for that.
