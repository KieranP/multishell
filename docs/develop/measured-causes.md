# Why the figures are as they are

What was found behind the figures in [BENCHMARK.md](../../BENCHMARK.md), and
what was tried and dropped.

## Where this app takes more than 2026.12.6

- **An agent printing ten lines a second.** GPUI draws the whole window for each
  line, about 4 ms of CPU with the processor clocked down, where 2026.12.6
  redraws the terminal's layer alone. The app draws once for each line and no
  more. A trial that kept the header's and the tab strip's drawings, and the
  shapes of characters already drawn, took 3.40 to 3.44%, against 4.15% without.
  The code that landed also measures the terminal's font once, and has not been
  measured itself.
- **Held frames, in CPU.** They print as fast. The daemon reads the output to
  keep the session, and the pane reads it again to draw it.
- **Memory with no terminal.** GPUI draws every window through Metal, and the
  window's two buffers took 32 MB. It has three since, for about 16 MB more, not
  yet measured. 2026.12.6 has none until a terminal is in view, then 33 MB. The
  heap is 17 MB here and 31 MB there.
- **One save as the sidebar is resized.** 2026.12.6 keeps its width in the
  system's preferences, which the count leaves out.

## What else moves a figure

- **A shell out of view** has every thread asleep. The file watcher's threads
  woke every half second until notify 9.0.1.
- **An idle window draws nothing**, as the window server turns the state dots
  and blinks the cursor ([drawing.md](../design/terminals/drawing.md)), and
  Metal gives back the 114 MB it holds while anything draws. An earlier build,
  which drew them itself, took 1.24% and 189 MB with a shell in view, and 8.3%
  with an agent at work.
- **A new tab** asked macOS for every font installed, 48 ms for the 2,723 on
  that Mac, until the list was kept: 182 ms to the prompt in a hidden window
  before, 133 ms since. In front it takes 64 ms, against 93 ms in 2026.12.22.
- **Making a worktree** waited for the clock's next second until 2026-12-25, as
  2026.12.22 does, so that git would trust the files' dates: anything from 60 ms
  to over a second. Dating the files a second earlier settles 2,400 of them in
  160 ms. A status read of them takes 120 ms unsettled and 13 ms settled.
- **A refresh missed as a terminal scrolls** comes and goes: three more launches
  missed none.
- **2026.12.6 cannot be scrolled by a script**, so those rows have no figure for
  it. The display refreshes every 8.33 ms.

## Tried and dropped

- Shaping a line word by word, so that words already drawn are not shaped again,
  saved nothing over keeping single characters.
- A third Metal buffer prints no faster, 0.873 s against 0.877 s for the 200 MB,
  and takes 20 MB. The app has three all the same, for smoother scrolling.
- Letting the display's ticks sleep between the steps of a turning dot cost
  more, 8.5% against 7.9%.
