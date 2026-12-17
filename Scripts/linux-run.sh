#!/bin/sh
# Runs a command in the Linux test container against this checkout, for
# example: Scripts/linux-run.sh cargo test -p multishell-process
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
# Tagged by the Containerfile's hash, so an edit to it builds a new image.
tag=$(shasum -a 256 "$root/Scripts/linux/Containerfile" | cut -c1-12)
image=multishell-rust-linux:$tag
# The container network's own DNS does not answer here, and the Mac's resolver
# at 127.0.0.1 is out of a container's reach.
dns=${MULTISHELL_LINUX_DNS:-1.1.1.1}
if ! container image inspect "$image" > /dev/null 2>&1; then
  container build --dns "$dns" -t "$image" -f "$root/Scripts/linux/Containerfile" "$root/Scripts/linux"
fi
registry=multishell-cargo-registry
if ! container volume inspect "$registry" > /dev/null 2>&1; then
  container volume create "$registry" > /dev/null
  # `make test` builds offline, so a new registry is filled first.
  container run --rm --dns "$dns" -v "$root:/src" -v "$registry:/usr/local/cargo/registry" \
    -w /src "$image" cargo fetch --locked
fi
# The ssh check adds a user and starts sshd, which only root may.
case "${1:-}" in
*/ssh-install-check.sh) ;;
*) set -- Scripts/linux/as-tester.sh "$@" ;;
esac
# Each container is its own VM, 1 GB by default; linking the app's tests
# with 3.8 GB got the linker killed.
exec container run --rm --init --dns "$dns" \
  --memory "${MULTISHELL_LINUX_MEMORY:-8G}" \
  --cpus "${MULTISHELL_LINUX_CPUS:-4}" \
  -v "$root:/src" \
  -v "$registry:/usr/local/cargo/registry" \
  -e CARGO_TARGET_DIR="/src/target/linux${MULTISHELL_TARGET_SUFFIX:-}" \
  -e HISTFILE= \
  -e CARGO_PROFILE_DEV_DEBUG=line-tables-only \
  -e CARGO_BUILD_JOBS="${MULTISHELL_LINUX_JOBS:-2}" \
  -w /src \
  "$image" "$@"
