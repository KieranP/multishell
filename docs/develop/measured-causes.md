# Why the figures are as they are

What was found behind the figures in [BENCHMARK.md](../../BENCHMARK.md), and
what was tried and dropped.

## Where this app takes more than 2026.12.22

- **Adding the repository of 60,000 files.** `git status` runs twice at once,
  161 ms each against about 95 ms alone. One is the new row's own, the other
  `worktrees show`'s, which has to begin after it is asked
  (design/worktrees/watching-and-status-reads.md). Someone adding a project has
  the first alone.
- **Held frames, in CPU.** They print as fast. The daemon reads the output to
  keep the session, and the pane reads it again to draw it: the daemon's share
  was 89 of 470 busy samples. The kernel's reads of the pty, 1 KB at a time,
  were 211.
- **Showing Settings, in CPU.** The window is made each time, most of it
  AppKit's work and an eighth our own drawing. It is there in 1.3 ms, against 26
  ms. Keeping it hidden instead would keep its buffers.
- **A command's output.** 1.3 ms more, unexplained. The output passes through
  the daemon and its client on the way to the pane, and the script looks for it
  once a millisecond.
- **Memory with no terminal.** GPUI draws every window through Metal, and one at
  rest keeps the buffer it shows, 16 MB. It kept all three until 2026-12-30, and
  the row read 89 MB ([memory.md](memory.md)). 2026.12.22 has none until a
  terminal is in view.
- **One save as the sidebar is resized.** 2026.12.22 keeps its width in the
  system's preferences, which the count leaves out.

## What else moves a figure

- **Opening one of the short files, or turning back to its tab**, took 1.41 s
  until 2026-12-30, and still takes 2026.12.22 1.46 s. It was Apple's git, slow
  over a file in the index's first folder (design/files/modified-and-branch.md).
  The files of 800 and 16,000 lines are in the last folder, so their rows never
  showed it, and nor did a trial over 600 files.
- **An agent printing ten lines a second** has GPUI draw the whole window for
  each line, about 4 ms of CPU with the processor clocked down, where 2026.12.22
  redraws the terminal's layer alone. The two take the same, 4.61% and 4.66%.
- **The quick switcher over worktrees** opens in 8 ms or in 38 ms, in every
  build measured since 2026-12-24, so its median jumps between the two.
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
- **2026.12.22 cannot be scrolled by a script**, so those rows have no figure
  for it. The display refreshes every 8.33 ms.

## Tried and dropped

- Shaping a line word by word, so that words already drawn are not shaped again,
  saved nothing over keeping single characters.
- A third Metal buffer prints no faster, 0.873 s against 0.877 s for the 200 MB,
  and takes 20 MB. The app has three all the same, for smoother scrolling.
- Letting the display's ticks sleep between the steps of a turning dot cost
  more, 8.5% against 7.9%.

## Measured and left as is

- **Each change copies the workspace for its save**, on the UI thread, though a
  burst writes only the last. The copy takes 23 µs with 75 tabs and 87 µs with
  900, in a release build on 2026-12-30.
- **The quick switcher folds its paths on the UI thread as it opens**: 2.6 ms
  for 60,000 and 8.7 ms for 200,000, in the same trial. The read of git's list
  that comes first is off it.
- **All changes runs git for each file it shows**, 5 to 6 ms a run and four
  files at once, and under Branch finds the merge base again for each. Opening
  it over 400 files takes 110 ms against 136 ms in 2026.12.22, which reads them
  together.
