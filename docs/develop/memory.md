# Memory

How to measure what the app holds, and what macOS does that misleads. The
figures here are of probes, not of the app. What Debug Info shows and why is in
design/debug-tools.md.

## Measuring

- **The footprint is RAM and GPU together.** It is `phys_footprint`, the figure
  Activity Monitor's Memory column and Debug Info show. On Apple silicon the GPU
  draws from the same RAM, so a Metal texture or IOSurface counts like a malloc.
- **`footprint -p <pid>` splits it by category**, `vmmap -summary <pid>` adds
  the malloc zones with what is allocated against what is held free, and
  `heap <pid>` counts live blocks by size. A leak shows as a count that does not
  return to its baseline after the thing is closed. Rust's blocks have no class
  name, so `heap` says less of them than of AppKit's.
- **Compare totals, not GPU categories.** The same render targets read as
  `IOSurface` in one run and as `Owned physical footprint (unmapped) (graphics)`
  in the next. The kernel's graphics count, `ledger_tag_graphics_footprint` in
  `TASK_VM_INFO`, saw 2 MB of a probe's 95 MB of targets.
- **For stacks, launch the binary with `MallocStackLogging=1`**, not through
  `open`, which passes no environment. `malloc_history <pid> -allBySize` lists
  every allocation, freed ones included, and `-callTree -invert` the live ones.
  The logging itself cost about 64 MB in one run, shown as
  `Performance Tool Data`.
- **Measure a release build**, on a scratch home, as it would otherwise open the
  installed app's state.
- **Read after the first minute.** A launch peaks above where it settles, and
  malloc can hold a large freed block, shown as `Malloc Large (empty)`, for a
  minute or for the whole run.
- **A window never shown has no drawables**, so an unattended run on macOS reads
  low. Measure with the window on screen, as a person would have it.
- **A window that draws holds GPUI's three drawables**, each as large as the
  window, 16 MB on the display measured. Two would save 12 to 18 MB, but fast
  scrolling looked less smooth, and two zooms in 23 froze part way for about a
  second, once waiting for a free one.
- **A window at rest for two seconds keeps the one it shows.** Changing the
  layer's `drawableSize` and setting it back drops the others, 33 MB, where a
  lower `maximumDrawableCount` drops none. In a probe the next frame took 2.1 to
  2.5 ms more, the two after it about 1 ms each, and none waited. The window
  server went on showing the last frame, asked for the layer at once, 50 ms and
  a second later. GPUI shows some frames again without drawing the root, as
  after fast input, and buffers made for those stay until the next draw.
- **Metal's driver takes about 114 MB for itself** on the first render pass, in
  4 MB blocks, whatever the window's size or what is drawn. It goes about 1.1 s
  after the last GPU work, so one frame a second keeps it and the drawables. An
  offscreen probe on an M3 Pro showed it. An idle shell in view held 189 MB
  while each blink of its cursor drew the window, and holds 60 MB now that none
  does. A new repeating redraw, however small, brings the 114 MB back.
- **The debug tools keep it there.** They sample each second and the sidebar's
  figures redraw, with Debug Info closed too. Turn them off, wait two seconds
  and use `footprint` for what an idle app holds.
- **A probe outside the app isolates a cause.** A bare AppKit window of
  2056×1237 pt holds 17 MB and no GPU memory.
- **Drive the app with its own build's helper** (build/verifying-a-change.md):
  `tabs open`, `debug tools on`, `debug info show`, then `debug samples` and
  `debug memory` for the readings, and `info` for the pid to hand `footprint`.
  `debug mark` before a step prints the sample it lands in.
- **On Linux**, Debug Info's figure is the anonymous and shared memory of
  `/proc/<pid>/status`, with no GPU in it, so the two systems' figures do not
  compare.

## Freed memory is kept, not leaked

- **macOS 27's malloc keeps freed pages until memory pressure.** In a probe,
  freeing 98% of 30 MB of 16 KB to 256 KB blocks left the footprint at 31 MB for
  three minutes, and `malloc_zone_pressure_relief` returned nothing. Of 4 KB
  blocks, half came back.
- **So open and close the thing twice.** The second round shows whether the
  pages are used again: a footprint that stops growing is a cache, one that
  climbs each time is a leak.
