# Translation

Where the words are, why they are not in the views, what stays in English.

## The catalogue

- **Every word the app shows is a lookup by key**, in one Fluent catalogue per
  language, grouped by the part of the app the words are in, so a new one has a
  single place to go. Cost: nothing checks the grouping.
- **A prefix is a thing, singular, or a settings page, plural**: `action-` for a
  verb anywhere, `notification-` for a banner and `notifications-` for its page.
- **The key is written at the call site**, not behind a name for it. An enum of
  keys would cost the English twice, as a case name and as a value, to buy a
  compile error on a typo.
- **Tests that read the source buy that instead**
  (develop/tests/conventions.md). Cost: a mistyped key is a test failure, not a
  compile error, and the scan only sees a key written as a literal. Nothing
  builds one at runtime, and nothing should.
- **Views hold no literal.** Those tests start at a lookup, so a word written in
  a view would stay English unseen. A literal holding only a number passes.
- **Only the app has a catalogue, and it is built into the binary.** Core, the
  daemon and the helper hand it cases and fields, so none of them decides a word
  on screen. Cost: a word one of them holds as a bare string reaches the screen
  in English and no test sees it.

## Writing an entry

- **A new key when in doubt, not a shared one.** The same English word is held
  by several keys on purpose: a column, a state and a sort order need not be one
  word in every language.
- **Shared only where the word is the same act wherever it appears**: Cancel,
  Copy, Reveal in Finder. Not Close Tab, whose menu item and dialog button each
  have their own.
- **Counted things have a rule, not an `s`.** An `s` on the noun is English's
  plural and no one else's, so each counted form is its own entry with the forms
  its language has.
- **It is looked up where it is shown**, not through a helper: the rule is in
  the catalogue, so a wrapper would only be a second name for it.
- **A phrase names its arguments**, so a translation may reorder the sentence.
- **A noun read mid-sentence has both forms in the catalogue**, not one and a
  lowercasing, which is right in English and wrong in German.

## What stays in English

- **What another program said**: git's stderr, a hook's output.
- **Auto Rename's prompt**: a model reads it and nobody sees it.
- **The helper's own output.** Its words sit in a terminal beside git's and its
  commands are English tokens, so half a translated sentence reads worse than
  none. The app answers it in data and the helper words it, so the catalogue
  holds none of its sentences.
- **Cost: what the app said itself still comes back in its language.** An
  alert's words, a window's title and a banner come back translated, so one line
  of the helper's output can mix two languages.
- **Proper names**: the engine, the agents, the built-in themes.

## Errors

- **An error type's own text is not a translation.** Printed as written, it is
  the same in every language, and the tests cannot see it, there being no
  lookup. So an alert's words live in `alert_words.rs` and the error carries
  only its fields. A new error type the user will see needs an arm there, not a
  sentence in its `Display`.
- **The alert is the only place a user learns why something failed**, so it gets
  git's or gh's own words, then the exit status, all a silent program leaves.
  Under a title that already names the command the status is given only in place
  of missing words. What the system refused reads as a sentence, without the
  `(os error 13)` Rust adds.

## Which language

- **The system decides the language and there is no picker.** macOS has one per
  app already; ours would want a persisted field, a resolver and either a
  relaunch prompt or every string re-read live.
- **macOS reads the language list from the app's Info.plist**, so the bundling
  script writes it from the catalogue folders.
- **The permission strings are in the Info.plist, not the catalogue**, as macOS
  reads them through the main bundle. A translation of them is an
  `InfoPlist.strings` in the bundle's resources, where the bundling script
  copies none yet.
- **The sidebar filter folds case by Unicode's rules with no locale.** A
  locale-aware match stops folding the dotted and dotless I under a Turkish
  locale, which follows the system rather than the app's language.
- **The icon picker has no search**: it would need a catalogue entry per symbol
  name to find a glyph in a picker small enough to read by eye.
- **A menu item is named by its titles as the menu draws them**, so a script
  naming an item works only under the language it was written in.

## Numbers and times

- **Clock times, file and memory sizes and a badge's line counts follow the
  user's region**, in the hours, the decimal mark and the thousands separator
  they use.
- **A number inside a phrase does not, and that is a won't-fix.** A runtime's
  tenths read `0.4s` in a region that writes a comma, as do Debug Info's rates
  and durations. A locale would also group every integer, and formatting the one
  fraction apart is more code than the comma is worth.
