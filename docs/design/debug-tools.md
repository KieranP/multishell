# Debug tools

What View > Enable Debug Tools measures, how, and why. They are for finding
where sluggishness comes from, in every build.

- **The toggle is runtime state, not a preference.** On, an idle app spends
  about 1% of a core in a debug build against 0.1% off, and answers a timer up
  to 60 times a second, panel closed or not, so the Frame Rate tile has the
  minute before it opened. So it never outlives the launch it was turned on in.
  Off, all that is left is two lookups a draw and one add a batch of file
  changes.
- **The longest frame is how long the main thread takes to answer a timer**,
  plus one 60 Hz frame: a busy main thread answers late, which is what sluggish
  feels like. Frames per second counts the window's own draws. Neither asks for
  a frame, so an idle app stays idle, and a second in which nothing drew has no
  frame rate rather than a zero.
- **A second is judged by its longest frame, not its count.** 60 fps is smooth
  on a 60 Hz display and half speed on a 120 Hz one; a 50 ms frame is a hitch
  and a 100 ms one a stall on both.
- **A timer the system fires late is not a stall.** macOS holds back the timers
  of an app out of sight, so the wait is counted from when the timer fired on a
  background thread, not from when it was due.
- **Every git, `gh` and `circleci` run is timed on the machine that ran it**,
  `gh` and `circleci` always on this one, by the process that starts it. It is
  named with its program, so the CLI Activity table says which tool ran, and
  told to the app in the next second's answer. A daemon records from an app's
  first ask until the tools go off or the app goes. A run still going is shown:
  a git hung on a dead mount stays running.
- **A run is named without its values**: git by its subcommand and flags, the
  others by their first two words, so two branches' reads count as one command.
- **A slow host holds up no sample.** Each is asked again only once it has
  answered, and what it tells goes in the next sample.
- **Memory and CPU are `proc_pid_rusage`'s** on macOS: the footprint Activity
  Monitor's Memory column shows, and CPU time in mach ticks, not the nanoseconds
  the header says. A tick on Apple silicon is 125/3 ns, so read as nanoseconds
  it is nearly 42 times short. On Linux the footprint is `RssAnon`, `RssShmem`
  and `VmSwap` together, the pages no file could give back.
- **Panes are matched by the program in their pty**, which the daemon started
  and so can name. Everything under it is the pane's. Only this machine's panes
  have processes to show: another host's run in its daemon's tree.
- **A pane opened since the last sample has no processes yet.** What the scan
  found of it lands under Other processes meanwhile, and the totals stay right,
  as they read every child of the app.
- **An expanded tab is a tree of who started whom.** Siblings go by what their
  whole tree holds, so a small shell running a large agent comes first. The
  parent is the one the scan walked down from, so the tree costs no syscall
  beyond the walk.
- **Self and Total both, so the gap is what a shell started.** A tab the scan
  could not place yet shows its terminal alone, so the rows still add up. With
  no terminal reading either it shows neither, rather than a zero that reads as
  measured.
- **Child processes means everything the app started**, git, hooks, `gh` and
  `circleci` as well as panes, so a burst of git runs shows in the totals.
- **One sample a second, fifteen minutes kept**, the spans a load average is
  taken over. Slots are counted from the first sample, so a slot holds the same
  seconds each time it is drawn.
- **A rate or a CPU share is counted over the time its samples covered**, not
  per sample. A stall holds the sampler too, and a sample it held four seconds
  holds four seconds of git runs, reports and CPU.
- **The tiles share one time axis and one pointer**, so a stall lines up with
  the git burst or CPU spike in it.
- **CPU splits by thread: main, the terminals', the rest, then children.** The
  terminals' is a thread for each local pty that reads it, and the one that
  parses what they read. The window parses a second copy of a pane and draws it
  on the main thread, so a flood of output shows in both. The rest is what the
  app's CPU leaves after the other two, so a thread that came and went between
  readings lands there. Linux keeps 15 bytes of a thread's name, so the match
  allows for a cut one.
- **State Reports, not Worker Reports**: every report on the socket counts,
  shell prompts and agent hooks as well as workers. Each is timed where its
  host's daemon settles the state, the window hearing only what changed.
- **The quick stats are a view beside the sidebar, not inside it.** GPUI draws a
  view again with anything inside it, so each second would redraw every row. The
  window keeps the sidebar's last drawing until the window's own view, a list
  the sidebar is handed, or the sidebar itself changes. What the sidebar reads
  from elsewhere must therefore notify it or refresh the window. With a screen
  reader on the sidebar is drawn each second too, as GPUI leaves a kept drawing
  out of what the reader is given.
- **Pause holds the panel, not the sampling**, so a slow second can be read
  while the sidebar keeps counting, and resuming shows the seconds paused over.
  Memory Breakdown holds with it, its tabs as they were.
