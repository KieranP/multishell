# Strings and languages

What a user-visible string, a translation or a highlighted language needs beyond
the code itself.

## Words

- **A user-visible string** is an entry in
  `crates/multishell/locales/en/multishell.ftl`, in key order under its thing's
  prefix (design/translation.md), and a `t!` with the key written out where the
  words are wanted. A key built at run time is one no test can check.
- **Arguments have names**, so a translation may put them in any order. A form
  that turns on a number is a Fluent plural inside the entry.
- **The helper's words are not in the catalogue.** They are English, in
  `crates/multishell-cli` beside the command that says them.
- **A language** is a folder beside `en`, its file translated, and a `Locale` in
  `words.rs`'s list. The bundle's language list is made from the folders, so one
  with a folder and no `Locale` can be picked in System Settings and changes
  nothing.
- **The permission strings are not in the catalogue**: macOS reads them from the
  bundle, and English is in `resources/Info.plist.in`. A translation is an
  `InfoPlist.strings` in a `<language>.lproj` folder in the bundle's resources,
  which `scripts/make-app.sh` does not copy yet.
- **A service a pane can reach** needs a usage string in that template, in this
  app's words, and the entitlement in `resources/Multishell.entitlements` where
  the hardened runtime has one. Neither stands in for the other (permissions.md,
  design/signing.md).

## A highlighted language

Paths are from `crates/multishell-highlight/`.

- **Its grammar is a dependency pinned exactly**, a release or a git rev, and
  its binding must accept our `tree-sitter`: dependencies.md says which do. Take
  the maintained repository, not the most starred.
- **Its queries are copied into `queries/`** from that same release or rev, and
  read in `src/grammar/source.rs`. Where the grammar ships none, ours goes there
  with a comment saying so.
- **The language is a `Language` case** with its extensions, file names and
  interpreters, in `ALL` too, whose place is the index its compiled grammar is
  kept under. It needs a row in
  `each_added_language_is_picked_by_its_extension_or_name` and in the words
  `each_grammar_colours_a_word_of_its_language` reads.
- **Its licence text is collected from the crate** (dependencies.md). One
  published without a text stops `make test`.
- **A file name or extension a language is picked by also makes the bare word a
  terminal link**, so a common word stays out of `by_file_name` and a common
  member name out of `by_extension`: with `env` there, `process.env` linked.
- **A capture name whose first component misleads** goes in `exception` in
  `src/role.rs`, or in `exception_in` where only this grammar means it so.
- **A query the runtime would misread is corrected in
  `src/grammar/corrections.rs`**, not in the copied file, so the next copy does
  not undo it. A predicate the runtime does not know lets every match through.
- **One that holds other languages** is a `Host`, and a markup language a
  `Markup`, in `src/injection.rs`; the compiler asks for the rest. A name a
  Markdown fence gives that no extension or interpreter says goes in
  `by_code_fence_name`.
