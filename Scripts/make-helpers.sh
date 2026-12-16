#!/bin/bash
# Builds `multishell` for every system a remote host may run, as far as this machine
# can, under target/bundle/helpers; build/helper-builds.md.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$root/Scripts/build-lib.sh"
source "$root/Scripts/helper-builds.sh"

system="$(uname -s)"
target="$(target_folder "$root" "$system")"
rerun_holding_lock "$target/bundle/.lock" MULTISHELL_MAKE_HELPERS_LOCKED "$root/Scripts/make-helpers.sh" "$@"

read -ra helpers <<< "$(helper_systems_built_on "$system")"
read -ra missing <<< "$(helper_systems_with_target missing "${helpers[@]}")"
if [ "${#missing[@]}" -gt 0 ]; then
    die "error: Rust cannot build for ${missing[*]} here until this is run:" \
        "    $(rustup_command_for "${missing[@]}")"
fi

folder="$target/bundle/helpers"
rm -rf "$folder"
for helper in "${helpers[@]}"; do
    build_helper "$root" "$target" "$helper" "$folder"
    echo "built $folder/multishell-$helper ($(wc -c < "$folder/multishell-$helper" | tr -d ' ') bytes)"
done
