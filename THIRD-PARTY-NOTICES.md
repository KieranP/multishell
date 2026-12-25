# Third party notices

Multishell is licensed under the GNU Affero General Public License v3.0; see
[LICENSE](LICENSE). The app and its helper also contain the software below. Each
licence text is in [licenses/](licenses/), which ships in the app bundle beside
this file.

The Rust crates compiled in, their C sources and the tree-sitter grammars among
them, are listed with their texts in `licenses/crates.txt`. Each build writes
that file for what it links, so it is in the bundle and not in the repository.
`licenses/crates/` holds the texts of crates published without one.

What comes inside a crate, or with none, is here. The first seven are in
`libghostty-vt`, which libghostty-rs builds from Ghostty's `vt-1.1.0`. musl is
in the Linux builds of `multishell` that a remote host is given.

| Component                       | Copyright                                     | Licence              | Text                                                 |
| ------------------------------- | --------------------------------------------- | -------------------- | ---------------------------------------------------- |
| Ghostty                         | 2024 Mitchell Hashimoto, Ghostty contributors | MIT                  | [Ghostty.txt](licenses/Ghostty.txt)                  |
| Zig standard library            | Zig contributors                              | MIT                  | [Zig.txt](licenses/Zig.txt)                          |
| uucode                          | 2026 Jacob Sandlund                           | MIT                  | [uucode.txt](licenses/uucode.txt)                    |
| Unicode data, via uucode        | 1991-2026 Unicode, Inc.                       | Unicode License v3   | [Unicode.txt](licenses/Unicode.txt)                  |
| simdutf                         | 2021 The simdutf authors                      | MIT                  | [simdutf.txt](licenses/simdutf.txt)                  |
| Highway                         | The Highway Project Authors                   | BSD-3-Clause         | [Highway.txt](licenses/Highway.txt)                  |
| Wuffs                           | 2023 The Wuffs Authors                        | MIT                  | [Wuffs.txt](licenses/Wuffs.txt)                      |
| JetBrains Mono                  | 2020 The JetBrains Mono Project Authors       | OFL-1.1              | [JetBrains-Mono.txt](licenses/JetBrains-Mono.txt)    |
| Symbols Nerd Font 3.4.0         | 2014 Ryan L McIntyre                          | MIT, icons under own | [Nerd-Fonts.txt](licenses/Nerd-Fonts.txt)            |
| Phosphor Icons                  | 2023 Phosphor Icons                           | MIT                  | [Phosphor-Icons.txt](licenses/Phosphor-Icons.txt)    |
| musl                            | 2005-2020 Rich Felker, et al.                 | MIT                  | [musl.txt](licenses/musl.txt)                        |
| ICU headers, via tree-sitter    | 1991-2019 Unicode, Inc.                       | ICU, Unicode licence | [ICU.txt](licenses/ICU.txt)                          |
| Dracula theme                   | 2016 Dracula Theme                            | MIT                  | [Dracula.txt](licenses/Themes/Dracula.txt)           |
| One Dark syntax theme           | 2016 GitHub Inc.                              | MIT                  | [One-Dark.txt](licenses/Themes/One-Dark.txt)         |
| One Dark UI theme               | 2014 GitHub Inc.                              | MIT                  | [One-Dark-UI.txt](licenses/Themes/One-Dark-UI.txt)   |
| Nord theme                      | 2017-present Arctic Ice Studio, Sven Greb     | MIT                  | [Nord.txt](licenses/Themes/Nord.txt)                 |
| Solarized                       | 2011 Ethan Schoonover                         | MIT                  | [Solarized.txt](licenses/Themes/Solarized.txt)       |
| Solarized Light, VS Code's port | 2015-present Microsoft Corporation            | MIT                  | [VS-Code.txt](licenses/Themes/VS-Code.txt)           |
| GitHub VS Code theme            | 2020 Primer                                   | MIT                  | [GitHub-Theme.txt](licenses/Themes/GitHub-Theme.txt) |
| Catppuccin                      | 2021 Catppuccin                               | MIT                  | [Catppuccin.txt](licenses/Themes/Catppuccin.txt)     |

simdutf, Highway and Wuffs are each also offered under Apache-2.0; Multishell
takes the licence named above. The highlighting queries in
`crates/multishell-highlight/queries/` come from the grammars, under the
grammars' licences. Kotlin's and Markdown's are based on nvim-treesitter's,
which is under Apache-2.0, its text in
[Apache-2.0.txt](licenses/Apache-2.0.txt).

The Nerd Font's icons come from icon sets under their own licences, listed in
<https://github.com/ryanoasis/nerd-fonts/blob/v3.4.0/license-audit.md>. Font
Awesome (Fonticons, Inc.) and Codicons (Microsoft) are CC BY 4.0, and Material
Design Icons is Apache-2.0, its text in
[Apache-2.0.txt](licenses/Apache-2.0.txt).

## Themes

The themes whose licences are in `licenses/Themes/` are ports of those themes'
colours under the licences above. Each name is its authors', and none implies
endorsement.

## Agent marks

The marks in `crates/multishell-ui/resources/icons/marks/` are traced from
Claude Code's, Codex's, Gemini CLI's, GitHub Copilot's and OpenCode's own. Each
is its vendor's trademark and identifies the agent in a pane; none implies
endorsement, and this project grants no rights over them.
