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
- **A heading-tag block ending where the grammar ends its paragraph.**
  CommonMark runs `<h1 a>T</h1>` on to the next blank line, so a `# Next` or
  `---` straight under it is HTML; here it keeps Markdown's colour. Matching it
  means changing `iswalpha` to accept digits in the name loop of the Markdown
  scanner's HTML block start, which our version and upstream main share: one
  line, but a fork of the crate to carry on every bump, so it was not made.
- **A quoted or listed HTML block followed by a blank line and more of the quote
  or item left plain.** Markdown's grammar parses it as an error, not an
  `html_block`; reading it would mean patching the grammar.
- **`makefile` listed both as a fence's name and as a file's.** A file's name is
  matched in its own case and a fence's folded, so reading the files' list for a
  fence would take `.bashrc` or `brewfile` as fence names by accident.

- **A `*.env` file such as `prod.env` left plain.** `env` as an extension made
  `process.env` in a terminal a Cmd-hover link; `.env` and `.env.*` are matched
  by name instead.
- **`self.cfg`, `mock.patch`, `np.diff` and `self.storyboard` in a terminal are
  links.** The hover rule takes every extension the highlighter reads, and files
  of each kind are worth colouring.

- **An INI value continued on indented lines miscoloured.** INI's grammar has no
  continuation lines, so in a `setup.cfg` or `tox.ini` list spread over lines,
  `requests>=2` reads as a setting named `requests>`, and a line with no `=`
  runs into the setting after it.
- **A lower-case `dockerfile.dev` left plain.** Matching the start in any case
  made `dockerfile.go` sources Dockerfiles and `dockerfile.Parse` a terminal
  link; the bare `dockerfile` is matched, as `makefile` is. Member access on a
  `.dockerfile` property still links, the extension being one in use.
- **`Dockerfile.swift` or `Containerfile.py` read as a Dockerfile.** A
  `Dockerfile.<variant>` is far more common than a source file named so.

- **A closing tag after an unclosed one left plain in XML.** The grammar's
  recovery leaves its name a bare `Name` inside the `ERROR`, with no tag around
  it to capture; the attributes and values either side keep their colours.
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
