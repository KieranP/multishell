# Measuring speed and memory

`scripts/measure.sh` measures a built app, or two in turn, for BENCHMARK.md.
memory.md says what misleads in a footprint.

    scripts/measure.sh run this=COPY/Multishell.app other=OTHER/Multishell.app
    scripts/measure.sh tables

`run` prints the tables at its end. `tables` prints them again from the newest
pass of each label, so two builds may also be measured by a command each. Every
raw reading stays in `.build/measurements/readings.jsonl`, a JSON object a line
with its time, the pass, the build, the machine and the load average. Later
passes only add to it.

## Before a pass

- **Build a release, and copy it.** The script refuses a bundle with the
  installed app's id, whose preferences it would share, and prints the two
  commands that give a copy its own.
- **Leave the machine alone, unlocked.** The app takes the keyboard at each
  launch, and one behind another app draws less. A launch whose window cannot be
  brought to the front is reported and not measured. Above the table is the
  count of readings taken after another app came in front.
- **Let nothing else run.** Before each launch the script waits up to five
  minutes for the load average to fall under `--load-limit`, 2.5 by default,
  then gives up with status 75. It cannot see a build that starts during a
  launch, the longest of which takes a minute and a half.
- **`--small` tries the script itself** over a fixture of 600 files. Its figures
  are kept apart from the full ones, and are not for the record.

## How a pass goes

- **Each run is four fresh launches of each app**, the apps in turn and never
  together. Each launch has a new empty home under `/tmp`, reached only by the
  app and its helper's socket. The repositories are shared, so both apps read
  the same files. `--launches` picks some of the four.
- **`--runs` is 5 by default.** A table gives the median and the worst, and less
  is better in every row. Making the repositories takes a minute, and a run of
  one app took about two in trials over the small fixture, so five runs of two
  apps are 20 to 25 minutes, and more where the load average is slow to fall.
- **The full fixture is 480 MB**: a repository of 60,000 files with one of
  16,000 lines, one of 400 changed files, one of 150 worktrees, and 200 MB to
  print. The long file is just under the 1 MiB past which either app shows a
  notice in place of its lines.
- **A launch that does not get through is reported and the pass goes on**, which
  then ends with status 1.
- **Every request goes straight to the helper's socket.** Starting the helper
  for each would add its own launch to every time.
- **The terminals run a shell with no startup files or history**, or a program
  given as the tab's command. Nothing is typed.
- **The script ends the app it started, then what is left of the processes under
  it**, and removes its own folder in `/tmp`, also when interrupted.

## What each row is

- **Launch** ends when the app answers with its main window. The first launch of
  a pass reads the bundle from disk, so it is often the worst.
- **Coming to the front.** An app started this way may stay behind the others,
  so the script shows Settings and closes it again, which brings either app
  forward. What that leaves in memory has a row, and is in every later one of
  that launch.
- **Idle CPU** is over 10 seconds, once the app has used under 3% of a core for
  a second. It is the app's own process: not the shells, git, or the window
  server's part in drawing.
- **The quiet agent at work** prints nothing, so the row holds what its turning
  dot costs beside the shell in view.
- **The agent at work** redraws a status line ten times a second inside mode
  2026's marks, and its state goes from running to idle and back once a second.
- **Saves** are the times a JSON file in the state folder was replaced, looked
  for every millisecond. An app that keeps a width in its preferences has none
  for it, and the system writes those from a process of its own.
- **Written and read** are the bytes macOS counts for the process at the disk.
  60 files of 4,096 bytes written by a probe read as 245,760.
- **Printing** is timed by the program in the pane. It asks for the cursor's
  place after the last byte, so the answer means the terminal read them all.
- **The everyday rows** are two of each action a launch, each begun once the
  last is at rest. A file's ends when its text can be found, a tab's when the
  shell's prompt is in the pane, and any other when the app answers.
  BENCHMARK.md lists them all, slow or not, so that later builds can be
  compared.
- **CPU rows** run on until the app is at rest, so they hold the drawing and
  highlighting that follow the time in the row above.
- **Scrolling** needs `debug scroll` (helper.md). An app without it has no
  figure, and the other's is set against the display's refresh, which has a row.

A debug build says little of printing. Ghostty is optimized in it, but our own
code between the pty and the screen is not.
