#!/bin/sh
# Runs a command in the Linux test container against this checkout, for
# example: Scripts/linux-run.sh cargo test -p multishell-process
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
# Tagged by the Containerfile's hash, so an edit to it builds a new image.
tag=$(shasum -a 256 "$root/Scripts/linux/Containerfile" | cut -c1-12)
image=multishell-rust-linux:$tag
if ! podman image exists "$image"; then
  podman build -t "$image" -f "$root/Scripts/linux/Containerfile" "$root/Scripts/linux"
fi
# The podman VM has 3.8 GB, and full debug info with more jobs gets the linker
# killed for memory.
exec podman run --rm --init \
  -v "$root:/src" \
  -v multishell-cargo-registry:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR="/src/target/linux${MULTISHELL_TARGET_SUFFIX:-}" \
  -e HISTFILE= \
  -e CARGO_PROFILE_DEV_DEBUG=line-tables-only \
  -e CARGO_BUILD_JOBS="${MULTISHELL_LINUX_JOBS:-2}" \
  -w /src \
  "$image" "$@"
