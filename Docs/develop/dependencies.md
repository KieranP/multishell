# Dependencies

- **`Licenses/crates.txt` is written into each bundle, not kept here**:
  `crates/multishell-packaging` asks Cargo which crates the app and its helper
  link on this platform and collects the text each was published with.
- **A crate published without a text stops `make test` and the bundle**, naming
  itself. Add its text to `Licenses/crates/` and its name to the list in
  `crates/multishell-packaging/src/texts.rs`.
- **What comes inside a crate is listed by hand** in `THIRD-PARTY-NOTICES.md`,
  `libghostty-vt` above all: `nm` on the debug executable says which of
  Ghostty's C libraries the linker kept. At vt-1.0.2 those are simdutf, Highway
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
- **prettier formats the Markdown a Claude Code session writes**, through
  `.claude/hooks/format-markdown.sh`, and only where it is installed. `make
  format` does not run it. From Homebrew rather than a `package.json`: there is
  no Node toolchain here, and a `node_modules` for one formatter is more than
  the docs are worth.
- **`proseWrap: always` is what reflows to 80 columns.** Prettier pads a table
  row to its widest cell whatever `printWidth` says, and refuses a symlink, so
  the hook skips one and `CLAUDE.md` is formatted through `AGENTS.md`.
- **Every grammar is pinned exactly**, a crates.io release or a git rev, and the
  runtime with them: a new release can rename a token that our queries read. Why
  each is a Cargo dependency is in design/files/syntax-highlighting.md.
- **The maintained repository, not the most-starred**: the tree-sitter-grammars
  YAML, TOML, Zig, Make, Svelte and SCSS, whose originals are stale or archived.
  Kotlin is fwcd's, the most-starred and maintained; SQL is DerekStride's.
- **HTML's grammar is there for Svelte as much as for `.html`**: Svelte's query
  inherits HTML's, and SCSS's adds to CSS's.
- **SCSS's licence text is from the repository's `master`**: its `v1.0.0` tag
  predates the `LICENSE` file, though its manifests at the tag already say MIT.
- **INI's and HCL's licences are Apache-2.0 with no holder named in the text**,
  and neither ships a `NOTICE`.
- **Blitz and stylo lay out a rendered page**, pinned exactly as a beta's API
  moves between releases. stylo and its sibling crates are MPL-2.0, which asks
  for their source to be reachable: `crates.txt` gives each one's address.
- **The project icons are Phosphor's SVG files, copied in**, so they are in
  `THIRD-PARTY-NOTICES.md` and not in `crates.txt`.
