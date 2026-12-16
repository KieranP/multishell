# Third party notices

Multishell is licensed under the GNU Affero General Public License v3.0; see
[LICENSE](LICENSE). The app and its helper also contain the software below. Each
licence text is in [Licenses/](Licenses/), which ships in the app bundle beside
this file.

The Rust crates compiled in, their C sources and the tree-sitter grammars among
them, are listed with their texts in `Licenses/crates.txt`. Each build writes
that file for what it links, so it is in the bundle and not in the repository.
`Licenses/crates/` and `Licenses/tree-sitter/` hold the texts of crates
published without one.

What comes inside a crate, or with none, is here. The first seven are in
`libghostty-vt`, which libghostty-rs builds from Ghostty's `vt-1.0.2`. musl is
in the Linux builds of `multishell` that a remote host is given.

| Component                       | Copyright                                     | Licence              | Text                                                 |
| ------------------------------- | --------------------------------------------- | -------------------- | ---------------------------------------------------- |
| Ghostty                         | 2024 Mitchell Hashimoto, Ghostty contributors | MIT                  | [Ghostty.txt](Licenses/Ghostty.txt)                  |
| Zig standard library            | Zig contributors                              | MIT                  | [Zig.txt](Licenses/Zig.txt)                          |
| uucode                          | 2026 Jacob Sandlund                           | MIT                  | [uucode.txt](Licenses/uucode.txt)                    |
| Unicode data, via uucode        | 1991-2026 Unicode, Inc.                       | Unicode License v3   | [Unicode.txt](Licenses/Unicode.txt)                  |
| simdutf                         | 2021 The simdutf authors                      | MIT                  | [simdutf.txt](Licenses/simdutf.txt)                  |
| Highway                         | The Highway Project Authors                   | BSD-3-Clause         | [Highway.txt](Licenses/Highway.txt)                  |
| Wuffs                           | 2023 The Wuffs Authors                        | MIT                  | [Wuffs.txt](Licenses/Wuffs.txt)                      |
| JetBrains Mono                  | 2020 The JetBrains Mono Project Authors       | OFL-1.1              | [JetBrains-Mono.txt](Licenses/JetBrains-Mono.txt)    |
| Phosphor Icons                  | 2023 Phosphor Icons                           | MIT                  | [Phosphor-Icons.txt](Licenses/Phosphor-Icons.txt)    |
| tree-sitter 0.25.10             | 2018-2024 Max Brunsfeld                       | MIT                  | [tree-sitter.txt](Licenses/tree-sitter.txt)          |
| musl                            | 2005-2020 Rich Felker, et al.                 | MIT                  | [musl.txt](Licenses/musl.txt)                        |
| ICU headers, via tree-sitter    | 1991-2019 Unicode, Inc.                       | ICU, Unicode licence | [ICU.txt](Licenses/ICU.txt)                          |
| Dracula theme                   | 2016 Dracula Theme                            | MIT                  | [Dracula.txt](Licenses/Themes/Dracula.txt)           |
| One Dark syntax theme           | 2016 GitHub Inc.                              | MIT                  | [One-Dark.txt](Licenses/Themes/One-Dark.txt)         |
| One Dark UI theme               | 2014 GitHub Inc.                              | MIT                  | [One-Dark-UI.txt](Licenses/Themes/One-Dark-UI.txt)   |
| Nord theme                      | 2017-present Arctic Ice Studio, Sven Greb     | MIT                  | [Nord.txt](Licenses/Themes/Nord.txt)                 |
| Solarized                       | 2011 Ethan Schoonover                         | MIT                  | [Solarized.txt](Licenses/Themes/Solarized.txt)       |
| Solarized Light, VS Code's port | 2015-present Microsoft Corporation            | MIT                  | [VS-Code.txt](Licenses/Themes/VS-Code.txt)           |
| GitHub VS Code theme            | 2020 Primer                                   | MIT                  | [GitHub-Theme.txt](Licenses/Themes/GitHub-Theme.txt) |
| Catppuccin                      | 2021 Catppuccin                               | MIT                  | [Catppuccin.txt](Licenses/Themes/Catppuccin.txt)     |

simdutf, Highway and Wuffs are each also offered under Apache-2.0; Multishell
takes the licence named above. The highlighting queries in
`crates/multishell-highlight/queries/` come from the grammars, under the
grammars' licences.

## Themes

The themes whose licences are in `Licenses/Themes/` are ports of those themes'
colours under the licences above. Each name is its authors', and none implies
endorsement.

## Agent marks

The marks in `crates/multishell/resources/icons/marks/` are traced from Claude
Code's, Codex's, Gemini CLI's, GitHub Copilot's and OpenCode's own. Each is its
vendor's trademark and identifies the agent in a pane; none implies endorsement,
and this project grants no rights over them.
