# Terminals and shells

What another shell, a command wrapper or a change of terminal engine needs
beyond the code itself. Paths are from `crates/multishell-daemon/`.

## The terminal engine

- **There is one, libghostty-vt, in two places**: the daemon keeps a session's
  state in one and the app draws each pane from another
  (rust-daemon/overview.md). A replacement has to serve both, and must give what
  the app builds on: OSC 133 marks, OSC 7501, Kitty keys and images, a VT
  snapshot of the screen, and reflow on a resize.
- **What Ghostty's app did around its engine is ours**: drawing, key encoding,
  the config file, links, paste safety and the clipboard. A newer libghostty-vt
  can change the engine's half of one, so after moving its pin read what it says
  of each.
- **A program's queries are answered once**, by the daemon, but for the
  clipboard's, which only the app can read. The app's engine sees the same bytes
  and its other answers are dropped, or a program would read each twice.

## A shell with integration

- **Its scripts are a folder in `resources/shell-integration/`**, an init file
  that joins the others through `# include` lines. Name each in
  `src/shell_integration/scripts.rs`, with the function that makes the startup
  file, and write that file in `contents` in `src/shell_integration.rs`.
- **How it is started so only our sessions read that file** is an arm of
  `shell_start` in `src/shell_integration/launch.rs`. It must read the user's
  own startup files first and write to none of them.
- **As a login shell it runs agents' and actions' lines only if
  `command_line_invocation` names it.** Left out, they run through `/bin/sh` and
  miss the PATH its startup files give.
- **One whose syntax is not sh's needs a `leading-path` file** and an arm in
  `leading_path_statement`, as fish has, or every such line opens with a
  statement it cannot parse.
- **One that reads quotes unlike sh needs a branch in `ShellLine`**, in
  `multishell-core/src/integrations/shells/line.rs`, as fish has for `\'` inside
  single quotes. Without it a placeholder in a custom agent or editor line runs
  as its variable's name. Check that it reads `any_shell_quoted`'s spelling too.
- **It does nothing when the pane variable is unset**, since a shell the user
  starts outside the app may read the same file.
- **The scripts owe what the engine's own integration would do**: prompt marks,
  the directory report, the title, the cursor's shape, and the `sudo` and `ssh`
  wrappers. Leave out what the shell writes itself, as fish 4 does its marks and
  directory. Without them click-to-move is gone and a relative path clicked is
  looked for where the pane started.
- **It reports a command's start and end through the helper**, naming the
  program where it is one of the agents.
- **Add it to `EXTRA_SHELL_NAMES_TO_SEARCH` if Homebrew leaves it out of
  `/etc/shells`**, and give it a row in COMPAT.md's table. The picker offers
  every shell it finds, so a reader has to be told what one does not get.
- **Its generated file is parsed by the shell itself** in
  `script_tests/generated_files.rs`. Add it there. Where macOS does not ship the
  shell, a machine without it must drop the case, and the Linux container needs
  it installed, in `Scripts/linux/Containerfile`.

## A command wrapper

- **It is a function in each shell's `command-wrappers` file**, zsh's, bash's
  and fish's. Nothing holds the three to one list.
- **It is defined only where the user's `shell-integration-features` name it**,
  and stands back where they have a function of that name.
- **The bash one must run under macOS's bash 3.2** as well as a 5.
