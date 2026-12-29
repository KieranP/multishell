#!/bin/bash
# Builds the app under target/bundle/CONFIG and, given a folder, installs it there:
# `make-app.sh debug|release [FOLDER]`, a prefix on Linux; build/building-locally.md.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$root/scripts/build-lib.sh"
source "$root/scripts/helper-builds.sh"
source "$root/scripts/linux-layout.sh"

system="$(uname -s)"
target="$(target_folder "$root" "$system")"

rerun_holding_lock "$target/bundle/.lock" MULTISHELL_MAKE_APP_LOCKED "$root/scripts/make-app.sh" "$@"

config="${1:-debug}"
install_directory="${2:-}"
case "$config" in
    debug) profile=dev ;;
    release) profile=release ;;
    *) die "error: the first argument is debug or release, not '$config'" ;;
esac

version="$(bundle_version "$root")"
commit="$(bundle_commit "$root")"
build_number="$(bundle_build_number "$root")"
variant="$(bundle_variant "$root" "$config")"
identifier="$(bundle_identifier "$config" "$variant")"

# The app and its helper read the variant as they compile, so both take the same
# state files and socket. The version and commit are for Multishell > About.
(cd "$root" && MULTISHELL_VARIANT="$variant" MULTISHELL_VERSION="$version" MULTISHELL_COMMIT="$commit" \
    MULTISHELL_LINUX_APP_ID="$(linux_app_id "$config" "$variant")" \
    cargo build --locked --target-dir "$target" --profile "$profile" -p multishell -p multishell-cli)
built="$target/$config"
output="$target/bundle/$config"
mkdir -p "$output"

# A debug app goes without, as they take minutes. A Mac's has none for a Mac host,
# which is given the app's own helper.
helpers="$output/helpers"
rm -rf "$helpers"
mkdir "$helpers"
shipped=() helper_targets=()
if [ "$config" = release ]; then
    read -ra shipped <<< "$(helper_systems_with_target installed "${LINUX_HELPER_SYSTEMS[@]}")"
fi
for helper in ${shipped[@]+"${shipped[@]}"}; do
    build_helper "$root" "$target" "$helper" "$helpers"
    helper_targets+=("$(helper_rust_target "$helper")")
done

crates="$output/crates.txt"
(cd "$root" && cargo run --quiet --locked --target-dir "$target" -p multishell-packaging -- \
    ${helper_targets[@]+"${helper_targets[@]}"}) > "$crates"

if [ "$system" != Darwin ]; then
    id="$(linux_app_id "$config" "$variant")"
    name="$(linux_app_name "$config" "$variant")"
    layout="$output/multishell"
    assemble_linux_layout "$root" "$built" "$crates" "$layout" "$id" "$name"
    cp -R "$helpers/." "$layout/libexec/multishell/"
    # The specification's own checker, where the desktop-file-utils package is installed.
    ! command -v desktop-file-validate >/dev/null \
        || desktop-file-validate "$layout/share/applications/$id.desktop"
    echo "built $layout ($version, $commit, $id)"
    if [ -n "$install_directory" ]; then
        install_linux_layout "$root" "$layout" "$install_directory" "$id" "$name"
        echo "installed $install_directory/share/applications/$id.desktop"
    fi
    [ "$config" != release ] || note_helpers_left_out "${LINUX_HELPER_SYSTEMS[@]}"
    exit 0
fi

verify_binary "$built/Multishell"
verify_binary "$built/multishell-cli"

app="$output/Multishell.app"
resources="$app/Contents/Resources"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$resources"
cp "$built/Multishell" "$app/Contents/MacOS/Multishell"
cp "$built/multishell-cli" "$app/Contents/Helpers/multishell"
cp "$root/resources/Multishell.icns" "$resources/Multishell.icns"
cp -R "$helpers/." "$resources/"

copy_licences "$root" "$crates" "$resources"

render_template "$root/resources/Info.plist.in" \
    @IDENTIFIER@ "$identifier" \
    @VERSION@ "$version" \
    @BUILD@ "$build_number" \
    @COMMIT@ "$commit" \
    @COPYRIGHT@ "$(bundle_copyright)" \
    @LOCALIZATIONS@ "$(bundle_localizations "$root/crates/multishell/locales")" \
    > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

# The helper first, as the app seals it. It needs none of the app's entitlements, but
# a debug one takes the file for its get-task-allow.
identity="$(signing_identity)"
entitlements="$output/Multishell.entitlements"
write_entitlements "$root/resources/Multishell.entitlements" "$entitlements" "$config"
helper_entitlements="$entitlements"
[ "$config" != release ] || helper_entitlements=""
sign "$identity" "$app/Contents/Helpers/multishell" "$helper_entitlements"
sign "$identity" "$app" "$entitlements"
# A warning, as it also minds a certificate the user did not mark trusted.
codesign --verify --strict --deep "$app" || echo "warning: $app is not validly signed" >&2

echo "built $app ($version, $commit, $identifier)"

if [ -n "$install_directory" ]; then
    install_folder "$app" "$install_directory"
    echo "installed $install_directory/Multishell.app"
fi
[ "$config" != release ] || note_helpers_left_out "${LINUX_HELPER_SYSTEMS[@]}"
