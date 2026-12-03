# Syntax highlighting: reviewed and left as is

Findings from the review rounds on
[syntax-highlighting.md](syntax-highlighting.md) that were settled without a
change, each with why. A review reads this first.

- **A fence closed where CommonMark would not.** The Markdown grammar closes a
  fence on a closer indented four spaces, and on an unquoted line of `>` and a
  fence. The injection follows the grammar so the code's colours and Markdown's
  agree; rules of our own over its last line were tried and dropped.
- **A fence indented one to three spaces keeping that indent in its code.**
  CommonMark strips it; tried with Python, `def` and `return` still colour.
- **Quote markers re-coloured from the host's own spans.** Those spans are the
  markers' nodes exactly, and the filter runs only where a fence or HTML block
  is quoted or in a list, a blank line's empty marker dropped. Leaving the
  markers out of the plain span and the injected spans would split both around
  every marker.
- **Every GitHub alias.** The common names are listed; rarer ones such as
  `shell-script` or `xhtml` are not.
- **A private helper in `HighlightInjections.swift`.** A private function stays
  in its type's file, as `body(of:)` does; a helper type gets its own.
- **Fences filtered by kept ranges in `HighlightInjections.find` as well as in
  `SyntaxHighlighter`.** `find` returns only the injections that may reach a
  kept range, which FencedCodeBlockTests holds it to; the highlighter's filter
  covers every injection, the combined HTML one included.
- **A heading-tag block ending where the grammar ends its paragraph.**
  CommonMark runs `<h1 a>T</h1>` on to the next blank line, so a `# Next` or
  `---` straight under it is HTML; here it keeps Markdown's colour. Matching it
  means changing `iswalpha` to accept digits in the name loop of the Markdown
  scanner's HTML block start, which our pin and upstream main share: one line,
  but a patch to carry on every grammar bump, so it was not made.
- **A quoted or listed HTML block followed by a blank line and more of the quote
  or item left plain.** Markdown's grammar parses it as an error, not an
  `html_block`; reading it would mean patching the grammar.
- **`"makefile"` in both `byCodeFenceName` and `byFileName`.** `byFileName`
  matches a file's name in its own case; a fence's name is folded, so reading it
  there would take `.bashrc` or `brewfile` as fence names by accident.

- **A `*.env` file such as `prod.env` left plain.** `env` as an extension made
  `process.env` in a terminal a Cmd-hover link; `.env` and `.env.*` are matched
  by name instead.
- **`self.cfg`, `mock.patch` and `np.diff` in a terminal still links.** macOS
  gives `.cfg`, `.patch` and `.diff` file types of their own, so the hover rule
  links them with or without them in `byExtension`.

- **An INI value continued on indented lines miscoloured.** INI's grammar has no
  continuation lines, so in a `setup.cfg` or `tox.ini` list spread over lines,
  `requests>=2` reads as a setting named `requests>`, and a line with no `=`
  runs into the setting after it.
- **A lower-case `dockerfile.dev` left plain.** Matching the start in any case
  made `dockerfile.go` sources Dockerfiles and `dockerfile.Parse` a terminal
  link; the bare `dockerfile` is matched, as `makefile` is. Member access on a
  `.dockerfile` property still links, the extension being one in use.
- **`self.storyboard` a terminal link on a Mac without Xcode.** Storyboards and
  entitlements are XML worth colouring, and where Xcode's types are installed
  macOS already links the extension.
- **`Dockerfile.swift` or `Containerfile.py` read as a Dockerfile.** A
  `Dockerfile.<variant>` is far more common than a source file named so.
- **`.ignore` not matched by name.** It is Swift's common `.ignore` case, which
  a name match would make a terminal link.

- **A closing tag after an unclosed one left plain in XML.** The grammar's
  recovery leaves its name a bare `Name` inside the `ERROR`, with no tag around
  it to capture; the attributes and values either side keep their colours.
- **XML's query in a flat resource bundle.** Every build here makes bundles with
  `Contents/Resources`, where `GrammarQueries` finds `xml/highlights.scm`; no
  build was found that makes them flat.
- **A custom `--signature` whose first line starts like a hunk line left
  unblanked.** That line is what tells git's `-- ` from a removed `- ` line.
- **A commit message quoting a `diff --git` line ends its email's blanking
  there.** Waiting for git's `---` instead fails `git log --format=email`
  output, which writes none.
- **A `diff` fence in a list item or quote left uncoloured.** Its indent is
  blanked to spaces, which make every line context to the diff grammar; parsing
  it without them needs a span shift no other injection does.
- **A context diff's `--- b` header and `--- 1 ----` ranges coloured as
  removed.** The diff grammar parses every `---` line as an old file's header,
  so no query tells them from a unified diff's `--- a`.
- **A patch email saved from a mail client not blanked.** It opens with `From: `
  or `Return-Path:`, not git's mbox `From ` line; telling such headers from a
  plain diff's first lines is a guess, so its signature's `-- ` stays red.

## Asked both ways

- **One tuple type for a paragraph's range and markers and an HTML block's**:
  round 7 of the Markdown HTML review asked for `HTMLBlocks.Block` in place of a
  same-shaped `ParagraphLines`; round 9 asked for them apart again. Kept as one,
  since both are a range and the markers blanked in it, and named the function
  that builds the paragraph's `rangeAndMarkers(of:)`.
