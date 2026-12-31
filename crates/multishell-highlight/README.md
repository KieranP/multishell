# multishell-highlight

Syntax highlighting through tree-sitter, for file tabs, diffs and a rendered
Markdown page's code blocks. A text and its language go in, and ranges with a
role each come out. The theme decides a role's colour.

## What it leaves out

It depends on no other crate of ours and knows neither themes nor files. Being
apart also means an edit to the app does not rebuild its 33 C grammars.

## Main modules

- `highlighter`: `Highlighter`, one a job and blocking, so it runs off the main
  thread.
- `language`: the languages, and which one a file's name or first line means.
- `grammar`: each grammar with its queries, compiled once and kept.
- `injection`: code inside other code, such as a script in HTML or a fence in
  Markdown.
- `input`: a text rewritten, at the same length, into what its grammar can read.
- `role` and `span`: what a highlighted range is, and where.
- `queries/`: each language's queries, under its grammar's licence; Kotlin's and
  Markdown's are based on nvim-treesitter's.

## Read more

- [syntax-highlighting.md](../../docs/design/files/syntax-highlighting.md): why
  each choice went as it did.
- [strings-and-languages.md](../../docs/develop/adding/strings-and-languages.md):
  adding a language.
- [layout.md](../../docs/develop/layout.md): which crate code goes in, and why.
