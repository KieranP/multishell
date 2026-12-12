#!/bin/bash
# Builds capture.sh's scratch state: a home, three repositories and the services'
# stand-in, every name, date and byte fixed. capture.sh registers the projects.
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <scratch-dir>" >&2
    exit 64
fi

# The socket sits under the home, and sun_path holds 104 bytes, so the home
# is reached through this short link whatever the scratch directory's length.
short_link=/tmp/mss
marker=.multishell-screenshot-fixture
fixed_mtime=202406010900

mkdir -p "$1"
scratch="$(cd "$1" && pwd -P)"

# Never empty a directory this script did not make.
if [ -n "$(ls -A "$scratch")" ] && [ ! -e "$scratch/$marker" ]; then
    echo "$scratch is not empty and holds no $marker; refusing to clear it" >&2
    exit 1
fi
if [ -e "$short_link" ] && [ ! -L "$short_link" ]; then
    echo "$short_link exists and is not a link; refusing to replace it" >&2
    exit 1
fi

find "$scratch" -mindepth 1 -maxdepth 1 -exec rm -rf {} +
touch "$scratch/$marker"
ln -sfn "$scratch" "$short_link"

home="$short_link/home"
code="$home/code"
mkdir -p "$home/bin" "$code"

cat > "$home/.gitconfig" <<'EOF'
[user]
	name = Ada Lovelace
	email = ada@example.com
[init]
	defaultBranch = main
[commit]
	gpgsign = false
[tag]
	gpgsign = false
[core]
	autocrlf = false
	pager = cat
[advice]
	detachedHead = false
[color]
	ui = auto
EOF

# Reads no startup files, keeps no history, draws a fixed prompt. Named sh so the
# app hands it sh's login and command flags.
cat > "$home/bin/sh" <<EOF
#!/bin/bash
export HOME=$home
export HISTFILE=
export BASH_SILENCE_DEPRECATION_WARNING=1
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
export LANG=en_US.UTF-8
export TZ=UTC
export PS1='\\W \\$ '
# login(1) prints the last login first; the tab's first shell wipes it.
if [ -z "\${MSS_SHELL_STARTED:-}" ] && [ -t 1 ]; then
    printf '\\033[3J\\033[H\\033[2J'
fi
export MSS_SHELL_STARTED=1
exec /bin/bash --noprofile --norc "\$@"
EOF
chmod +x "$home/bin/sh"
# The tabs' shell is the same script at another path: an app hands a shell equal
# to SHELL back to libghostty, which starts the account's own from its record.
mkdir -p "$home/bin/tab"
cp "$home/bin/sh" "$home/bin/tab/sh"

# A blinking cursor lands in some shots and not others.
mkdir -p "$home/.config/ghostty"
cat > "$home/.config/ghostty/config" <<'EOF'
cursor-style-blink = false
EOF

export HOME="$home"
export GIT_CONFIG_GLOBAL="$home/.gitconfig"
export GIT_CONFIG_NOSYSTEM=1
export TZ=UTC
export LC_ALL=C
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

commit_at() {
    local repository=$1 date=$2 message=$3
    GIT_AUTHOR_DATE="$date" GIT_COMMITTER_DATE="$date" \
        git -C "$repository" commit --quiet --no-verify -m "$message"
}

write() {
    mkdir -p "$(dirname "$1")"
    cat > "$1"
}

# Upstream refs and config by hand: a remote on GitHub that is never fetched
# from, which the pull request stand-in matches by owner and name.
track() {
    local repository=$1 branch=$2
    git -C "$repository" update-ref "refs/remotes/origin/$branch" "refs/heads/$branch"
    git -C "$repository" config "branch.$branch.remote" origin
    git -C "$repository" config "branch.$branch.merge" "refs/heads/$branch"
}

write_png() {
    python3 -I - "$1" <<'PY'
import struct, sys, zlib

width, height = 160, 100
rows = bytearray()
for y in range(height):
    rows.append(0)
    for x in range(width):
        inside = (x - 80) ** 2 + (y - 50) ** 2 < 30 ** 2
        if inside:
            rows += bytes((250, 200, 60))
        else:
            rows += bytes((40 + x // 2, 90 + y, 180 - x // 3))

def chunk(kind, data):
    body = kind + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
       + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b""))
with open(sys.argv[1], "wb") as out:
    out.write(png)
PY
}

widgets="$code/widgets"
git init --quiet "$widgets"
git -C "$widgets" remote add origin https://github.com/acme/widgets.git

