# Drawing a pane

The characters and lines this app draws itself, and what painting costs. Newest
at the bottom.

- **Box drawing, blocks, braille, Powerline arrows and the legacy computing
  symbols are drawn by this app and never taken from a font**, whatever the
  user's font has. A font's own are sized for its line height, so they leave
  gaps in a cell of any other height. The list is Ghostty's, in `is_sprite`.
- **The shapes are Ghostty's**, ported from its sprite font. A test draws every
  one at two cell sizes and compares it with the pictures Ghostty keeps for its
  own tests, copied into `cell_sprites/ghostty_reference`. A difference of up to
  a quarter of full darkness is allowed, as the two smooth a slanted edge from
  different samples. Straight shapes come out the same.
- **The grid starts on a whole device pixel.** Cells are whole pixels wide and
  tall, so from a fractional start two neighbours would round apart at a scale
  such as 1.25 and show a seam.
- **Each glyph is painted in its own cell**, not a run at a time: GPUI spaces a
  line by the font's own advance, 7.8 pt at 13 pt, and drifts off Ghostty's
  whole-pixel cells of 8 pt.
- **A shape of a few separate boxes is painted as boxes, and any other as one
  mask.** Boxes that cross would lay a faint colour on twice where they meet.
  Shades have to be boxes: on Linux GPUI corrects a mask's coverage for text
  contrast, which would turn a 25% shade into some other one.
- **A mask is drawn once per cell size** and kept by the pane, and its pixels
  are kept in GPUI's atlas, which every pane of that size shares.
- **Underlines are drawn under the text and a strikethrough over it**, as in
  Ghostty, so a coloured underline leaves descenders readable. A line runs
  through blanks and wide characters in one piece. Dotted, dashed and curly ones
  repeat by cell instead, and meet at the edges.
- **Where the lines go comes from the font's file**, which GPUI does not pass
  on. The bundled font is read at once. Another family is looked for off the
  main thread, since that opens every installed font, and its lines move once it
  is found. A font that gives no answer gets Ghostty's estimates.
- **A block cursor goes under the text and the others over it**, one device
  pixel thick. A bar straddles the edge between two cells.
- **A symbol no chosen font has comes from JetBrains Mono, then from the Symbols
  Nerd Font**, both in the app, so a prompt's icons need no font installed. One
  a chosen font has stays in it. Any other character a font lacks is the
  system's, where Ghostty would try JetBrains Mono first.
- **A character that is an emoji by default is drawn as one** where no chosen
  font has it, though JetBrains Mono has `⚡`. A program gets the text glyph by
  sending U+FE0E after it. Not on Linux, where GPUI ignores the selectors and
  takes no emoji font by name: `⚡`, and `⚠` with U+FE0F, are text there.
- **A symbol is sized and placed to fit its cells by Ghostty's rules**, whatever
  font it is from. It may run over one blank after it, unless it follows another
  symbol, so icons in a row are of one size. The rule for each Nerd Font icon is
  Ghostty's, copied from its `nerd_font_tables.zig`.
- **A fitted symbol is drawn from its outline, as a mask**, like the shapes
  above. GPUI stretches no glyph, measures none on Linux, and refuses a font
  with no `m`, as the Symbols font is. One that fits as its font has it is still
  GPUI's to draw.
- **An emoji is as large as its cells allow and in the middle of them**, as in
  Ghostty, by asking GPUI for it at another size. Apple's emoji font does not
  draw at the size asked: a quarter larger up to 16 points, less so up to 24.
  GPUI does not say, so that curve is ours, measured on macOS 27. On Linux an
  emoji is taken to fill its font's line and advance, which is all GPUI tells.
  Cost: a font with letters and a few glyphs in colour keeps them at their own
  size, as GPUI calls every glyph of such a font an emoji.
- **So a chosen font's file is read, off the main thread, once a symbol is
  shown.** Until then GPUI draws the symbols it finds in that font, at their own
  size. Cost: those of a font whose file is not found, or is over 16 MB, stay
  so.
- **`minimum-contrast` leaves picture characters alone**, as in Ghostty, or a
  Powerline arrow would stop matching the bar it ends. Their underlines still
  get it.
- **`background-opacity-cells` fades only a background a program chose.** One
  from a selection, a match or inverse stays solid, as in Ghostty, since its
  text is in a colour picked to be read on it.
- **`window-padding-color = extend` goes up or down from a row only where a
  program coloured all of it**, and never from a shell prompt's or one with a
  Powerline arrow, as in Ghostty. A selection or inverse does not count as a
  colour, or selecting a line would colour the padding.
- **A `█` on a background counts as a background of its text's colour**, so the
  padding beside it matches it, as in Ghostty. Not where it is faint or hidden,
  which Ghostty draws in full colour.

## What a paint costs

A screen is painted in four GPUI layers: backgrounds, lines under the text, the
characters, and lines over it. Without layers GPUI compares each glyph with
everything painted before it to settle which is on top.

Processor time for one 200 by 60 screen, release build, median of 400 paints on
one Mac. `how_long_a_full_screen_takes_to_paint` measures it, and is ignored in
a normal run.

| Screen                | From the font, no layers | As drawn |
| --------------------- | ------------------------ | -------- |
| Plain text            | 3.31 ms                  | 1.39 ms  |
| Box drawing           | 5.94 ms                  | 1.35 ms  |
| Blocks and braille    | 6.47 ms                  | 1.77 ms  |
| Underlined text       | 8.01 ms                  | 1.44 ms  |
| Curly underlined text | 7.16 ms                  | 2.63 ms  |

GPUI keeps the shapes of what the last frame drew and no others, so a spinner's
few characters would be shaped at every step. A pane keeps up to 2,048
characters that are drawn a cell at a time, and drops them all at that number or
as the font size changes. Whole words are not kept: a trial of it saved nothing
more. The font is measured once for its size.

GPUI draws a window again whenever anything read while drawing it changes, and a
pane changes with all its shell prints. So the sidebar, the tab strip, the board
and the Send menu never read a pane as they draw: `OpenPanes` keeps the summary
each pane last gave and whether it has a shell. An agent at work in a tab that
is not shown would otherwise have the whole window drawn at every step of its
spinner.

A blinking cursor over an empty cell, as at a prompt, is a layer of Core
Animation's on macOS. GPUI draws the cursor lit, and the layer takes it over the
first time it goes dark; each later change shows or hides the layer and paints
nothing, where a paint of the pane presents the whole window. The pane paints
the cursor itself again as it moves, as the pane loses the keyboard, and while
the find bar, a menu or a sheet is up, since a layer is over all GPUI draws
([moving-glyphs.md](../appearance/moving-glyphs.md)).

Over a character, a picture or half of an icon, or on Linux, the pane is painted
twice a blink. A cursor that stays lit, or is out of sight, sets no timer.
Output lights the cursor and puts its next change off, but the running timer is
kept and looks again as it ends, since one started anew for each line costs
more.
