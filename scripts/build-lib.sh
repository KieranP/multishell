#!/bin/bash
# The parts of an app build, sourced by make-app.sh under `set -euo pipefail`
# and by the tests in crates/multishell-packaging/tests.

COPYRIGHT_HOLDER="Kieran Pilkington"
COPYRIGHT_YEARS="2026"
BUNDLE_IDENTIFIER="io.multishell.app"

# Reports and stops. Each argument is a line, so a reason can carry its detail.
die() {
    printf '%s\n' "$@" >&2
    exit 1
}

# Runs `script` again holding `lock`, once: `marker` names the variable the
# re-run sees set. Two builds at once would share the folder they assemble.
rerun_holding_lock() {
    local lock="$1" marker="$2" script="$3"
    shift 3
    [ -z "${!marker-}" ] || return 0
    # macOS has lockf and Linux flock, whose -o keeps the lock from a child left running.
    local -a holding trying
    if command -v lockf >/dev/null; then
        holding=(lockf -k) trying=(lockf -k -s -t 0)
    elif command -v flock >/dev/null; then
        holding=(flock -o) trying=(flock -n)
    else
        return 0
    fi
    mkdir -p "$(dirname "$lock")"
    "${trying[@]}" "$lock" true || echo "waiting for another $(basename "$script") in this tree" >&2
    export "$marker=1"
    exec "${holding[@]}" "$lock" "$script" "$@"
}

# The tree's own on a Mac. On Linux Cargo's choice, as a checkout shared with a
# container keeps a target per system.
target_folder() {
    local root="$1" system="$2" asked=target
    [ "$system" = Darwin ] || asked="${CARGO_TARGET_DIR:-target}"
    case "$asked" in
        /*) printf %s "$asked" ;;
        *) printf %s "$root/$asked" ;;
    esac
}

# Three integers, the only form the key takes: a `vX.Y.Z` tag on HEAD, else
# the commit's date with no leading zeros. The commit is bundle_commit's.
bundle_version() {
    local root="$1" tag year month day
    # Every tag on HEAD, not describe's one: it prefers an annotated rc tag to
    # the release beside it, and a glob cannot refuse the rc.
    while read -r tag; do
        if [[ "${tag#v}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
            printf %s "${tag#v}"
            return
        fi
    done < <(git -C "$root" tag --points-at HEAD --sort=-v:refname --list 'v*' 2>/dev/null)
    read -r year month day < <(git -C "$root" log -1 --format=%cd --date=format:'%Y %m %d' 2>/dev/null \
        || echo "0 0 0")
    printf %s "$((10#$year)).$((10#$month)).$((10#$day))"
}

# The commit, so a bug report identifies what was installed. A tree with
# uncommitted work says so, whatever git is set to hide: its binary matches no commit.
bundle_commit() {
    local root="$1" commit
    commit="$(git -C "$root" rev-parse --short HEAD 2>/dev/null || echo unknown)"
    if [ -n "$(git -C "$root" --no-optional-locks status --porcelain \
        --untracked-files=normal 2>/dev/null)" ]; then
        commit="$commit-dirty"
    fi
    printf %s "$commit"
}

# CFBundleVersion takes only digits and dots, hence the commit count here; the
# version string is bundle_version's.
bundle_build_number() {
    git -C "$1" rev-list --count HEAD 2>/dev/null || echo 0
}

# The worktree a debug bundle was built from, so two run at once over their own
# state. `StatePaths` cuts and respells it for the files it names.
bundle_variant() {
    local root="$1" config="$2"
    [ "$config" != "release" ] || return 0
    [ "$(git -C "$root" rev-parse --path-format=absolute --git-dir 2>/dev/null)" \
        != "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" ] || return 0
    basename "$root"
}

# A debug bundle never goes by the installed app's: macOS keys permissions,
# notifications and what `open -b` starts to it.
bundle_identifier() {
    printf %s "$BUNDLE_IDENTIFIER"
    debug_suffix "$@"
}

# What a debug build's identifier adds to the installed app's.
debug_suffix() {
    local config="$1" variant="$2"
    [ "$config" != "release" ] || return 0
    printf .debug
    [ -z "$variant" ] || printf .%s "$(portable_variant "$variant")"
}

portable_variant() {
    printf %s "$1" | tr -c 'A-Za-z0-9-' '-'
}

# Each compiled-in dependency's licence travels with the binary;
# THIRD-PARTY-NOTICES.md says which text covers what.
copy_licences() {
    local root="$1" crates="$2" folder="$3"
    mkdir -p "$folder"
    cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.md" "$folder/"
    cp -R "$root/licenses" "$folder/licenses"
    cp "$crates" "$folder/licenses/crates.txt"
}

# AGPL section 5 wants the notice on the work it covers, beside the LICENSE and
# notices the bundle carries.
bundle_copyright() {
    printf 'Copyright © %s %s. Licensed under the GNU AGPL v3.' \
        "$COPYRIGHT_YEARS" "$COPYRIGHT_HOLDER"
}

# The languages the app has, as CFBundleLocalizations rows: what makes one
# pickable in System Settings.
bundle_localizations() {
    local locales="$1" language
    for language in "$locales"/*/; do
        printf '        <string>%s</string>\n' "$(basename "$language")"
    done
}

