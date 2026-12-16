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
- **A shape of a few separate boxes is painted as boxes, and any other as one
  mask.** Boxes that cross would lay a faint colour on twice where they meet.
  Shades have to be boxes: on Linux GPUI corrects a mask's coverage for text
  contrast, which would turn a 25% shade into some other one.
- **A mask is drawn once per cell size** and kept by the pane, and its pixels are
  kept in GPUI's atlas, which every pane of that size shares.
- **Underlines are drawn under the text and a strikethrough over it**, as in
  Ghostty, so a coloured underline leaves descenders readable. A line runs
  through blanks and wide characters in one piece. Dotted, dashed and curly ones
  repeat by cell instead, and meet at the edges.
- **Where the lines go comes from the font's file**, which GPUI does not pass on.
  The bundled font is read at once. Another family is looked for off the main
  thread, since that opens every installed font, and its lines move once it is
  found. A font that gives no answer gets Ghostty's estimates.
- **A block cursor goes under the text and the others over it**, one device pixel
  thick. A bar straddles the edge between two cells.
- **`minimum-contrast` leaves picture characters alone**, as in Ghostty, or a
  Powerline arrow would stop matching the bar it ends. Their underlines still
  get it.

## What a paint costs

A screen is painted in four GPUI layers: backgrounds, lines under the text, the
characters, and lines over it. Without layers GPUI compares each glyph with
everything painted before it to settle which is on top.

Processor time for one 200 by 60 screen, release build, median of 400 paints on
one Mac. `how_long_a_full_screen_takes_to_paint` measures it, and is ignored in a
normal run.

| Screen                | From the font, no layers | Now     |
| --------------------- | ------------------------ | ------- |
| Plain text            | 3.31 ms                  | 1.39 ms |
| Box drawing           | 5.94 ms                  | 1.35 ms |
| Blocks and braille    | 6.47 ms                  | 1.77 ms |
| Underlined text       | 8.01 ms                  | 1.44 ms |
| Curly underlined text | 7.16 ms                  | 2.63 ms |
