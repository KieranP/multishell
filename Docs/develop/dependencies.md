# Dependencies

## The Rust build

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

## The Swift build

- **`THIRD-PARTY-NOTICES.md` is written from the bundle, not the dependency
  graph.** A dependency compiled into the executable needs its notice there and
  its licence text verbatim in `Licenses/`. Adding a dependency means deciding
  which.
- **Most of what ships comes inside `libghostty.a`**: Ghostty's Zig packages,
  its C libraries and two fonts. The debug executable is not stripped, so
  `nm --defined-only` on it says which libraries the linker kept, and a font's
  name table, in UTF-16, which fonts. Moving the Ghostty pin or a patch means
  redoing that.
- **The archive also holds FreeType, libpng and zlib, which the linker drops**:
  at `9807565` the debug executable defines none of `FT_Init_FreeType`,
  `png_create_read_struct`, `inflate` or `deflate`, while it keeps `onig_new`.
  So the notices leave them out.
- **libghostty is built here from the `ThirdParty/ghostty` submodule**, whose
  commit is the pin, the embedding API not being stable.
- **`Lakr233/libghostty-spm` was dropped for it.** Its libghostty came prebuilt
  by a third party with GNU libintl, LGPL, inside, which left open how a user
  would relink it; its Swift wrapper also dropped the search counts and kept the
  selection to itself (design/terminals/find.md). `Lakr233/DisplayLink`, which
  only it depended on, went with it, and so did the bash-preexec it shipped.
- **Patches 0001 to 0003 in `ThirdParty/ghostty-patches/` came from
  libghostty-spm**, MIT, cut as plain diffs against the pin, each with its
  reasons and measurements in its own header. 0002 and 0003 are what stop a pane
  blinking on a resize.
- **Its Xcode 27 libtool patch was dropped at `befcdfd`**: upstream's
  `a83a82b3f` normalises the archives before the merge itself, and a build
  without it gave the same archive, member for member.
- **0004 and 0005 leave out what the app never uses**: custom shaders and the
  inspector. Built with them, the executable keeps glslang, SPIRV-Cross and Dear
  ImGui, and the inspector's calls make the linker keep FreeType, libpng and
  zlib too. A user's `custom-shader` line is dropped, having nothing to run.
- **0006 is ours**: `ghostty_surface_memory_usage`, a surface's terminal bytes
  for the debug tools (design/debug-tools.md), asked for upstream in
  ghostty-org/ghostty discussion #14524. Delete it once the pin has a
  surface-level call.
- **0007 is ours too**: OSC 7501 program status. Libghostty-vt parses it but the
  app surfaces' stream handler dropped every report and left the `?` query
  unanswered (design/agents/program-status.md). Delete it once the pin passes
  reports to the embedder.
- **i18n is off**, which keeps GNU libintl, LGPL, out of the executable:
  Ghostty's Zig object then calls no gettext function, and the linker drops the
  archive's copy. The app's words are its own anyway.
- **A patch that no longer applies stops the build** and names itself. Moving
  the pin means cutting each again, in order, in a scratch clone at the new
  commit: `git apply --3way` merges where upstream only moved the lines around
  it, the rest is resolved by hand, and after a commit `git diff HEAD~1` under
  the old header is the new patch. One the pin already has is deleted; the build
  refuses it.
- **The build itself applies them strictly**, never three-way: a merge it made
  unseen could build code nobody read.
- **The build moves the submodule to the pin when it is empty or behind**, as
  after a plain clone or a pull that moved the pin; otherwise it would build the
  old Ghostty and fail later as Swift that no longer compiles.
- **A checkout past the pin stops the build** instead, since it may be a bump in
  progress that an update would throw away. A branch pinned earlier, or a pull
  that moves the pin back, stops it too:
  `git submodule update ThirdParty/ghostty` matches the pin, where in a bump
  `git add ThirdParty/ghostty` makes the checkout the pin, once the patches
  apply to it.
- **The build also installs `libghostty-vt` under `lib/` and editor and shell
  files under `share/`**, none of which reaches the bundle. Ghostty's build
  installs them whatever the options, and leaving them out would take another
  patch.
- **One build at a time per worktree**, under `lockf`: two at once reverted the
  patches under each other and deleted each other's output.
- **Ghostty's bash and zsh integration scripts are GPLv3 and are not shipped**;
  its integration is off and ours does that work
  (design/terminals/shell-integration.md).
- **Moving the pin changes which config keys a user's Ghostty file may use**,
  and can change which file names it reads, so `GhosttyConfigAllowList` and
  `GhosttyUserConfig` want a look then. The key list came from Ghostty's own
  `show-config` and `docs` output, each key handed to the pinned build to see
  whether it took it; the names and their order came from its
  `loadDefaultFiles`.
