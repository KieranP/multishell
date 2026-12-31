# multishell-test-support

The harnesses the test suites share: scratch folders, shells, waits and stand-in
programs. Other crates link it for their tests alone, so it never ships.

## What it leaves out

It depends on no other crate of ours, so the lowest of them can use it. None of
its harnesses touches the account's own home, history or startup files: an
interactive shell under test once rewrote a developer's history. What only one
crate's tests need stays with that crate.

## Main modules

- `scratch`: a folder that goes with its test, a stand-in script and its wait
  for a file, a mode put back after, and a socket path short enough to bind.
- `shells`: a shell over a home the test owns, an empty history, and which
  shells this machine has.
- `wait`: polls for a state, in place of a fixed sleep.
- `detached`: a child in a session of its own, so the terminal cannot stop it.
- `waiting_shell`: a process to read.
- `random_seeds`: the seeds a random test runs, or as many as `RANDOM_SEEDS`
  says.
- `rerun`: the test run again in a second process, with variables set.
- `sample_pictures`: picture files that more than one crate decodes.
- `request_line`: what a client wrote to a socket, up to its newline.

## Read more

- [conventions.md](../../docs/develop/tests/conventions.md): how a test is
  written, and what it never touches.
- [verifying-a-change.md](../../docs/develop/build/verifying-a-change.md): what
  every change must pass.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