write "$widgets/Cargo.toml" <<'EOF'
[package]
name = "widgets"
version = "0.3.0"
edition = "2021"

[dependencies]
EOF
write "$widgets/.gitignore" <<'EOF'
/target
EOF
write "$widgets/src/lib.rs" <<'EOF'
//! Reads and writes `.widget` files.

pub mod parser;

/// A widget as a file describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub name: String,
    pub size: u32,
    pub tags: Vec<String>,
}

impl Widget {
    pub fn new(name: &str, size: u32) -> Self {
        Self { name: name.to_string(), size, tags: Vec::new() }
    }

    pub fn is_large(&self) -> bool {
        self.size > 100
    }
}
EOF
git -C "$widgets" add -A
commit_at "$widgets" "2024-03-04T10:00:00Z" "Start the widget crate"

write "$widgets/src/parser.rs" <<'EOF'
use crate::Widget;

#[derive(Debug, PartialEq)]
pub enum ParseError {
    MissingName,
    BadSize(String),
}

/// Parses one `name: size` line.
pub fn parse_line(line: &str) -> Result<Widget, ParseError> {
    let (name, size) = line.split_once(':').ok_or(ParseError::MissingName)?;
    let size = size
        .trim()
        .parse::<u32>()
        .map_err(|_| ParseError::BadSize(size.trim().to_string()))?;
    Ok(Widget::new(name.trim(), size))
}

pub fn parse(text: &str) -> Vec<Result<Widget, ParseError>> {
    text.lines().map(parse_line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_name_and_a_size() {
        assert_eq!(parse_line("bolt: 12"), Ok(Widget::new("bolt", 12)));
    }
}
EOF
git -C "$widgets" add -A
commit_at "$widgets" "2024-03-11T10:00:00Z" "Add the parser"

write "$widgets/README.md" <<'EOF'
<p align="center">
  <img src="docs/logo.svg" alt="Widgets logo" width="96">
</p>

<h1 align="center">Widgets</h1>

Widgets reads and writes `.widget` files, a plain format for **parts lists**.
See [the format](docs/format.md) for every field.

## Formats

| Format | Extension | Streams | Since |
| :----- | :-------: | ------: | ----- |
| Plain  | `.widget` |     yes | 0.1   |
| Packed |   `.wpk`  |      no | 0.3   |
| ~~XML~~ |  `.wxml` |      no | never |

## Usage

```rust
let widgets = widgets::parser::parse("bolt: 12\nnut: 4");
assert_eq!(widgets.len(), 2);
```

<details open>
<summary>Building from source</summary>

1. Install Rust 1.80 or later.
2. Run `cargo build --release`.

</details>

- [x] Parser
- [ ] Fuzzy search
- [ ] Packed writer

> **Note**
> Sizes are whole millimetres.

<kbd>Cmd</kbd> + <kbd>K</kbd> opens the widget picker.

![A widget board](assets/board.png)
EOF
write "$widgets/docs/format.md" <<'EOF'
# The widget format

One widget a line: its name, a colon and its size in millimetres.

    bolt: 12
    nut: 4
EOF
write "$widgets/docs/logo.svg" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240" viewBox="0 0 240 240">
  <rect x="10" y="10" width="220" height="220" rx="36" fill="#2f6fde"/>
  <circle cx="120" cy="120" r="70" fill="#ffffff"/>
  <polygon points="120,62 170,150 70,150" fill="#f2a93b"/>
  <rect x="96" y="160" width="48" height="16" rx="8" fill="#1d3f7a"/>
</svg>
EOF
mkdir -p "$widgets/assets"
write_png "$widgets/assets/board.png"
git -C "$widgets" add -A
commit_at "$widgets" "2024-03-18T10:00:00Z" "Document the widget format"

write "$widgets/src/main.rs" <<'EOF'
use std::{env, fs, process};

fn main() {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: widgets FILE");
        process::exit(64);
    };
    let text = fs::read_to_string(&path).unwrap_or_else(|error| {
        eprintln!("{path}: {error}");
        process::exit(66);
    });
    for widget in widgets::parser::parse(&text) {
        match widget {
            Ok(widget) => println!("{} ({} mm)", widget.name, widget.size),
            Err(error) => eprintln!("skipped: {error:?}"),
        }
    }
}
EOF
write "$widgets/scripts/release.sh" <<'EOF'
#!/bin/sh
set -eu
version=$(grep '^version' Cargo.toml | cut -d '"' -f 2)
cargo test --quiet
git tag "v$version"
echo "tagged v$version"
EOF
git -C "$widgets" add -A
commit_at "$widgets" "2024-03-25T10:00:00Z" "Add the command line tool"
git -C "$widgets" branch release/1.0
track "$widgets" main

