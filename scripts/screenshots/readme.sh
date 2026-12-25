#!/bin/bash
# Saves README.md's pictures in <out-dir>, light and dark, and the page's copies in its small/.
# Shoots a bundle, or builds this app. On a Mac only, for its fonts at a Retina screen's scale.
set -euo pipefail

if [ $# -lt 1 ] || [ $# -gt 2 ]; then
    echo "usage: $0 <out-dir> [<Multishell.app>]" >&2
    exit 64
fi

for tool in magick oxipng; do
    if ! command -v "$tool" > /dev/null; then
        echo "$tool is missing: brew install imagemagick oxipng" >&2
        exit 1
    fi
done

. "$(dirname "${BASH_SOURCE[0]}")/scratch-app.sh"
. "$(dirname "${BASH_SOURCE[0]}")/files-panel.sh"
mkdir -p "$1/small"
out="$(cd "$1" && pwd -P)"
window_size=1680x1000
if [ $# -eq 2 ]; then
    app="$2/Contents/MacOS/Multishell"
    helper="$2/Contents/Helpers/multishell"
else
    build_debug_app
fi

# Under its real path, so the app and the prompts write the home as ~.
fixture="$(cd "$scratch" && pwd -P)"
home="$fixture/home"
"$root/scripts/screenshots/readme-fixture.sh" "$fixture"

# How long the agents have been at it before the first picture, for their times.
agent_age="${README_AGENT_AGE:-240}"
sidebar_width=320
changes_panel_width=280
service_panel_width=340
# A page's read of the checks or jobs, stand-in or not.
service_read=8

# json_field <key>...: the value under the keys of the JSON on standard input.
json_field() {
    python3 -I -c '
import json, sys
value = json.load(sys.stdin)
for key in sys.argv[1:]:
    value = value[key]
print(value)' "$@"
}

worktree_in() {
    ms worktrees list | python3 -I -c '
import json, sys
print(next(it["id"] for it in json.load(sys.stdin) if it["path"].endswith(sys.argv[1])))' "/$1"
}

tab_of() {
    ms panes show "$1" | json_field tab
}

# agent_tab <worktree> <agent> <state> <title> [<screen> [<message>]]: prints its pane.
agent_tab() {
    local worktree=$1 agent=$2 state=$3 title=$4 screen=${5:-} message=${6:-}
    local pane
    pane="$(open_tab "$worktree" -- "$home/bin/agent-screen" "$title" \
        ${screen:+"$home/screens/$screen"})"
    # Its title lands a dot of its own, which must not follow the report's.
    ms panes wait "$pane" --state "done" > /dev/null
    ms debug report "$pane" "$state" --agent "$agent" ${message:+--message "$message"} > /dev/null
    echo "$pane"
}

# shell_tab <worktree> [<state>]: prints its pane.
shell_tab() {
    local pane
    pane="$(open_tab "$1")"
    ms tabs rename "$(tab_of "$pane")" Shell > /dev/null
    if [ -n "${2:-}" ]; then ms debug report "$pane" "$2" > /dev/null; fi
    echo "$pane"
}

# A project's settings by name, its symbol and one of the theme's 16 colours.
set_icon() {
    local project
    project="$(ms projects list | python3 -I -c '
import json, sys
print(next(it["id"] for it in json.load(sys.stdin) if it["name"] == sys.argv[1]))' "$1")"
    ms config project "$project" set iconGlyph "$2" > /dev/null
    ms config project "$project" set iconTint "$3" > /dev/null
}

show_panel() {
    open_panel
    ms config global set filesPanelMode "$1"
    ms window panel-width "$2"
}

theme=""

# take [<name> <width>x<height>+<x>+<y> <small-size>]...: shoots the window
# once and cuts each picture out of it, in pixels.
take() {
    local whole="$scratch/whole.png"
    shoot "$whole" > /dev/null
    while [ $# -gt 0 ]; do
        cut_out "$whole" "$1" "$2" "$3"
        shift 3
    done
}

cut_out() {
    local whole=$1 name=$2 area=$3 small_size=$4
    local file="screenshot${name:+-$name}${theme:+-$theme}.png"
    magick "$whole" -crop "$area" +repage -alpha off -strip "PNG24:$out/$file"
    local size=${area%%+*}
    if [ "$(magick identify -format '%wx%h' "$out/$file")" != "$size" ]; then
        echo "$file is not $size: is this screen a Retina one?" >&2
        exit 1
    fi
    magick "$out/$file" -filter Lanczos -resize "$small_size!" -strip "PNG24:$out/small/$file"
    oxipng --quiet --opt max --strip safe "$out/$file" "$out/small/$file"
    echo "$file"
}

set_up_projects() {
    ms config global set opensTerminalOnSelect false
    ms config global set defaultShell "$home/bin/tab/sh"
    ms window sidebar-width "$sidebar_width"
    add_projects
    set_icon acme-api server.rack 4
    set_icon webapp globe 2
    set_icon infra cloud 5

    auth="$(worktree_in acme-api-worktrees/feat-auth)"
    limit="$(worktree_in acme-api-worktrees/fix-rate-limit)"
    ms worktrees select "$auth"
    ms config global set changeScope branch
    show_panel git "$changes_panel_width"
}

open_agents() {
    local api webapp deps dashboard infra cdn
    api="$(worktree_in Work/acme-api)"
    webapp="$(worktree_in Work/webapp)"
    deps="$(worktree_in webapp-worktrees/chore-deps)"
    dashboard="$(worktree_in webapp-worktrees/feat-dashboard)"
    infra="$(worktree_in Work/infra)"
    cdn="$(worktree_in infra-worktrees/ops-cdn)"

    asking_pane="$(agent_tab "$auth" claude idle \
        "Request authentication in auth.js and token.js" request-authentication)"
    agent_tab "$auth" opencode idle OpenCode > /dev/null
    agent_tab "$auth" gemini running Gemini > /dev/null
    local signature log
    signature="$(agent_tab "$auth" claude "done" \
        "Signature checking in src/middleware/token.js" signature-checking)"
    ms tabs move "$(tab_of "$signature")" --new-group > /dev/null
    agent_tab "$auth" codex idle Codex > /dev/null
    log="$(open_tab "$auth" -- git log --oneline)"
    ms tabs rename "$(tab_of "$log")" "git log" > /dev/null
    ms debug report "$log" "done" > /dev/null
    agent_tab "$auth" copilot idle Copilot > /dev/null
    ms panes split --down --tab "$(tab_of "$asking_pane")" > /dev/null
    ms worktrees resize-groups "$auth" 748 852 > /dev/null
    ms panes select "$signature"
    ms panes select "$asking_pane"

    agent_tab "$webapp" claude attention "Outdated npm dependencies" "" \
        "approve Bash: npm outdated" > /dev/null
    agent_tab "$limit" claude attention "Rate-limit WINDOW_MS comment" "" \
        "approve Update: ~/Work/acme-api-worktrees/fix-rate-limit/src/middleware/rate-limit.js" \
        > /dev/null
    agent_tab "$dashboard" gemini running "Ready (feat-dashboard)" > /dev/null
    agent_tab "$infra" claude idle "Claude Code" > /dev/null
    agent_tab "$cdn" codex idle ops-cdn > /dev/null
    agent_tab "$deps" codex idle chore-deps > /dev/null
    shell_tab "$api" "done" > /dev/null
    shell_tab "$limit" > /dev/null
    shell_tab "$webapp" > /dev/null
    shell_tab "$deps" "done" > /dev/null
    shell_tab "$dashboard" > /dev/null
    shell_tab "$infra" "done" > /dev/null
    shell_tab "$cdn" "done" > /dev/null
}

in_both_themes() {
    for theme in light dark; do
        ms config global set themeID "multishell.$theme"
        "$@"
    done
}

take_window() {
    take "" 3360x2000+0+0 1800x1071 \
        sidebar 640x1170+0+90 480x877 \
        panes 1014x1340+640+0 640x845 \
        git 560x660+2800+0 560x660
}

take_all_changes() { take all-changes 2158x1390+642+148 1100x708; }
take_diff() { take diff 2718x1030+642+80 1100x417; }
take_review() { take review 2718x1520+642+0 1100x615; }
take_pull_request() { take pr 680x880+2680+0 500x647; }
take_ci() { take ci 680x880+2680+0 500x647; }
take_handoff() { take handoff 680x1200+2680+0 480x847; }
take_switcher() { take switcher 1196x876+1082+172 1100x805; }
take_board() { take board 2717x865+643+0 1100x350; }

show_service_page() {
    ms window panel-width "$service_panel_width"
    ms ui show "$1" "$2"
    sleep "$service_read"
}

# An unattended window lays a view out only as it is shot, and what the view then
# reads or a terminal then draws is in the next shot.
lay_out() { shoot "$scratch/unused.png" > /dev/null; }

launch
set_up_projects
# Before the agents, whose tab groups would share its width.
ms config global set fileTabLayout unified
all_changes="$(ms tabs open-all-changes "$auth" | json_field tab)"
lay_out
in_both_themes take_all_changes
ms tabs close "$all_changes"

open_agents
lay_out
sleep "$agent_age"
in_both_themes take_window
show_service_page pull-request "$auth"
in_both_themes take_pull_request

ms ui switcher --scope agents > /dev/null
in_both_themes take_switcher
ms ui dismiss > /dev/null
hide_panel
ms ui show board
in_both_themes take_board
ms ui hide board

ms config global set changeScope modified
ms config global set fileTabLayout split
ms worktrees select "$limit"
ms tabs open-file "$limit" src/middleware/rate-limit.js > /dev/null
show_panel files "$changes_panel_width"
lay_out
in_both_themes take_diff

ms review add src/middleware/rate-limit.js 4 \
    "A token that stops calling keeps its entry forever. Delete the key once its list is empty." \
    --worktree "$limit" > /dev/null
ms review add src/middleware/rate-limit.js 16-19 \
    "Set X-RateLimit-Remaining to 0 on the 429 as well, so clients see why." \
    --worktree "$limit" > /dev/null
hide_panel
lay_out
in_both_themes take_review
show_service_page ci "$limit"
in_both_themes take_ci
ms window size 1680 600
show_service_page pull-request "$limit"
in_both_themes take_handoff
stop_app

# The Settings window follows the system, not the theme, so this starts it light.
theme=""
launch MULTISHELL_SETTINGS_APPEARANCE=light
ms config global set shortcuts.split-right cmd+backslash
ms ui show settings --page shortcuts-terminal
shoot "$scratch/settings.png" --settings > /dev/null
cut_out "$scratch/settings.png" shortcuts 1720x1280+0+0 1100x818
