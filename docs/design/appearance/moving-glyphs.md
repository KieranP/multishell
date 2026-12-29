# Glyphs that turn or pulse

The working arc, the waiting ring and the CI running ring move for as long as an
agent or a run does. On macOS the window server moves them: the app gives Core
Animation a layer over its window and draws nothing for it. An agent at work
with nothing printed takes 0.6% of a core so, and 0.3% is the shell it runs in.
As GPUI's own timed drawing the dot alone took 4.8%, since GPUI presents the
whole window for each step. A blinking cursor is drawn so too, for the same
reason ([drawing.md](../terminals/drawing.md)).

## Who draws a glyph

A layer is over everything GPUI draws, and stays put while GPUI scrolls what is
under it. So GPUI draws the glyph itself, at 30 steps a second, while:

- **it has moved, been resized or been clipped anew in the last 200 ms**, as in
  a scroll, a sidebar resize or a row opening above it. A layer placed in one
  frame and GPUI's drawing in the next would part by a frame.
- **something is over the window**: a menu, a popover, a tooltip, a sheet, an
  alert, the quick switcher or a drag. Each says so with a `WindowCover` among
  its children. A new kind of overlay needs one, or dots show through it.
- **the window is drawn for a screenshot**, which holds only GPUI's drawing.
- **Reduce Motion is on**, where nothing moves.
- **the app runs on Linux**, where GPUI has no layer to add to.

The glyph may skip a part of its turn as one hands over to the other. A cover
anywhere counts for every window, which is simpler than telling them apart and
costs only the time it is up.

## Rules for a caller

- A glyph is known by its kind under its nearest ancestor with an id, so a row
  that shows one has an id, and no two of a kind share a row. Two that did would
  draw one glyph between them.
- A row's `opacity` does not dim a layer, so a dimmed row gives its glyph a
  dimmed colour instead, as a CI job with no page does. A tab dims only while it
  is dragged, when GPUI draws.

The system's spinner stays GPUI's: it is up for as long as a fetch takes, and
eight spokes of differing strength would need a layer each.

## Reviewed and left as is

- **GPUI's `NativeView` is not used for a dot.** It sits under GPUI's drawing,
  erases what is behind it and takes the mouse.
- **A lower rate was tried and does not do it.** The turning arc cost 4.7% at 20
  steps a second and 4.1% at 15, as the display's own ticks take about 1.6% at
  any rate. Letting them sleep between steps cost more.