- **swift-subprocess starts every child but a terminal's**, Apache-2.0, from
  1.0.0. Each runs in a session of its own, so no child has a controlling
  terminal: an interactive shell on one, outside its foreground group, stops
  itself on SIGTTIN. The session is a `POSIX_SPAWN_SETSID` flag, not
  `createSession`, which forks the whole app before each spawn and retries no
  refused fork.
- **Four parts stay ours.** Its teardown stops once the direct child exits,
  which let a grandchild trapping SIGHUP live on, so `ProcessStopper` signals
  the group itself. It offers no hook between a child's exit and its reap, so
  the runner marks the exit first, or a stop could signal a reused pid. It
  answers a cancelled task with SIGKILL, so each run is shielded from
  cancellation (design/architecture.md). The runner opens its own pipes: at the
  descriptor limit Subprocess traps on a pipe it opened when the next open fails
  (its `Configuration.swift:1115`), where ours throw. Owning them, it reads them
  too (design/architecture.md). Subprocess's collectors have stopped at the exit
  since 0.5, so the trap is the whole reason; DescriptorExhaustionTests shows
  it.
- **swift-system comes with it**, linked though not named here; Subprocess's
  paths are Apple's own `System` types, which is what this code imports.
- **CryptoKit hashes the shared-settings files**, not swift-crypto: on the Mac
  that package only re-exports CryptoKit, and would add a notice to ship.
- **libproc and the kernel's process sysctls read the process table**, from
  libSystem, so they need no package and no notice. Apple documents neither, and
  `libproc.h` calls its interfaces private and subject to change. The helper's
  agent hooks rest on `proc_listchildpids` and `KERN_PROCARGS2`, the debug tools
  on `proc_pid_rusage` too, so a new macOS wants both tried. The quirks found so
  far are in design/debug-tools.md.
- **git 2.39 or newer.** Rebase onto Base needs `git rebase --no-update-refs`
  (2.38) to ignore the user's `rebase.updateRefs`. No read keeps a fallback for
  an older git: not `-z` on `git worktree list --porcelain` (2.36),
  `--path-format=absolute` (2.31), the branch scan's upstream atoms (2.22), or
  the reflog's pre-2.26 `rebase finished` wording. The Command Line Tools for
  the supported macOS ship a later git, so an older one comes from a version
  manager.
- **`gh` and `circleci` are optional**, found on the login shell's PATH and
  never shipped: without one its integration shows nothing, and the Integrations
  page says how to install it. `circleci` 1.0 is the floor, the first with the
  run commands; `gh` 2.97.0 is, the first whose `gh api` takes
  `--allow-escape-sequences`, which a job's log needs; an older one still reads
  the rest, the Integrations page saying it is too old. Their output is read as
  JSON, any field optional, so a release that drops one costs that record.
- **prettier formats the Markdown** for `make format` and the Claude Code hook.
  From Homebrew rather than a `package.json`: there is no Node toolchain here,
  and a `node_modules` for one formatter is more than the docs are worth.
- **`proseWrap: always` is what reflows to 80 columns.** Prettier pads a table
  row to its widest cell whatever `printWidth` says, and refuses a symlink, so
  the hook skips one and `CLAUDE.md` is formatted through `AGENTS.md`.
- **Highlighting is SwiftTreeSitter 0.25.0 over the tree-sitter runtime
  0.25.10**, both pinned exactly, the runtime named too for its `TreeSitter`
  module. SwiftTreeSitter's newest tag, 0.10.0 from February 2026, sorts below
  0.25.0, and it and the main branch still pin tree-sitter 0.25.x, which bounds
  a grammar's language ABI to 13 to 15.
- **Each grammar is its own Swift package, pinned to a tagged commit carrying
  its generated parser**, its highlights query read from that package's resource
  bundle, which the bundling script copies with every other. Most repositories
  commit no `parser.c` on their main branch; tree-sitter-swift's tags it
  `<version>-with-generated-files`.
- **The grammars come as GitHub's archive of each pinned commit, not as git
  clones**, fetched by `Scripts/fetch-grammars.sh`. SwiftPM clones a package's
  whole history and has no shallow clone, and most grammar repositories commit
  every regenerated `parser.c`, so the clones came to 1.7 GB, Ruby's 367 MB and
  Kotlin's 303 MB, and took 8.6 minutes of a 13-minute CI build, Kotlin's alone
  334 s (2026-10-22). The 35 archives are 0.02 to 3.8 MB and arrive in about 2
  s.
