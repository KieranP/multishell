# Running the tests side by side

`make test` builds the test programs with cargo, then `scripts/run-tests.py`
starts them side by side, a program for every three cores. Cargo runs them one
after another, each waiting mostly on processes and timers.

- **Measured on 2026-12-30, a 12-core Mac, 7,279 tests**: 161 s with cargo's
  order before the changes below, 50 s now.
- **`cargo-nextest` 0.9.155 took 93 s on the same tests.** It starts a process
  for each one. It also cannot list the web view tests, which have a runner of
  their own.
- **More at once gains nothing.** All 37 together took as long as four, and
  three tests failed. Nor did 24 threads in each program help, and one failed.
- **Two test threads a core in all**, shared between the programs. With a thread
  a core in each, a run took 3 s less and a few tests ran out of time.
- **The longest programs start first**, by the times the last whole run left in
  `target/test-times.json`. One started last would run on alone.
- **A program's output is printed whole as it ends.** Ctrl+C names the programs
  that were under way, which is where to look for a hang.
- **Each program has a session of its own, with no terminal.** An interactive
  `dash` in a test took the terminal from another, and SIGTTIN suspended the
  whole of `make test`.
- **Under six cores they run one at a time**, each with a thread a core, which
  is the load cargo's own run puts on a small CI machine. A container's share of
  the host's time counts, not the cores it is shown.
- **A run has a temporary folder of its own, deleted at its end.** Some tests
  end while a daemon still holds its scratch folder, and each run used to leave
  about 40 behind.
- **Ctrl+C kills what the tests started too.** Those are in groups of their own,
  and a fake `gh` waiting for its test to let it go once ran on for good.
- **`TEST_PROGRAMS_AT_ONCE=1 make test` runs them one at a time**, for a machine
  in use or a test that fails only under load.

## What made tests slow

- **macOS checks each new program before its first run**, which took a new
  script 70 to 270 ms against 14 ms after. `write_script` writes the body in a
  file beside a hard link to one runner, already checked: 3.5 ms. A test that
  moves, copies, writes over or changes the mode of its script uses
  `write_standalone_script`.
- **A flush to the disk holds up every test**, since macOS empties the drive's
  own cache. The test git has `core.fsync=none`, and the shell integration's
  files are not flushed, as the daemon compares and rewrites them at each start.
- **A script left waiting holds its test's runtime open.** One test removed the
  scratch directory before its script saw the file that let it go, and took the
  script's whole 30 seconds. Wait for the script to say it has gone.
- **A test that only fails under load has an order it takes for granted.** Text
  printed before a test attaches is in the snapshot, without its prompt marks
  and cut at the screen's width, and a short read can finish before it is looked
  for. Put a `sleep` where the other order would come from, see it fail, then
  accept both.
- **A `sleep` or a grace waited out costs little here**, as other tests run
  meanwhile. Processor time and the disk are what they share.
