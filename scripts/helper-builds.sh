#!/bin/bash
# The builds of `multishell` a remote host is given, one per system. Sourced after
# build-lib.sh by make-app.sh and make-helpers.sh; build/helper-builds.md.

# As the app spells a host's system; HostSystem in multishell-daemon.
LINUX_HELPER_SYSTEMS=(linux-x86_64 linux-aarch64)

# macOS's SDK is on a Mac alone.
helper_systems_built_on() {
    printf %s "${LINUX_HELPER_SYSTEMS[*]}"
    [ "$1" != Darwin ] || printf ' macos-aarch64'
}

# musl's C library is linked in, so a host needs no glibc, let alone a recent one.
helper_rust_target() {
    case "$1" in
        linux-*) printf %s "${1#linux-}-unknown-linux-musl" ;;
        macos-*) printf %s "${1#macos-}-apple-darwin" ;;
        *) die "error: no Rust target is known for $1" ;;
    esac
}

# Asked of rustc, as a Rust that rustup did not install has no list of targets.
has_rust_target() {
    local folder
    folder="$(rustc --print target-libdir --target "$1" 2>/dev/null)" && [ -d "$folder" ]
}

# Those of the systems named whose Rust target is, or is not, installed.
helper_systems_with_target() {
    local wanted="$1" helper has
    shift
    for helper in "$@"; do
        has=installed
        has_rust_target "$(helper_rust_target "$helper")" || has=missing
        [ "$has" != "$wanted" ] || printf '%s ' "$helper"
    done
}

rustup_command_for() {
    local helper
    printf 'rustup target add'
    for helper in "$@"; do printf ' %s' "$(helper_rust_target "$helper")"; done
}

# Said last, where a long build has not scrolled it away.
note_helpers_left_out() {
    local -a missing
    read -ra missing <<< "$(helper_systems_with_target missing "$@")"
    [ "${#missing[@]}" -gt 0 ] || return 0
    echo "note: left out the builds for remote hosts on ${missing[*]}. To have them, run" >&2
    echo "      $(rustup_command_for "${missing[@]}") and build again" >&2
}

# Rust's own linker, as a Mac's makes no Linux binary and cc on Linux only its own
# architecture's.
build_helper() {
    local root="$1" target="$2" helper="$3" folder="$4" rust_target prefix
    local -a settings=()
    rust_target="$(helper_rust_target "$helper")"
    if [[ "$helper" = linux-* ]]; then
        prefix="CARGO_TARGET_$(printf %s "$rust_target" | tr 'a-z-' 'A-Z_')"
        settings=("${prefix}_LINKER=rust-lld"
            "${prefix}_RUSTFLAGS=-C link-self-contained=yes -C target-feature=+crt-static")
    fi
    (cd "$root" && env ${settings[@]+"${settings[@]}"} cargo build --locked --target-dir "$target" \
        --profile helper --target "$rust_target" -p multishell-cli)
    mkdir -p "$folder"
    cp "$target/$rust_target/helper/multishell-cli" "$folder/multishell-$helper"
}