git -C "$widgets" branch feature/search
git -C "$widgets" branch fix/parser-crash HEAD~1
search="$code/widgets-search"
parser="$code/widgets-parser-crash"
git -C "$widgets" worktree add --quiet "$search" feature/search
git -C "$widgets" worktree add --quiet "$parser" fix/parser-crash

write "$search/src/search.rs" <<'EOF'
use crate::Widget;

/// Scores how well `query` matches `name`: every query letter must appear in
/// order, and letters next to each other score more.
pub fn score(query: &str, name: &str) -> Option<u32> {
    let mut score = 0;
    let mut last = None;
    let mut letters = name.char_indices();
    for wanted in query.chars() {
        let (index, _) = letters.find(|(_, letter)| letter.eq_ignore_ascii_case(&wanted))?;
        score += if last == Some(index.wrapping_sub(1)) { 3 } else { 1 };
        last = Some(index);
    }
    Some(score)
}

pub fn search<'a>(query: &str, widgets: &'a [Widget]) -> Vec<&'a Widget> {
    let mut found: Vec<_> = widgets
        .iter()
        .filter_map(|widget| score(query, &widget.name).map(|score| (score, widget)))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, widget)| widget).collect()
}
EOF
git -C "$search" add -A
commit_at "$search" "2024-04-02T10:00:00Z" "Add fuzzy search"
track "$widgets" feature/search

write "$parser/src/parser.rs.new" < "$parser/src/parser.rs"
sed 's|    let (name, size) = line.split_once|    if line.trim().is_empty() {\
        return Err(ParseError::MissingName);\
    }\
    let (name, size) = line.split_once|' "$parser/src/parser.rs.new" > "$parser/src/parser.rs"
rm "$parser/src/parser.rs.new"
git -C "$parser" add -A
commit_at "$parser" "2024-04-05T10:00:00Z" "Refuse an empty line"
track "$widgets" fix/parser-crash

# The search worktree's uncommitted changes: modified, added, deleted, untracked.
write "$search/src/lib.rs" <<'EOF'
//! Reads and writes `.widget` files, and finds them by name.

pub mod parser;
pub mod search;

/// A widget as a file describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub name: String,
    pub size: u32,
    pub tags: Vec<String>,
}

impl Widget {
    pub fn new(name: &str, size: u32) -> Self {
        Self { name: name.to_string(), size, tags: Vec::new() }
    }

    pub fn tagged(mut self, tag: &str) -> Self {
        self.tags.push(tag.to_string());
        self
    }

    pub fn is_large(&self) -> bool {
        self.size >= 100
    }
}
EOF
write "$search/README.md.new" < "$search/README.md"
sed -e 's/- \[ \] Fuzzy search/- [x] Fuzzy search/' \
    -e 's/a plain format for \*\*parts lists\*\*/a plain format for **parts lists**, and finds them by name/' \
    "$search/README.md.new" > "$search/README.md"
rm "$search/README.md.new"
write "$search/src/ranking.rs" <<'EOF'
/// Breaks a tie between two equal scores: the shorter name first.
pub fn tie_break(a: &str, b: &str) -> std::cmp::Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}
EOF
git -C "$search" add src/ranking.rs
rm "$search/docs/format.md"
write "$search/notes/todo.txt" <<'EOF'
- rank exact prefixes first
- keep the query's case when it has a capital
EOF

scripts="$code/scripts"
git init --quiet "$scripts"
write "$scripts/README.md" <<'EOF'
# Scripts

Small tools for the widget workshop.
EOF
write "$scripts/report.py" <<'EOF'
"""Prints a stock report from a widgets file."""

import sys
from collections import Counter
from dataclasses import dataclass


@dataclass(frozen=True)
class Line:
    name: str
    size: int


def read(path: str) -> list[Line]:
    lines = []
    with open(path, encoding="utf-8") as handle:
        for text in handle:
            name, _, size = text.partition(":")
            if size.strip().isdigit():
                lines.append(Line(name.strip(), int(size)))
    return lines


