# Continuous integration

`.github/workflows/ci.yml` runs on a push to main and on a pull request, so a
branch with no pull request goes untested.

- **macOS runs on GitHub's `xcode-27` image**, a preview, for the toolchain
  development uses. Nothing builds with Xcode 26, though COMPAT.md names it as
  the floor.
- **Linux runs in the image `Scripts/linux-run.sh` uses**, built from
  `Scripts/linux/Containerfile` on each run, so a Linux failure can be repeated
  on a Mac. The runner is x86_64 where a Mac's container is arm64.
- **As a plain user there, as in the container here**: root reads a file whose
  mode refuses it, so the tests of a refusal would pass by.
- **Both run `make test` and `make lint`**, lint after a failing test too, so
  one run reports both. Zig's version is read from the Containerfile.
- **Rust is the newest stable**, as the Linux image has, so a new release's
  clippy can fail a change that did nothing wrong.
- **Both then run `make release`**, macOS checking the bundle's seal and Linux
  the desktop entry. Tests and lint build only debug, and code for a release
  alone would otherwise never be compiled. The bundle is signed ad hoc: the
  workflow has no secrets and imports no certificate. Nothing is uploaded.
- **A cache holds the built dependencies, libghostty among them**, keyed by the
  Rust version, `Cargo.lock` and the Containerfile. The workspace's own crates
  are left out: they are most of `target`, and a checkout dates every file now,
  so Cargo builds them again anyway.
- **It has no fallback key.** A build on an older cache would save both sets of
  dependencies, growing at each change. A new `Cargo.lock` costs cold builds
  until it reaches main.
- **Only a push to main saves one**, which pull requests restore: GitHub evicts
  the least recently used past 10 GB a repository.
- **The Metal toolchain is downloaded whatever the cache holds**, as GPUI's
  build script fails without it whenever Cargo runs it.
- **The job named `test` passes only when both systems did**, main's ruleset
  requiring that name. It runs on `always()`: a skipped required check passes.
- **A step that writes a command's output to `$GITHUB_OUTPUT` assigns it to a
  variable first.** A failing script inside `echo`'s `$(...)` leaves the step
  green, which once gave the build an empty Zig version and cache key.
