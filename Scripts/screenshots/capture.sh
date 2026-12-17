#!/bin/bash
# Shoots every view the helper reaches in each built-in theme, under the appearance
# macOS is in, from fixture.sh's state, without a click or a keystroke.
set -euo pipefail

if [ $# -ne 3 ]; then
    echo "usage: $0 <app-binary> <helper-binary> <out-dir>" >&2
    exit 64
fi

app=$1
helper=$2
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
mkdir -p "$3"
out="$(cd "$3" && pwd -P)"

# fixture.sh's short link; the socket path has to fit in sun_path.
fixture=/tmp/mss
home="$fixture/home"
state_dir="$home/Library/Application Support/Multishell"
clean_path=/usr/bin:/bin:/usr/sbin:/sbin

# The theme a fresh state file starts on.
default_theme=multishell.dark
themes=(
    multishell.dark multishell.light
    catppuccin-frappe catppuccin-latte catppuccin-macchiato catppuccin-mocha
    dracula github-dark-default github-light-default nord one-dark solarized-light
)
# -AppleInterfaceStyle and a scratch .GlobalPreferences both left the windows
# light, so a run shoots the appearance macOS is in, and dark needs a second run.
if [ "$(defaults read -g AppleInterfaceStyle 2> /dev/null)" = Dark ]; then
    appearance=dark
else
    appearance=light
fi
# A partial run for checking the script: CAPTURE_THEMES="nord".
if [ -n "${CAPTURE_THEMES:-}" ]; then read -r -a themes <<< "$CAPTURE_THEMES"; fi
app_settings_pages=(
    general worktrees-new worktrees-existing terminal agent-settings agent-hooks
    notifications appearance shortcuts-file shortcuts-edit shortcuts-view shortcuts-terminal
)
project_settings_pages=(
    general worktrees hooks-create hooks-delete hooks-environment terminal agents
    actions integrations
)

# Seconds a view is given to draw before it is shot: a file tab reads and
# highlights off the main thread, and a rendered page loads in WebKit.
settle=1
page_settle=3
# Each show reads the checks and jobs again, stand-in or not: 3 s caught every
# pull request page still reading, 8 s drew it whole.
service_read=8

for required in "$app" "$helper"; do
    if [ ! -x "$required" ]; then
        echo "$required is not executable" >&2
        exit 1
    fi
done
for required in "$fixture/services.json" "$fixture/projects.txt" "$home/bin/sh"; do
    if [ ! -e "$required" ]; then
        echo "$required is missing: run Scripts/screenshots/fixture.sh first" >&2
        exit 1
    fi
done

# Under the installed app's own id, a run would share its preferences and its
# notification permission.
plist="$(dirname "$(dirname "$app")")/Info.plist"
if [ "$(plutil -extract CFBundleIdentifier raw "$plist" 2> /dev/null)" = io.multishell.app ]; then
    bundle="$(dirname "$(dirname "$(dirname "$app")")")"
    echo "$bundle has the installed app's id; give this copy its own first:" >&2
    echo "  plutil -replace CFBundleIdentifier -string io.multishell.app.capture '$plist'" >&2
    echo "  codesign --force --deep --sign - '$bundle'" >&2
    exit 1
fi

ms() {
    env -i HOME="$home" CFFIXED_USER_HOME="$home" HISTFILE= PATH="$clean_path" \
        NO_COLOR=1 TZ=UTC "$helper" "$@"
}

app_pid=""

stop_app() {
    [ -n "$app_pid" ] || return 0
    ms quit --force > /dev/null 2>&1 || true
    local waited=0
    while kill -0 "$app_pid" 2> /dev/null && [ $waited -lt 20 ]; do
        sleep 0.5
        waited=$((waited + 1))
    done
    if kill -0 "$app_pid" 2> /dev/null; then
        echo "app $app_pid ignored quit --force; stopping it" >&2
        kill "$app_pid" 2> /dev/null || true
    fi
    wait "$app_pid" 2> /dev/null || true
    app_pid=""
}
# The daemon outlives the app, holding the fixture's shells.
trap 'stop_app; ms daemon stop >/dev/null 2>&1 || true' EXIT

launch() {
    if ms info > /dev/null 2>&1; then
        echo "an app already answers on $home; quit it first" >&2
        exit 1
    fi
    # Each launch starts from no app state, so light and dark see the same steps.
    rm -rf "$state_dir"*
    env -i HOME="$home" CFFIXED_USER_HOME="$home" SHELL="$home/bin/sh" HISTFILE= \
        PATH="$clean_path" LANG=en_US.UTF-8 TZ=UTC \
        "$app" -AppleLanguages '(en)' -AppleLocale en_US \
        > "$out/app-$appearance.log" 2>&1 &
    app_pid=$!
    local tries=0
    until ms info > /dev/null 2>&1; do
        tries=$((tries + 1))
        if [ $tries -gt 120 ] || ! kill -0 "$app_pid" 2> /dev/null; then
            echo "the app did not answer; see $out/app-$appearance.log" >&2
            exit 1
        fi
        sleep 0.5
    done
}

# Ids hash the worktree's real path, so they are looked up, never written down.
worktree_id() {
    local project=$1 branch=$2
    ms worktrees list | jq -r --arg branch "$branch" --arg project "$project" \
        '.[] | select(.branch == $branch and .project == $project) | .id'
}

panel_is_open() {
    ms config global set filesPanelMode files
    ms files list > /dev/null 2>&1
}

show_panel_page() {
    panel_is_open || ms ui menu "View > Files Pane"
    ms config global set filesPanelMode "$1"
}

hide_panel() {
    if panel_is_open; then ms ui menu "View > Files Pane"; fi
}

current_theme=""

shot() {
    local view=$1
    shift
    local file="$out/$view--$current_theme--$appearance.png"
    sleep "$settle"
    ms debug screenshot "$file" "$@" > /dev/null
    echo "$(basename "$file")"
}

set_up() {
    ms config global set trashesRemovedWorktrees false
    ms config global set opensTerminalOnSelect false
    ms config global set defaultShell "$home/bin/tab/sh"
    ms window size 1280 800
    # Before any project, so no read reaches gh or circleci.
    ms debug services stand-in "$fixture/services.json"
    local project_path
    while IFS= read -r project_path; do
        ms projects add "$project_path" > /dev/null
    done < "$fixture/projects.txt"
    ms debug services stand-in "$fixture/services.json"

    local widgets scripts site
    widgets=$(ms projects list | jq -r '.[] | select(.name == "widgets") | .id')
    scripts=$(ms projects list | jq -r '.[] | select(.name == "scripts") | .id')
    site=$(ms projects list | jq -r '.[] | select(.name == "site") | .id')
    widgets_project=$widgets
    w_search=$(worktree_id "$widgets" feature/search)
    w_parser=$(worktree_id "$widgets" fix/parser-crash)
    w_types=$(worktree_id "$scripts" chore/types)
    w_site=$(worktree_id "$site" main)

    ms worktrees select "$w_search"
    local opened
    opened=$(ms tabs open "$w_search")
    t_shell=$(jq -r .tab <<< "$opened")
    p_shell=$(jq -r .pane <<< "$opened")
    t_log=$(ms tabs open "$w_search" -- git log --graph --oneline --decorate --all | jq -r .tab)
    t_lib=$(ms tabs open-file "$w_search" src/lib.rs | jq -r .tab)
    t_search_rs=$(ms tabs open-file "$w_search" src/search.rs | jq -r .tab)
    t_readme=$(ms tabs open-file "$w_search" README.md | jq -r .tab)
    t_logo=$(ms tabs open-file "$w_search" docs/logo.svg | jq -r .tab)
    t_image=$(ms tabs open-file "$w_search" assets/board.png | jq -r .tab)
    t_all=$(ms tabs open-all-changes "$w_search" | jq -r .tab)

    opened=$(ms tabs open "$w_parser")
    t_split=$(jq -r .tab <<< "$opened")
    local p_left p_right p_below
    p_left=$(jq -r .pane <<< "$opened")
    p_right=$(ms panes split --tab "$t_split" | jq -r .pane)
    p_below=$(ms panes split --down --tab "$t_split" | jq -r .pane)
    t_show=$(ms tabs open "$w_parser" -- git show --stat HEAD | jq -r .tab)
    ms tabs move "$t_show" --new-group > /dev/null
    ms tabs open-file "$w_parser" src/parser.rs > /dev/null

    opened=$(ms tabs open "$w_types")
    local p_types
    p_types=$(jq -r .pane <<< "$opened")
    ms tabs open "$w_site" > /dev/null

    ms debug report "$p_shell" running --agent claude > /dev/null
    ms debug report "$p_left" attention --agent codex \
        --message "Allow edits to src/parser.rs?" > /dev/null
    ms debug report "$p_right" done --agent claude > /dev/null
    ms debug report "$p_below" idle --agent gemini > /dev/null
    ms debug report "$p_types" error --agent claude --message "Tests failed" > /dev/null

    ms worktrees select "$w_search"
    ms tabs select "$t_lib"
    sleep "$page_settle"
    ms review add src/lib.rs 19-22 "Should tagged() refuse a tag it already has?" \
        --worktree "$w_search" > /dev/null
    ms review add src/lib.rs 25 "Is 100 itself large? The README says over 100." \
        --worktree "$w_search" > /dev/null

}

capture_main_views() {
    hide_panel
    ms config global set fileTabLayout unified
    ms config global set fileTabRendering source

    ms worktrees select "$w_search"
    ms tabs select "$t_shell"
    shot sidebar
    ms ui filter search
    shot sidebar-filtered
    ms ui filter

    ms tabs select "$t_log"
    shot terminal

    ms tabs select "$t_lib"
    shot file-unified
    ms config global set fileTabLayout split
    shot file-split
    ms tabs select "$t_all"
    shot all-changes-split
    ms config global set fileTabLayout unified
    shot all-changes-unified

    ms tabs select "$t_search_rs"
    shot file-highlighted
    ms tabs select "$t_image"
    shot image
    ms tabs select "$t_readme"
    shot markdown-source
    ms config global set fileTabRendering rendered
    sleep "$page_settle"
    shot markdown-rendered
    ms tabs select "$t_logo"
    sleep "$page_settle"
    shot svg-rendered
    ms config global set fileTabRendering source

    ms worktrees select "$w_parser"
    ms tabs select "$t_split"
    shot groups-and-splits

    ms worktrees select "$w_search"
    ms tabs select "$t_lib"
    show_panel_page files
    shot panel-files
    show_panel_page git
    shot panel-changes
    show_panel_page search
    ms files search widget > /dev/null
    shot panel-search
    show_panel_page review
    shot panel-review
    ms ui show pull-request "$w_search"
    sleep "$service_read"
    shot panel-pull-request
    ms ui show ci "$w_search"
    sleep "$service_read"
    shot panel-ci
    hide_panel

    ms tabs select "$t_shell"
    ms ui switcher > /dev/null
    shot quick-switcher
    ms ui switcher lib --scope files > /dev/null
    shot quick-switcher-files
    ms ui dismiss > /dev/null

    ms ui show board
    shot agents-dashboard
    ms ui show all-terminals
    shot agents-dashboard-all-terminals
    ms ui hide all-terminals
    ms ui hide board

    ms debug tools on
    ms debug info show
    sleep "$settle"
    shot debug-info
    ms debug info hide
    ms debug tools off
}

capture_settings() {
    local page
    for page in "${app_settings_pages[@]}"; do
        ms ui show settings --page "$page"
        shot "settings-$page" --settings
    done
    for page in "${project_settings_pages[@]}"; do
        ms ui show project-settings "$widgets_project" --page "$page"
        shot "project-settings-$page" --settings
    done
    ms ui hide settings
}

# A partial run replaces only the shots it takes, and neither replaces the other appearance's.
if [ -z "${CAPTURE_THEMES:-}" ]; then rm -f "$out"/*--"$appearance".png; fi
launch
set_up
for theme in "${themes[@]}"; do
    current_theme=$theme
    ms config global set themeID "$theme"
    capture_main_views
    # The settings window follows the system appearance, never the theme.
    if [ "$theme" = "$default_theme" ]; then capture_settings; fi
done
stop_app

write_index() {
    local view
    {
        echo "# Screenshots"
        echo
        echo "Taken by Scripts/screenshots/capture.sh from $(basename "$app") on $(date -u +%Y-%m-%d)."
        echo "Named \`<view>--<theme>--<light|dark>.png\`; MISSING.md lists the views it cannot reach."
        echo "The settings window follows the system appearance and not the theme, so its"
        echo "pages, \`settings-*\` and \`project-settings-*\`, are shot under $default_theme alone."
        echo
        echo "## Other files"
        echo
        ls "$out" | grep -v '\.png$' | grep -v '^INDEX\.md$' | sed 's/^/- /'
        echo "- INDEX.md"
        for view in $(ls "$out" | sed -n 's/--.*\.png$//p' | sort -u); do
            echo
            echo "## $view"
            echo
            ls "$out" | grep "^$view--" | sed 's/^/- /'
        done
    } > "$out/INDEX.md"
}

cp "$root/Scripts/screenshots/MISSING.md" "$out/MISSING.md"
write_index