- **A git run's memory and CPU are read as it exits**, while it is a zombie and
  before tokio reaps it: most runs finish between two samples, and no scan ever
  sees them. It is git's own lifetime peak footprint and CPU time, its children
  left out, and read only while something records, so no other run pays the
  syscalls. The CPU counts in the sample it ended in, less what a scan already
  counted, and only for this machine's runs.
- **On Linux a run's peak is read while it runs**, every millisecond at first
  and then less often, 50 ms apart at most, since the kernel drops it at the
  exit. `wait4` would give one after it, but Linux carries a process's size
  across the exec into that figure: `git --version`, 3 MB, read 205 MB started
  by a process of 200 MB, and the app is such a process. Cost: a run over within
  a millisecond or two has no peak, and one that grew just before its end reads
  low, 1% for a 79 ms `git hash-object` of 60 MB. It counts mapped files, as the
  app's own peak there does.
- **A sample begun before a stop lands nowhere.** Turning the tools off drops
  the task that is taking it, so off, or off and on, never lets the last run's
  numbers into the next.
- **A tab's terminal counts in the tab's row, taken out of the app's.** Both
  copies of a local pane's screen and scrollback, the window's and the daemon's,
  sit in the app's process, so both count; a remote pane has the window's alone.
  libghostty-vt reports each one's page and image bytes.
- **Each copy of a terminal is read on the thread that owns it.** The read walks
  every page, so it runs once a sample and only while the tools are on. The
  daemon waits a quarter second for a session that is held up, then leaves its
  figure out.
- **The app's row stops at zero.** A terminal's page counts at its full
  allocated size, so the terminals can read more than the footprint holds. The
  Total row stays the footprint and children as measured.
- **File tabs share one line, counted from the text and pictures they keep**
  (files/file-tabs.md), and it comes out of the heap, since malloc holds them.
  All changes tabs count in it too (files/all-changes-tab.md). An image counts
  at its decoded size, the one copy that is kept. What drawing a row adds is not
  in it.
- **Freed memory stays in the footprint until macOS wants it**, so closing a tab
  leaves its terminal's pages counted until the next tab reuses them. Not a leak
  (develop/memory.md).
- **A process that leaves the app's tree leaves the totals.** The scan walks
  down from the app, so a daemon that double-forks, or anything reparented to
  launchd, stops counting though the app started it.
- **The scan asks the kernel for each process's children** on macOS, 8 to 36 µs
  a call, where reading the whole table took up to 4 ms. Linux lists children
  only by reading `/proc` whole, so there it is one pass a sample. An
  interpreter's arguments are read only to name its script.
- **Memory is RAM and GPU together, and the caption says so.** On Apple silicon
  the GPU draws from the same RAM, and the footprint counts both. The window
  draws every pane into the same buffers, so only the app's row splits GPU out,
  as a whole.
- **The charts are paths in the window's own pass**, which GPUI tiles and draws
  beside its quads with no buffer of their own, so opening Debug Info takes no
  second window-sized texture.
- **A chart's points are worked out once a sample, not once a draw**: every
  pointer move draws all twelve again.
- **A table's rows are worked out once a sample too**, and a header's click only
  sorts them again. Each table is told as plain rows in the words it shows, and
  one view draws all four, so they cannot drift apart.
- **Sorts and opened rows last until Debug Info is shut.** Each table opens at
  its largest total, the row worth reading.
- **Memory Breakdown is the last second's, whatever the range**, so its caption
  names no range. The other three add up the range.
- **Debug Info redraws once a sample, and those are draws of the window**, so
  with it open an idle app's Frame Rate reads 1 fps. Paused, no sample redraws
  it.
- **A figure with no reading shows a dash and a gap in its chart**, never a zero
  line, as on Linux, which counts no process's wakeups.
- **The command line reads the live history, not the paused panel**, so a
  script's samples run on while someone holds Debug Info still. With the tools
  off a reading is refused rather than answered empty.
- **`debug samples --summary` weighs each mean by the seconds its samples
  covered**, as a slot weighs its rates, so a held sample counts for the seconds
  it held.
- **Git runs are also kept one by one, the newest 1,000**, each with the sample
  it ended in and its host: the tallies add runs up per command and lose which
  one was slow. A burst of status reads is hundreds.
- **A mark goes into the next sample and, on macOS, to Instruments**, under
  Points of Interest for the subsystem `io.multishell.app`. With the tools off
  it goes to Instruments alone, and the answer's sample is null. Linux has no
  one timeline to send it to.
- **The app keeps the newest 1,000 lines it logged**, its own daemon's among
  them, for `debug log`. They go to standard error too, which no one reads of an
  app opened from the desktop, and neither system's log tool is asked, so both
  answer alike. Another host's daemon logs on its own host. Each line is
  numbered, as a follower could not tell a line said twice from one it has read.