def main() -> int:
    counts = Counter(line.name for line in read(sys.argv[1]))
    for name, count in counts.most_common():
        print(f"{name:<12} {count:>4}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
EOF
git -C "$scripts" add -A
commit_at "$scripts" "2024-02-12T10:00:00Z" "Add the stock report"
git -C "$scripts" branch chore/types
git -C "$scripts" worktree add --quiet "$code/scripts-types" chore/types
write "$code/scripts-types/report.py.new" < "$code/scripts-types/report.py"
sed 's/def main() -> int:/def main(argv: list[str] = sys.argv) -> int:/' \
    "$code/scripts-types/report.py.new" > "$code/scripts-types/report.py"
rm "$code/scripts-types/report.py.new"

site="$code/site"
git init --quiet "$site"
write "$site/package.json" <<'EOF'
{
  "name": "widgets-site",
  "private": true,
  "scripts": { "dev": "vite", "build": "vite build" }
}
EOF
write "$site/src/App.svelte" <<'EOF'
<script lang="ts">
  let query = $state('');
  let widgets = $props<{ names: string[] }>().names;
  let shown = $derived(widgets.filter((name) => name.includes(query)));
</script>

<input bind:value={query} placeholder="Find a widget" />
<ul>
  {#each shown as name (name)}
    <li class:large={name.length > 8}>{name}</li>
  {/each}
</ul>

<style>
  .large { font-weight: 600; }
</style>
EOF
git -C "$site" add -A
commit_at "$site" "2024-01-22T10:00:00Z" "Start the site"

touch -h -t "$fixed_mtime" "$code"
find "$code" -path '*/.git' -prune -o -exec touch -h -t "$fixed_mtime" {} +
for repository in "$widgets" "$search" "$parser" "$scripts" "$code/scripts-types" "$site"; do
    git -C "$repository" status --porcelain > /dev/null
done

search_head="$(git -C "$widgets" rev-parse feature/search)"
parser_head="$(git -C "$widgets" rev-parse fix/parser-crash)"

cat > "$scratch/services.json" <<EOF
{
  "pullRequests": [
    {
      "number": 42,
      "title": "Add fuzzy search",
      "state": "open",
      "review": "changes-requested",
      "headBranch": "feature/search",
      "headCommit": "$search_head",
      "headRepository": "acme/widgets",
      "baseBranch": "main",
      "updatedAt": "2024-04-03T09:30:00Z",
      "checks": [
        {"name": "test", "workflow": "ci", "status": "failed", "isRequired": true,
         "link": "https://example.com/acme/widgets/runs/1001",
         "log": "running 3 tests\\ntest search::finds_prefix ... FAILED\\n\\nfailures:\\n  left: Some(4)\\n right: Some(5)\\n"},
        {"name": "lint", "workflow": "ci", "status": "passed", "isRequired": true},
        {"name": "docs", "workflow": "pages", "status": "running"}
      ],
      "threads": [
        {"id": "T1", "path": "src/search.rs", "line": 11, "diffHunk": "@@ -0,0 +1,11 @@",
         "comments": [
           {"id": "C1", "author": "grace", "body": "Should a match at the start of a word score more?"},
           {"id": "C2", "author": "ada", "body": "Yes, I will add that before merging."}
         ]}
      ]
    }
  ],
  "ciRuns": [
    {
      "id": "run-1001", "branch": "feature/search", "commit": "$search_head",
      "subject": "Add fuzzy search", "status": "failed", "createdAt": "2024-04-02T10:05:00Z",
      "repository": "acme/widgets",
      "workflows": [
        {"name": "ci", "status": "failed", "jobs": [
          {"id": "j1", "name": "test", "status": "failed"},
          {"id": "j2", "name": "lint", "status": "passed"}]}
      ],
      "failures": [
        {"workflow": "ci", "job": "test", "text": "test search::finds_prefix ... FAILED\\n  left: Some(4)\\n right: Some(5)"}
      ]
    },
    {
      "id": "run-1002", "branch": "fix/parser-crash", "commit": "$parser_head",
      "subject": "Refuse an empty line", "status": "passed", "createdAt": "2024-04-05T10:05:00Z",
      "repository": "acme/widgets",
      "workflows": [
        {"name": "ci", "status": "passed", "jobs": [
          {"id": "j3", "name": "test", "status": "passed"},
          {"id": "j4", "name": "lint", "status": "passed"}]}
      ]
    }
  ]
}
EOF

printf '%s\n' "$widgets" "$scripts" "$site" > "$scratch/projects.txt"
echo "fixture ready in $scratch, home $home"
