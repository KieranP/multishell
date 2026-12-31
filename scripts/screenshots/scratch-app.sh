# shellcheck shell=bash disable=SC2154
# Sourced: a scratch folder, and launching, driving and shooting this app in a home inside it.
# The caller sets app, helper, home, fixture and window_size, then launches.
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
. "$root/scripts/screenshots/app-driving.sh"
# Seconds a view is given to draw before it is shot.
settle=2

# Under /tmp, as a socket's path over 103 bytes sends a Mac's zsh round by the helper.
scratch="$(mktemp -d /tmp/msXXXXXX)"
app_log="$scratch/app.log"
mkdir "$scratch/tmp"

build_debug_app() {
    cargo build --manifest-path "$root/Cargo.toml" -p multishell -p multishell-cli
    local target_dir="${CARGO_TARGET_DIR:-$root/target}"
    case "$target_dir" in
        /*) ;;
        *) target_dir="$PWD/$target_dir" ;;
    esac
    app="$target_dir/debug/Multishell"
    helper="$target_dir/debug/multishell-cli"
}

clean_up() {
    local status=$?
    stop_app
    if [ $status -ne 0 ] && [ -s "$app_log" ]; then
        echo "the app's log:" >&2
        cat "$app_log" >&2
    fi
    rm -rf "$scratch"
}
trap clean_up EXIT

# launch [<variable>=<value>...]: starts the app, given those too.
launch() {
    local display=()
    if [ "$(uname -s)" = Linux ]; then
        display=(DISPLAY="$DISPLAY" XAUTHORITY="${XAUTHORITY:-}" GPUI_X11_SCALE_FACTOR=2)
    fi
    start_app "$app_log" TMPDIR="$scratch/tmp" ${display[@]+"${display[@]}"} \
        MULTISHELL_WINDOW_SIZE="$window_size" "$@" "$app"
}

# Ids hash the worktree's real path, so they are looked up, never written down.
# Through Python, as the Linux image has no jq.
worktree_on_branch() {
    ms worktrees list | python3 -I -c '
import json, sys
print(next(it["id"] for it in json.load(sys.stdin) if it.get("branch") == sys.argv[1]))' "$1"
}

# open_tab <worktree> [-- <command>...]: prints its pane's id.
open_tab() {
    ms tabs open "$@" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["pane"])'
}

# shoot <file> [--pane <pane> | --settings]: prints the file.
shoot() {
    local shot="$1"
    shift
    rm -f "$shot"
    sleep "$settle"
    ms debug screenshot "$shot" "$@" > /dev/null
    if [ ! -s "$shot" ]; then
        echo "the app saved no screenshot at $shot" >&2
        exit 1
    fi
    echo "$shot"
}
