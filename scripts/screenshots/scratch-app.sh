# shellcheck shell=bash disable=SC2154
# Sourced: a scratch folder, this app in a home inside it, and the helper calls
# that drive it. The caller sets app, helper, home, fixture and window_size, then launches.
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
clean_path=/usr/bin:/bin
# Half-second polls for the app to answer, and for it to quit.
answer_polls=120
quit_polls=20
# Seconds a view is given to draw before it is shot.
settle=2

# Under /tmp, as the socket is inside and its path may be 104 bytes at most.
scratch="$(mktemp -d /tmp/msXXXXXX)"
app_log="$scratch/app.log"
app_pid=""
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

ms() {
    env -i HOME="$home" CFFIXED_USER_HOME="$home" HISTFILE= PATH="$clean_path" \
        NO_COLOR=1 "$helper" "$@"
}

stop_app() {
    [ -n "$app_pid" ] || return 0
    ms quit --force > /dev/null 2>&1 || true
    local polls=0
    while kill -0 "$app_pid" 2> /dev/null && [ $polls -lt $quit_polls ]; do
        sleep 0.5
        polls=$((polls + 1))
    done
    if kill -0 "$app_pid" 2> /dev/null; then
        echo "the app did not quit within $((quit_polls / 2))s; stopping it" >&2
        kill "$app_pid" 2> /dev/null || true
    fi
    wait "$app_pid" 2> /dev/null || true
    app_pid=""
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
    env -i HOME="$home" CFFIXED_USER_HOME="$home" ZDOTDIR="$home" TMPDIR="$scratch/tmp" \
        HISTFILE= PATH="$clean_path" SHELL="$home/bin/sh" ${display[@]+"${display[@]}"} \
        MULTISHELL_UNATTENDED=1 MULTISHELL_WINDOW_SIZE="$window_size" \
        "$@" "$app" > "$app_log" 2>&1 &
    app_pid=$!
    local polls=0
    until ms info > /dev/null 2>&1; do
        polls=$((polls + 1))
        if [ $polls -gt $answer_polls ] || ! kill -0 "$app_pid" 2> /dev/null; then
            echo "the app did not answer" >&2
            exit 1
        fi
        sleep 0.5
    done
}

add_projects() {
    # Before any project, so no read reaches gh or circleci, and again after, so
    # the rows' pull requests are read before the shot.
    ms debug services stand-in "$fixture/services.json"
    local project_path
    while IFS= read -r project_path; do
        ms projects add "$project_path" > /dev/null
    done < "$fixture/projects.txt"
    ms debug services stand-in "$fixture/services.json"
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
