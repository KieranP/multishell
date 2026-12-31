#!/bin/bash
# Draws the app's views with every theme colour white, then black, and fails on a pixel of any
# other: a part the theme does not reach. On a Mac only. docs/design/appearance/themes.md.
set -euo pipefail

if [ $# -gt 1 ]; then
    echo "usage: $0 [<dir to keep the shots of strays in>]" >&2
    exit 64
fi
if [ "$(uname -s)" != Darwin ]; then
    echo "the theme audit reads its shots with sips, which only a Mac has" >&2
    exit 1
fi

. "$(dirname "${BASH_SOURCE[0]}")/scratch-app.sh"
. "$root/scripts/screenshots/files-panel.sh"
kept_shots="${1:-}"
if [ -n "$kept_shots" ]; then
    mkdir -p "$kept_shots"
    kept_shots="$(cd "$kept_shots" && pwd -P)"
fi
window_size=1280x800
settle=0.7
# What themes.md leaves in the system's colors, in the pixels of a shot: a check box, and the
# pull request page's Merge button.
check_box=32x32
merge_button=126x40
# Debug Info's graphs start empty.
debug_readings=5
build_debug_app

"$root/scripts/screenshots/fixture.sh" "$scratch/fixture" "$scratch/f"
fixture="$scratch/f"
home="$fixture/home"

# shellcheck disable=SC2119
launch
ms config global set opensTerminalOnSelect false
add_projects
worktree="$(worktree_on_branch feature/search)"
ms worktrees select "$worktree"

themes="$(ms info | python3 -I -c '
import json, os, sys
print(os.path.join(os.path.dirname(json.load(sys.stdin)["stateFile"]), "themes"))')"
mkdir -p "$themes"

# write_theme <id> <hex>: the base theme with every colour it sets made <hex>.
write_theme() {
    python3 -I - "$root/crates/multishell-ui/resources/themes/multishell.dark.json" "$1" "$2" \
        > "$themes/$1.json" <<'PY'
import re, sys

base, theme_id, color = sys.argv[1:]
text = open(base, encoding="utf-8").read()
text = re.sub(r'"#[0-9a-fA-F]{3,8}"', f'"{color}"', text)
print(text.replace('"multishell.dark"', f'"{theme_id}"'))
PY
}

# The app reads a saved theme a moment after its folder changes.
choose_theme() {
    local tries=0
    until ms config global set themeID "$1" 2> /dev/null; do
        tries=$((tries + 1))
        if [ $tries -gt 20 ]; then
            echo "the app never read the theme $1" >&2
            return 1
        fi
        sleep 0.25
    done
}

strays=0

# check <view> [<width>x<height>...]: shoots the window and lists what is not the theme's
# color, but for parts of those sizes.
check() {
    local view="$1-$theme"
    shift
    shoot "$scratch/$view.png" > /dev/null
    sips -s format bmp "$scratch/$view.png" --out "$scratch/$view.bmp" > /dev/null
    if ! "$root/scripts/screenshots/stray-colors.py" "$scratch/$view.bmp" "$color" "$view" "$@"; then
        strays=$((strays + 1))
        if [ -n "$kept_shots" ]; then cp "$scratch/$view.png" "$kept_shots/"; fi
    fi
    rm -f "$scratch/$view.png" "$scratch/$view.bmp"
}

printed_tab() {
    python3 -I -c 'import json, sys; print(json.load(sys.stdin)["tab"])'
}

# A card in each of the dashboard's columns.
for state in attention running "done" idle error; do
    ms debug report "$(open_tab "$worktree")" "$state" --agent claude > /dev/null
done
shell_tab="$(ms tabs open "$worktree" | printed_tab)"
ms panes split --tab "$shell_tab" > /dev/null
ms tabs open-file "$worktree" src/lib.rs > /dev/null
ms review add src/lib.rs 19-22 "Should tagged() refuse a tag it already has?" \
    --worktree "$worktree" > /dev/null
all_changes="$(ms tabs open-all-changes "$worktree" | printed_tab)"

for theme in audit-white audit-black; do
    if [ $theme = audit-white ]; then color='#ffffff'; else color='#000000'; fi
    write_theme $theme $color
    choose_theme $theme

    hide_panel
    ms tabs select "$shell_tab"
    check terminal
    ms ui filter search
    check sidebar-filtered
    ms ui filter
    ms tabs open-file "$worktree" src/lib.rs > /dev/null
    check file
    ms tabs select "$all_changes"
    check all-changes

    for page in files git review; do
        show_panel_page $page
        check "panel-$page"
    done
    show_panel_page search
    ms files search widget > /dev/null
    check panel-search
    show_service_page pull-request "$worktree"
    check panel-pull-request $check_box $merge_button
    show_service_page ci "$worktree"
    check panel-ci $check_box
    hide_panel

    ms ui switcher lib > /dev/null
    check quick-switcher
    ms ui dismiss > /dev/null
    ms ui show board
    check agents-dashboard
    ms ui hide board
    ms debug tools on
    ms debug info show
    sleep $debug_readings
    check debug-info
    ms debug info hide
    ms debug tools off
done

if [ $strays -gt 0 ]; then
    echo "$strays views drew a color the theme does not set" >&2
    exit 1
fi
echo "every view drew only the theme's colors"