- **A bump is the grammar's row in the script**: its tag, the commit, and the
  SHA-256 of `https://codeload.github.com/<owner>/<repo>/tar.gz/<commit>`.
  GitHub has kept these archives byte-stable since 2023, and Homebrew pins them
  the same way. If one ever changes, the fetch stops and prints both sums rather
  than building from it. An archive leaves out git submodules, which only
  YAML's, Fish's, Git attributes' and Git ignore's have, each a test suite,
  example or template the build never reads. The 21 archives still at their
  2026-10-22 pins matched their git checkouts file for file that day.
- **The grammars' own SwiftTreeSitter dependencies are never fetched**: they
  feed only each package's test target.
- **Our changes to a grammar are a patch in `ThirdParty/tree-sitter-patches/`**,
  named for its package identity and applied to the extracted archive before the
  stamp is written, as Ghostty's patches are to its submodule. The stamp holds
  the patch's SHA-256 beside the archive's, so editing a patch fetches the
  grammar again. A patch that no longer applies stops the fetch; a bump cuts it
  again as a `git diff` against the new pin, in a scratch `git init` of the
  archive.
- **CSS's, JavaScript's, Python's and YAML's patches build their scanners**:
  their manifests test for `src/scanner.c` against the build's working
  directory, so as a dependency they build without it and fail to link. The open
  fixes
  ([javascript#383](https://github.com/tree-sitter/tree-sitter-javascript/pull/383),
  [yaml#46](https://github.com/tree-sitter-grammars/tree-sitter-yaml/pull/46))
  would let a patch go; tree-sitter's own template already tests against
  `Context.packageDirectory`.
- **Fish's, Git config's, Git ignore's and Git attributes' patches add a Swift
  package**, which their repositories do not ship: a `Package.swift` and the
  header Swift imports. Git config's is the-mikedavis's, which Helix and Zed
  read `.gitmodules` with; it and Git ignore's have no tags and are pinned on
  `main`.
- **The grammar packages' warnings show in every build but cannot fail it**: a
  path package's are printed where a remote one's were hidden. Kotlin's, SCSS's,
  Svelte's and Swift's manifests exclude files their repositories lack, and
  Python's, SQL's and YAML's scanners narrow a `size_t`.
- **The maintained repository, not the most-starred**: the tree-sitter-grammars
  YAML, TOML, Zig, Make, Svelte and SCSS, whose originals are stale or archived;
  Himujjal's Svelte was last pushed in 2024, serenadeai's SCSS in 2022. Kotlin
  is fwcd's, the most-starred and maintained; SQL is DerekStride's.
- **HTML's package is there for Svelte as much as for `.html`**: Svelte's query
  opens `; inherits: html`, Neovim's convention, so its tags and attributes
  colour only with HTML's query read first. SCSS's query likewise adds to CSS's,
  which is read before it.
- **SCSS's licence text is from the repository's `master`**: its `v1.0.0` tag
  predates the `LICENSE` file (`8f47fa8b`), though its `package.json` and
  `Cargo.toml` at the tag already say MIT.
- **SQL is pinned by revision on its `gh-pages` branch**, the only place it
  commits a generated parser; its tags hold the grammar alone. A bump is the
  newest deploy commit there.
- **C#, C++, Kotlin and SQL are the heavy grammars**, their generated parsers 17
  to 41 MB of C. Those four with Java, PHP and Make took the release binary from
  32.0 MB to 58.6 MB (2026-10-16).
- **HTML, CSS, SCSS and Svelte are light**: 0.36 MB of code and data together in
  a release build, by their objects' `__TEXT` and `__DATA` (2026-10-20), SCSS's
  166 KB the most.
- **Each grammar costs binary size and build time**, Swift's about 4.2 MB, most
  of it parse tables, so the list grows on request; the notices name each with
  the ICU headers the runtime compiles.
- **HCL's and Git ignore's highlights queries are ours**, in
  MultishellHighlight's `Resources/queries`, since neither repository ships one.
  HCL's is read for Terraform too: its dialect grammar differs only in a
  heredoc's template.
- **INI's and HCL's licences are Apache-2.0 with no holder named in the text**,
  so the notices name the author, from `package.json` for INI and the main
  contributor for HCL, and neither ships a `NOTICE`.
- **XML's package copies its `queries/xml` folder to its bundle's top**, not
  under `queries/`, so its query is named `xml/highlights.scm` and
  `GrammarQueries` also reads a bundle's `Contents/Resources`. The package also
  builds DTD's grammar, which nothing here reads.
- **cmark-gfm, as swift-cmark 0.9.0, parses a rendered Markdown tab**, pinned
  exactly as the grammars are. It is the parser GitHub's own renders run on, so
  a page reads as GitHub draws it; its tag filter and other extensions come with
  it. Its `COPYING` is BSD-2-Clause with MIT portions, shipped whole.
  swift-cmark depends on nothing.
- **WebKit draws the rendered page**, from the SDK, so no package and no notice;
  why WebKit at all is design/files/rendered-tabs.md.