# Prints the template with each remaining argument pair replaced, placeholder then value.
# Bash's own replacement, so no value needs escaping; build/building-locally.md.
render_template() {
    local template="$1" text
    shift
    text="$(cat "$template")"
    while [ "$#" -gt 1 ]; do
        # Bash 5.2 reads an unquoted & in the value as the match, and 3.2 keeps
        # these inner quotes if the whole is quoted, so the outer quotes go.
        text=${text//"$1"/"$2"}
        shift 2
    done
    # A dropped pair at the call site would otherwise ship a plist whose
    # version is the placeholder, which parses and means nothing.
    if printf %s "$text" | grep -c '@[A-Z_][A-Z_]*@' >/dev/null; then
        die "error: $template still holds $(printf %s "$text" |
            grep -o '@[A-Z_][A-Z_]*@' | sort -u | tr '\n' ' ')after substitution."
    fi
    printf '%s\n' "$text"
}

# A library from Homebrew or a build folder links here and is missing on every
# other Mac, the app then not starting.
verify_binary() {
    local binary="$1" libraries
    libraries="$(otool -L "$binary" | tail -n +2 | grep -vE '^[[:space:]]*(/usr/lib/|/System/)' || true)"
    [ -z "$libraries" ] || die "error: $binary needs libraries macOS does not ship:" "$libraries"
}

# The certificate make-signing-identity.sh makes, or the one asked for. Ad hoc
# without it, so a fresh clone builds.
signing_identity() {
    local identity="${MULTISHELL_SIGN_IDENTITY:-Multishell Dev}"
    if [ "$identity" != - ] && ! security find-certificate -c "$identity" >/dev/null 2>&1; then
        echo "note: no '$identity' certificate; signing ad hoc, so macOS will ask" >&2
        echo "      for each permission again after a rebuild. Create one with" >&2
        echo "      make signing-identity" >&2
        identity=-
    fi
    printf %s "$identity"
}

# A debugger attaches to a debug build only with get-task-allow, and
# notarisation refuses a release that has it; docs/design/signing.md.
write_entitlements() {
    local kept="$1" written="$2" config="$3"
    cp "$kept" "$written"
    [ "$config" != release ] || return 0
    /usr/libexec/PlistBuddy -c "Add :com.apple.security.get-task-allow bool true" "$written"
}

sign() {
    local identity="$1" path="$2" entitlements="${3:-}" timestamp=none output
    # A call to Apple's server, which notarisation requires and a local build
    # would only fail offline for.
    [[ "$identity" != "Developer ID"* ]] || timestamp=
    local -a options=(--force --options runtime "--timestamp${timestamp:+=$timestamp}")
    [ -z "$entitlements" ] || options+=(--entitlements "$entitlements")
    if output="$(codesign "${options[@]}" --sign "$identity" "$path" 2>&1)"; then return 0; fi
    # Apple silicon kills what is not signed, so there is nothing to install.
    [ "$identity" != - ] || die "error: could not sign $path:" "$output"
    # Said aloud, as a silent fall back is what the certificate is there to avoid.
    echo "warning: signing $path as '$identity' failed; signing ad hoc" >&2
    echo "         $output" >&2
    sign - "$path" "$entitlements"
}

# Beside the old one first, so a copy that fails leaves what was installed.
install_folder() {
    local folder="$1" directory="$2" name staged
    name="$(basename "$folder")"
    staged="$directory/.$name.installing"
    [ -d "$directory" ] || die "error: there is no folder $directory to install into"
    rm -rf "$staged"
    if ! cp -R "$folder" "$staged"; then
        rm -rf "$staged"
        die "error: could not copy $name into $directory"
    fi
    rm -rf "${directory:?}/$name"
    mv "$staged" "$directory/$name"
}
