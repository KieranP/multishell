# Themes and colours

Theme files, what each key colours, the built-in themes and how a saved theme is
reloaded.

- **Themes are hex strings**, six digits or eight with an alpha (three or four
  as shorthand), so a user can write one. Cost: the window follows the theme's
  `is_dark`, not the OS mode.
- **The theme sets a terminal's search colours.** A match's text is whichever of
  background and foreground is darker, since white on yellow cannot be read.
- **That layer sits over the user's Ghostty config**, so a search colour in
  their file is read and then overridden, as their background is.
- **The debug tools split the app from its children in blue and yellow**, the
  base themes' `debug_info` series, a pair every kind of colour blindness still
  tells apart. Cost: a theme setting them close loses the split. The terminals'
  memory is the same blue paler, being inside the app's process, and the legend
  names it, so no colour carries it alone.
- **A theme file has `terminal`, `file` and `ui` sections**, so one part of the
  window is recoloured without touching the rest. A file in the flat shape
  before sections is refused with a message saying so, rather than drawn as the
  base under its own name. It is not converted, by choice.
- **Every key falls back on a base theme**, Multishell Dark or Light by the
  file's `is_dark`, never on the theme's own terminal. A key left out, of the
  wrong type or that will not parse takes the base's, so a typo costs that
  colour and a theme need write only what it changes. Cost: a theme recolouring
  its terminal alone keeps Multishell's chrome around it.
- **The built-in themes are complete JSON files built into the app**, and an
  example is a byte copy of one: what a user copies is what the app draws, every
  key in it.
- **Of the user's files with one `id`, the last by file name stands**, as a
  theme is picked and saved by its id and two would both be ticked.
- **The theme menus list every theme by name**, the user's among the built-in.
- **A key a section does not list is never read**, so a theme cannot set a
  colour nothing draws, and the examples list only what does something.
- **Some areas take another's colours where they are drawn on it**: a shown tab
  reads in `terminal_tab` or `file_tab`, whose background it joins, and the find
  bar's text sits on its `field_background`. A `tab_bar` text picked for a light
  strip vanished on a dark tab.
- **Idle's grey is the `text_tertiary` of the area it sits in**, so a light
  sidebar under a dark terminal keeps its idle dots.
- **A terminal cell takes no alpha**, so a terminal colour's is dropped; the
  focus ring, drawn over the pane, keeps its own. `cursor_text` and
  `selection_foreground` left empty leave the user's own Ghostty config, or each
  cell's colour.
- **The settings window stays out of the theme**, following the system
  appearance as a system form does. The main window's sheets and alerts take no
  colour of the theme either, but are dark over a dark theme and light over a
  light one, whatever the system says. A tooltip is the system's grey, light or
  dark by the theme, but a Files panel tab's is in the header's colours. A menu
  takes the quick switcher's colours, as a panel floating over the window does.
- **Controls inside the themed areas take the theme's colours**, segmented
  switches, menu buttons, toggles and every field's prompt among them. The
  buttons of a create or remove's pane, of the empty detail and of the pull
  request page keep the system's grey and accent, but for its merge form, which
  is a themed card.
- **A theme saved in the themes folder is drawn at once**, the folder made
  before its watch is armed, as a folder not there cannot be watched. The watch
  is this machine's own, the themes being the app's and not a host's. The panes
  keep their own copy of the colours, so a reload that changes the theme in
  force sends it again.
- **It is read 250 ms after the first event**, so a save caught half written is
  not alerted about as broken.
- **The folder is read off the UI thread, and a read overtaken by a later one is
  dropped**, or a slow read would put an older theme back until the next save.
- **A theme lives for the whole run.** Views hold it as `&'static`, so a save
  that changes one leaks the last, a few kilobytes; one unchanged is kept.
- **The examples are written again whenever Open Folder finds one that
  differs**, as a stale example hides keys. Cost: an edit made in `examples/` is
  lost, the copy to edit being the one beside it.
- **A broken theme file is alerted once, by name**, so a save elsewhere in the
  folder, fixing one of two, or saving a broken file again still broken raises
  nothing. Files are known by name, the decoder's text varying between reads of
  one file.
- **Every colour is shown as sRGB on macOS.** GPUI gives its layer no colour
  space, and macOS then takes the numbers as the display's own, so a wide
  display showed each colour more saturated than the theme names it. The app
  names the layer's space as each window opens.
- **Colours are parsed from the theme's strings on every read, not cached**, and
  a palette resolves only the colour a view asks for.
- **Ten editor themes ship beside the base ones**, each a complete file, so none
  borrows Multishell's chrome. Each takes its colours from its own source: the
  published VS Code theme for Dracula, Nord and GitHub, Atom's Less variables
  evaluated for One Dark, VS Code's built-in port for Solarized Light, and the
  palette file and style guide for Catppuccin. A role a source leaves unset
  comes from that theme's own palette. None takes Claude Code's diff colours.
- **Search text must read at 3:1 on its match** in every built-in. It overrides
  a source that fails it: Catppuccin's guide puts Text on Teal, about 1:1 in the
  dark flavours, so its own rule for text on an accent, Base, is used instead.
- **The base themes' faint tier clears 3:1 on the sidebar.** Its `text_tertiary`
  has an alpha of 0x66 in the dark theme and 0x81 in the light, every `ui` area
  alike, which gives 3.13:1 and 3.09:1. At 0x61 they would give 2.97:1 and
  2.23:1. On a selected row's wash it is 2.68:1 and 2.89:1. The file tab's line
  numbers and comments, `file` keys, have 0x61. Cost: Light's secondary and
  faint tiers sit closer, 0x99 against 0x81. Picked over raising the side panels
  alone, two faint tiers in one window, and over a key of idle's own, which
  would reverse idle's grey above.
- **The editor themes' `tab_bar.fill` is their own text, translucent**, a key
  their sources have no counterpart for: 8%, or 16% where the terminal is
  lighter than the strip and 8% came out its colour, 12% in Solarized Light.
  Their header fills, opaque in eight, would hide a tab's lit X on its hover
  wash and, where the fill matches the border, the shown tab's side. Every
  built-in's wash stands 1.1:1 off its strip and its shown tab, and the X's
  square 1.1:1 off the wash.
- **Every area a glyph lights in holds its `fill` 1.1:1 off its ground**,
  departing from three sources: GitHub Dark's sidebar fill at 13% where it was
  10%, and GitHub Light's sidebar and find bar and Solarized Light's sidebar,
  header and find bar in their own text, translucent, their source fills being
  too near the ground at any alpha.
- **A text field's selection and caret are its area's `selection_background` and
  text**, not the system accent.
- **A field shows its selection only while it has the keyboard**, where a file
  tab keeps showing its own.
- **A theme sets how big the state dots draw**, `ui.state_dot_scale`, one
  multiplier over every dot's design size, so they keep their proportions to
  each other. Built in at 1.3 (2026-11-08): at their design sizes the dots read
  too small. A scaled corner badge keeps its centre, growing evenly rather than
  all inward over the mark.
- **The dot scale is clamped to 1 to 1.4.** Under 1 the rings' minimum strokes
  fill a dot and working reads as done; past 1.4 a worktree's dot outgrows the
  sidebar's glyph column at the 10 pt UI font.

## Reviewed and left as is

- **The missing-project badge keeps its design size under the dot scale** (round
  1 of the dot scale review, 2026-11-08): it is a question mark saying the
  folder is gone, not a state or a change, and nothing beside it scales.
- **A corner badge's caller passes the scale its badge draws at** (round 2 of
  the dot scale review), as a state dot scales and another badge does not.
