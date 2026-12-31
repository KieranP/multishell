# Themes and colours

- **Themes are hex strings**, six digits or eight with an alpha (three or four
  as shorthand), so a user can write one. Cost: the window follows the theme's
  `is_dark`, not the OS mode.
- **The theme sets a terminal's search colours**, over any in the user's Ghostty
  config, as its background goes over theirs. A match's text is whichever of
  background and foreground is darker, since white on yellow cannot be read.
- **The debug tools split the app from its children in blue and yellow**, a pair
  every kind of colour blindness still tells apart. Cost: a theme setting them
  close loses the split. The terminals' memory is the same blue paler, being
  inside the app's process, and the legend names it, so no colour carries it
  alone.
- **A theme file has `terminal`, `file` and `ui` sections**, so one part of the
  window is recoloured without touching the rest. A file in the flat shape
  before sections is refused with a message, as drawn it would be the base theme
  under its own name. It is not converted, by choice.
- **Every key falls back on a base theme**, Multishell Dark or Light, never on
  the theme's own terminal: a typo costs one colour, and a theme need write only
  what it changes. Cost: a theme recolouring its terminal alone keeps
  Multishell's chrome around it.
- **An example theme is a byte copy of a built-in**: what a user copies is what
  the app draws, every key in it.
- **Of the user's files with one `id`, the last by file name stands**, as a
  theme is picked and saved by its id and two would both be ticked.
- **A key a section does not list is never read**, so a theme cannot set a
  colour nothing draws, and the examples list only what does something.
- **An area takes another's colours where it is drawn on it**: a shown tab reads
  in the section of the pane or file whose background it joins. A `tab_bar` text
  picked for a light strip vanished on a dark tab.
- **Idle's grey is the `text_tertiary` of the area it sits in**, so a light
  sidebar under a dark terminal keeps its idle dots.
- **`cursor_text` and `selection_foreground` may be left empty**, which leaves
  the user's own Ghostty config, or each cell's colour. A terminal cell takes no
  alpha, so a terminal colour's is dropped.
- **The settings window stays out of the theme**, following the system
  appearance as a system form does. The main window's sheets and alerts take no
  colour of the theme either, but are dark over a dark theme and light over a
  light one, whatever the system says. A menu takes the quick switcher's
  colours, as a panel floating over the window does.
- **Controls inside the themed areas take the theme's colours.** The buttons of
  a create or remove's pane, of the empty detail and of the pull request page
  keep the system's grey and accent, but for its merge form, which is a themed
  card.
- **`make theme-audit` draws the app all white, then all black**, and fails on a
  part of any other colour, one the theme does not reach. On the pull request
  and CI pages it lets by what is the size of a check box or the Merge button,
  which are the system's. It is no part of `make test`: it launches an app and
  takes two minutes. Run it after touching a view's colours.
- **The watch on the themes folder is this machine's own**, the themes being the
  app's and not a host's. A save is read 250 ms after its first event, so one
  caught half written is not alerted about as broken.
- **The examples are written again whenever Open Folder finds one that
  differs**, as a stale example hides keys. Cost: an edit made in `examples/` is
  lost, the copy to edit being the one beside it.
- **A broken theme file is alerted once, by name**, so fixing one of two, or
  saving a broken file again still broken, raises nothing. Files are known by
  name, the decoder's text varying between reads of one file.
- **The app names its layer's colour space as sRGB on macOS.** GPUI gives the
  layer none, and macOS then takes the numbers as the display's own, so a wide
  display showed each colour more saturated than the theme names it.
- **Colours are parsed from the theme's strings on every read, not cached**, as
  a view asks for only a few.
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
