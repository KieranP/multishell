# shellcheck shell=bash disable=SC2154
# Sourced: the helper calls that drive an app in a scratch home, and stopping it. The caller
# sets helper, home and fixture, then starts the app.
clean_path=/usr/bin:/bin:/usr/sbin:/sbin
# Half-second polls for the app to answer, and for it to quit.
answer_polls=120
quit_polls=20
app_pid=""

ms() {
    env -i HOME="$home" CFFIXED_USER_HOME="$home" HISTFILE= PATH="$clean_path" \
        NO_COLOR=1 TZ=UTC "$helper" "$@"
}

# start_app <log> [<variable>=<value>...] <app> [<argument>...]: in the scratch home, its
# window never taking the keyboard.
start_app() {
    local log=$1
    shift
    env -i HOME="$home" CFFIXED_USER_HOME="$home" ZDOTDIR="$home" HISTFILE= \
        PATH="$clean_path" TZ=UTC SHELL="$home/bin/sh" MULTISHELL_UNATTENDED=1 \
        "$@" > "$log" 2>&1 &
    app_pid=$!
    if ! wait_for_answer; then
        echo "the app did not answer; its log is $log" >&2
        exit 1
    fi
}

# Fails where the app quits first, or has not answered in time.
wait_for_answer() {
    local polls=0
    until ms info > /dev/null 2>&1; do
        polls=$((polls + 1))
        if [ $polls -gt $answer_polls ] || ! kill -0 "$app_pid" 2> /dev/null; then
            return 1
        fi
        sleep 0.5
    done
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
        echo "app $app_pid did not quit within $((quit_polls / 2))s; stopping it" >&2
        kill "$app_pid" 2> /dev/null || true
    fi
    wait "$app_pid" 2> /dev/null || true
    app_pid=""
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
