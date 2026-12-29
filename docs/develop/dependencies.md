# Dependencies

## What the app is built on

- **GPUI draws the window** (the crate Zed extracted). It runs on macOS and
  Linux and draws its own chrome, which design/appearance/window-chrome.md
  needs.
- **The controls are ours, in `multishell-ui`'s `components`**, not gpui-kit's
  `gpui-base`. Its 1.0.0 (2026-12-14) moved to the `gpui` we use, so the types
  now mix, but it pins one exact version of it, so ours could move only when it
  does. It also brings an HTML parser, a Markdown parser and `lsp-types`, and
  whether its text input has a Mac field's keys and kill buffer is unchecked.
  Look again once it has settled, or before writing another large control.
- **libghostty-vt is the terminal**, through the `libghostty-vt` crate pinned to
  a git rev, with our own renderer, input mapping and pty. It has OSC 7501,
  per-terminal memory, OSC 133 marks, Kitty keys, find and paste safety built
  in. libghostty's own embedding API is for macOS only, and `alacritty_terminal`
  would need a fork for OSC 7501 and 133. Cost: what Ghostty's app does around
  its engine is ours to write (adding/terminals-shells-and-frontends.md), and
  every build needs Zig.
- **On macOS every build takes gpui's `test-support`**, for the
  `render_to_image` that `debug screenshot` reads: it draws offscreen, so a
  hidden window can be shot. Cost: proptest and three small crates come with it.
- **An account's name and home come from `nix`**, for the `login` a Mac pane's
  shell starts under and for a clicked `~name/` path. std's home follows `HOME`,
  Foundation's a variable of its own, and rustix reads no accounts.
- **The macOS process table comes from `sysinfo`**, Darwin's sysctl and libproc
  reads having no safe binding in libc or rustix. It has no footprint, wakeups,
  threads or memory regions, so the debug tools read those through `libproc` and
  `sysctl`. `libproc` runs bindgen, so a macOS build needs the libclang that
  comes with Xcode or its command line tools.
- **Folders are watched through `jetbrains-fswatcher` on macOS and `notify` on
  Linux.** `notify` always asks FSEvents for the watched root's own moves, which
  opens every folder on the way to each
  (design/worktrees/watching-and-status-reads.md). JetBrains' crate takes the
  flags and an event to go on from; only its stream is used. It is young, its
  first release 2026-10-09, and it panics on a path that is not UTF-8, so ours
  leaves such a folder out. Passed over: `fsevent` never frees its stream and
  hides a failed start, `fsevent-stream` and `fsevents` have had no release
  since 2022 and 2023, and `semguard-fsevents` reports no files.
- **The system's web view draws a rendered page**, and no HTML engine ships
  (design/files/rendered-tabs.md).
- **`jiff` stays on the 0.2 that gpui links**, so a build holds one.
- **Looked at and not taken, 2026-12-24.** `ashpd` would save about 30 lines of
  `settings_portal.rs`, and nobody here has a desktop's portal to try it
  against. `jsonc-parser` could edit a settings file and keep its comments,
  where design/agents/hook-files.md refuses one: a feature, should users ask.
  `proptest` would shrink a failing random run, for the cost of rewriting its
  steps; `RANDOM_SEEDS` tries more seeds instead. `cargo-nextest` was tried on
  2026-12-30 and took twice as long as `scripts/run-tests.py`
  (tests/running-side-by-side.md).
- **A dependency two crates use has its version in the workspace's
  `Cargo.toml`.** Each crate names the features it needs itself.
- **A comment above each dependency says what we use it for**, where its version
  is given.

## Licences

- **`licenses/crates.txt` is written into each bundle, not kept here**:
  `crates/multishell-packaging` asks Cargo which crates the app and its helper
  link on this platform and collects the text each was published with.
- **What is linked is `cargo tree`'s answer, not `cargo metadata`'s**, which
  counts what only a test or a benchmark turns on: 57 crates too many on a Mac
  and 75 on Linux, 2026-12-24. `cargo metadata` still says where each one is.
- **A crate published without a text stops `make test` and the bundle**, naming
  itself. Add its text to `licenses/crates/` under its name. A notice alone is
  no text. A test names a kept text once its crate is gone or ships its own.
- **`deny.toml` lists the terms and git repositories a crate may come with**,
  and CI holds the lock to it (build/continuous-integration.md). A crate under
  other terms needs them read against the AGPL before they are added. An
  unmaintained crate fails only where one of ours names it.
- **What comes inside a crate is listed by hand** in `THIRD-PARTY-NOTICES.md`,
  `libghostty-vt` above all: `nm` on the debug executable says which of
  Ghostty's C libraries the linker kept. At vt-1.1.0 those are simdutf, Highway
  and Wuffs. Moving the pin means redoing that.
- **Ghostty's terminfo entry is kept compiled**, in
  `crates/multishell-daemon/resources/terminfo/`, beside the source Ghostty
  generates for it. After moving the pin, write that source again with `encode`
  from `src/terminfo/` in the pinned checkout and compile it with macOS's
  `tic -x`; a test fails where the two differ. One format serves both systems'
  ncurses.
