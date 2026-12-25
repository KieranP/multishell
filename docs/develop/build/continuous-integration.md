# Continuous integration

`.github/workflows/ci.yml` runs on a push to main and on a pull request, so a
branch with no pull request goes untested.

- **macOS runs on GitHub's `xcode-27` image** for the toolchain development
  uses. Nothing builds with Xcode 26, though COMPAT.md names it as the floor.
- **Linux runs in the image `scripts/linux-run.sh` uses**, built from
  `scripts/linux/Containerfile` on each run, so a Linux failure can be repeated
  on a Mac. The runner is x86_64 where a Mac's container is arm64.
- **As a plain user there, as in the container here**: root reads a file whose
  mode refuses it, so the tests of a refusal would pass by.
- **Both run `make test`, `make lint` and `make release`**, and a run reports
  all that fail. Zig's version is read from the Containerfile.
- **Linux runs the three at the same time, a machine each. macOS runs them in
  turn**: GitHub is short of Apple silicon Macs, whatever the image, and drops a
  job that none takes up within 15 minutes, so each Mac job is one more chance
  for a run to fail. A job dropped so shows no steps: re-run the failed jobs.
  https://github.com/actions/runner-images/issues/15291 follows it.
- **Rust is the newest stable**, as the Linux image has, so a new release's
  clippy can fail a change that did nothing wrong.
- **`make release` has macOS check the bundle's seal and Linux the desktop
  entry.** Tests and lint build only debug, and code for a release alone would
  otherwise never be compiled. The bundle is signed ad hoc: the workflow has no
  secrets and imports no certificate. Nothing is uploaded.
- **A cache holds the built dependencies, libghostty among them**, one for each
  job. It is keyed by the Rust version, `Cargo.lock` and the Containerfile. The
  workspace's own crates are left out: they are most of `target`, and a checkout
  dates every file now, so Cargo builds them again anyway.
- **It has no fallback key.** A build on an older cache would save both sets of
  dependencies, growing at each change. A new `Cargo.lock` costs one cold build.
- **A pull request restores main's**, and saves its own only where main has none
  for its key, as with a new `Cargo.lock`. No other branch can read that one.
  GitHub evicts the least recently used past 10 GB a repository.
- **A job that fails or is ended early saves none**, as it may not have built
  every dependency, and a cache once saved never changes.
- **The Metal toolchain is downloaded whatever the cache holds**, as GPUI's
  build script fails without it whenever Cargo runs it.
- **A lock the manifests have left behind stops a run before its tests**, which
  would otherwise rewrite it and pass on versions nobody committed.
- **cargo-deny holds the locked crates to `deny.toml`**: their licence terms and
  sources on each run, on Linux alone as it reads every system's crates.
  RustSec's advisories are for `advisories.yml`, each Monday, as a new one would
  fail a change that has nothing to do with it.
- **An action that is not GitHub's own is pinned to a commit**, as a tag can be
  moved to other code.
- **A pull request's newer push ends the run before it.** Each push to main
  keeps its own.
- **The job named `test` passes only when both systems and cargo-deny did**,
  main's ruleset requiring that name. It runs on `always()`: a skipped required
  check passes.
- **A step that writes a command's output to `$GITHUB_OUTPUT` assigns it to a
  variable first.** A failing script inside `echo`'s `$(...)` leaves the step
  green, and the build then has an empty Zig version and cache key.
