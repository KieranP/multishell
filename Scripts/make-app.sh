#!/bin/bash
# Builds Multishell.app under target/bundle/CONFIG and, given a folder, installs
# it there. `make-app.sh debug|release [FOLDER]`; build/building-locally.md.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$root/Scripts/build-lib.sh"

[ "$(uname -s)" = Darwin ] || die "error: Multishell.app is macOS's; use cargo build --release here"

rerun_holding_lock "$root/target/bundle/.lock" MULTISHELL_MAKE_APP_LOCKED "$root/Scripts/make-app.sh" "$@"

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
    cargo build --locked --target-dir "$root/target" --profile "$profile" -p multishell -p multishell-cli)
built="$root/target/$config"
verify_binary "$built/Multishell"
verify_binary "$built/multishell-cli"

app="$root/target/bundle/$config/Multishell.app"
resources="$app/Contents/Resources"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$resources"
cp "$built/Multishell" "$app/Contents/MacOS/Multishell"
cp "$built/multishell-cli" "$app/Contents/Helpers/multishell"
cp "$root/Resources/Multishell.icns" "$resources/Multishell.icns"

# Each compiled-in dependency's licence travels with the binary;
# THIRD-PARTY-NOTICES.md says which text covers what.
cp "$root/LICENSE" "$root/THIRD-PARTY-NOTICES.md" "$resources/"
cp -R "$root/Licenses" "$resources/Licenses"
(cd "$root" && cargo run --quiet --locked --target-dir "$root/target" -p multishell-packaging) \
    > "$resources/Licenses/crates.txt"

render_template "$root/Resources/Info.plist.in" \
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
entitlements="$root/target/bundle/$config/Multishell.entitlements"
write_entitlements "$root/Resources/Multishell.entitlements" "$entitlements" "$config"
helper_entitlements="$entitlements"
[ "$config" != release ] || helper_entitlements=""
sign "$identity" "$app/Contents/Helpers/multishell" "$helper_entitlements"
sign "$identity" "$app" "$entitlements"
# A warning, as it also minds a certificate the user did not mark trusted.
codesign --verify --strict --deep "$app" || echo "warning: $app is not validly signed" >&2

echo "built $app ($version, $commit, $identifier)"

if [ -n "$install_directory" ]; then
    install_bundle "$app" "$install_directory"
    echo "installed $install_directory/Multishell.app"
fi