- **A Mac never checks the crates only Linux links**: the Linux test run and
  `make release` there do, and each stops at a crate with no text.
- **Ghostty's bash and zsh integration scripts are GPLv3 and are not shipped**;
  ours does that work (design/terminals/shell-integration.md).

## Programs it runs

- **git 2.39 or newer.** Rebase onto Base needs `git rebase --no-update-refs`
  (2.38) to ignore the user's `rebase.updateRefs`. No read keeps a fallback for
  an older git: not `-z` on `git worktree list --porcelain` (2.36),
  `--path-format=absolute` (2.31), the branch scan's upstream atoms (2.22), or
  the reflog's pre-2.26 `rebase finished` wording. The Command Line Tools for
  the supported macOS ship a later git, and Debian 12 ships 2.39.
- **`gh` and `circleci` are optional**, found on the login shell's PATH and
  never shipped: without one its integration shows nothing, and the Integrations
  page says how to install it. `circleci` 1.0 is the floor, the first with the
  run commands; `gh` 2.97.0 is, the first whose `gh api` takes
  `--allow-escape-sequences`, which a job's log needs; an older one still reads
  the rest, the Integrations page saying it is too old. Their output is read as
  JSON, any field optional, so a release that drops one costs that record.

## Formatting the docs

- **prettier formats the Markdown a Claude Code session writes**, through
  `.claude/hooks/format-markdown.sh`, and only where it is installed.
  `make format` does not run it. From Homebrew rather than a `package.json`:
  there is no Node toolchain here, and a `node_modules` for one formatter is
  more than the docs are worth.
- **`proseWrap: always` is what reflows to 80 columns.** Prettier pads a table
  row to its widest cell whatever `printWidth` says, and refuses a symlink, so
  the hook skips one and `CLAUDE.md` is formatted through `AGENTS.md`.

## Grammars and icons

- **Every grammar is pinned exactly**, a crates.io release or a git rev, and the
  runtime with them: a new release can rename a token that our queries read. Why
  each is a Cargo dependency is in design/files/syntax-highlighting.md.
- **A grammar's binding must take `tree-sitter-language`**, or a `tree-sitter`
  range that takes our 0.27. `tree-sitter` `links` its C runtime, so a build
  holds one, and a binding on 0.20 to 0.25 does not resolve.
- **The maintained repository, not the most-starred**: the tree-sitter-grammars
  YAML, TOML and Make, whose originals are stale or archived. Kotlin is fwcd's,
  the most-starred and maintained; SQL is DerekStride's.
- **CSS, Java, JSON5, Python and Rust are Grammar Orchard's**, forks kept up to
  date on Codeberg. Java's reads `import module`, and JSON5's original binding
  holds `tree-sitter` to 0.25. Its JavaScript, Bash, C and Dockerfile misread as
  many files as the ones here.
- **A grammar unchanged for a year gives way to a maintained fork**, where one
  has been through a few releases and misreads no more files. TypeScript is
  inth3shadows', checked against `tsc`; Go stefanvanburen's; JavaScript
  wotjr1649's; SCSS `tree-sitter-scss-modern`; Svelte SegaraRai's.
- **Dockerfile is wharflab's `tree-sitter-containerfile`, and Zig guifersv's.**
  Files each grammar found an error in, 2026-12-24:

  | Language   | Files | Official or earlier | Used here |
  | ---------- | ----- | ------------------- | --------- |
  | Rust       | 1,345 | 77                  | 2         |
  | Python     | 1,336 | 30                  | 2         |
  | Dockerfile | 322   | 200                 | 5         |
  | Zig        | 944   | 94                  | 29        |
  | CSS        | 236   | 57                  | 50        |
  | TypeScript | 2,875 | 34                  | 0         |
  | Go         | 3,568 | 18                  | 0         |
  | JavaScript | 3,607 | 332                 | 328       |
  | SCSS       | 696   | 490                 | 202       |
  | Svelte     | 3,161 | 99                  | 33        |

- **Looked at and passed over**: konomanoasa's Bash misreads 10 of 2,076 files
  against 39, and parses 3.6 MB a second against 35.6; the same author's HTML
  and TOML misread none, and are weeks old and half as fast as the ones here,
  which misread 32 of 871 and 14 of 1,596. The newest commit of Make misreads 15
  of 220 against 25, and has no Rust binding, as grammar-grove's Bash has none.
  WillBooster's grammars need that author's own tree-sitter. panicinc's XML
  misreads more than the one here. INI and HCL have nothing newer.
- **HTML's grammar is there for Svelte as much as for `.html`**: Svelte's query
  inherits HTML's.
- **INI's and HCL's licences are Apache-2.0 with no holder named in the text**,
  and neither ships a `NOTICE`.
- **The project icons are Phosphor's SVG files, copied in**, so they are in
  `THIRD-PARTY-NOTICES.md` and not in `crates.txt`.