- **Each OSC 7501 status report is in that log**, without its message, which is
  the user's own work. The reports have 1,000 lines of their own, as a busy
  agent's would push every other line out, and skip standard error.
- **A Ghostty config line whose value this app does not take is logged once**
  until it changes, valid in Ghostty or not. A key this app never reads is not.
- **The banners posted are logged whether the tools are on or not**, the newest
  50, since the notification centre says nothing of a banner once shown. Only
  the newest about a pane or worktree can still be up, the centre having
  replaced the rest, so `debug notifications` reports only that one as standing.
- **The Multishell row opens into what its footprint holds**, read in the app
  about itself each sample: GPU, the heap in use with the file tabs taken out of
  it, the freed heap malloc keeps, and libraries, stacks and other as the rest.
  Its tabs' terminals stay out, in their tabs' rows. Linux tells neither the
  GPU's pages nor malloc's from any others, so there the row opens into the file
  tabs and the rest.
- **A terminal's memory can count twice** where malloc holds it: it is in the
  tab's row and in the app's heap, and the rest shrinks by as much, to zero at
  worst.
- **GPU is the kernel's graphics ledger and the dirty pages tagged IOSurface.**
  The ledger counts graphics memory that is not mapped in as well. Without it,
  the pages tagged IOAccelerator stand in.
- **The heap is malloc's dirty pages by VM tag, freed ones included**, and
  malloc says how much of that is in use. Each part is capped at what the ones
  before it left, so the parts add up to the row though the readings come a
  moment apart.
- **The region walk steps over submaps.** Entering the shared library cache, one
  submap of thousands of regions holding a few MB, made it 15 times as long in a
  probe, 31 ms against 2. What is skipped lands in the rest. Ours takes 3.4 ms
  in a debug build.
- **CPU Breakdown nests threads under the CPU tile's groups**, not under one
  another: macOS records no thread starting another. Nor can the terminals'
  split by tab: one thread parses them all, and the ones reading them share a
  name and so a row.
- **The tiles run from the most telling of a slow app to the least**: frame
  rate, CPU, memory and memory pressure, then wakeups and disk, then the app's
  own work, then the leak signs, and peak memory, history, last.
- **Disk, wakeups and peak memory are the app's own.** Disk counts what reached
  the disk, not what was written to its cache. Linux counts no process's
  wakeups, so there they are missing, and its peak is the largest resident size,
  mapped files included, as it keeps no peak of the private pages.
- **Threads are read by the process's own list**, each one's CPU and its name.
  Rust names the first one `main`, which is how macOS's is told; on Linux its id
  is the process's.
- **Memory pressure is the system's level, polled each sample** from the
  `kern.memorystatus_vm_pressure_level` sysctl. Linux has no level, so it is
  read from the last ten seconds' stalls in `/proc/pressure/memory`: a warning
  once some task waited 7% of them, critical once every task waited 10%.
- **A save is timed from the encode to the write**, the hop back to the main
  thread left out. A save a later one overtook wrote nothing and is not counted.
  File events are counted, not timed: what they start awaits git, which CLI
  Activity times.
- **Wakeups are the interrupt count, package idle drawn inside it.** XNU adds a
  package idle wakeup only where it has just added an interrupt one, so the two
  summed counted those twice.
- **A figure the system will not give is missing, never zero**, in a sample and
  in what `debug samples` and `debug memory` print.
- **File events are the folders the watcher reported changed on this machine**,
  counted by the daemon since it started. The app takes the difference, so a
  missed answer puts two samples' events in the next.
- **`debug scroll` turns the wheel inside the app**, through the window's own
  dispatch, so a scroll can be timed with no hand on the trackpad and no
  permission to drive the desktop. The event takes a real one's path from there
  on. The system handing the app the event is not in the time.
- **The wheel turns by the clock, 125 times a second**, not once a frame, so a
  slow frame costs a bigger jump, as under a real finger, and every run covers
  the same distance. Turned once a frame it would also stay at the 30 frames a
  second GPUI gives a window not in front, which only a fast wheel lifts.
- **A frame's time runs from the window being asked for it to being asked for
  the next.** A refresh nothing was drawn for is no frame, so a wheel moving
  less than a terminal's row misses none. The refreshes missed are counted over
  the whole run, since a late frame's next comes early. A display of variable
  rate tells only its fastest, so at a slower rate, or in Low Power Mode, every
  frame reads as late.
- **It needs no debug tools**, whose own work would be in the figures. The draws
  are counted from the first scroll on.

## Reviewed and left as is

- **A missed activity reading counts two samples' disk and wakeups in the next**
  (bug hunt, 2026-11-20): a slot sums its samples, so its rate is right; only
  one sample's own figure doubles, and the read almost never fails.
