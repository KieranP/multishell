#!/bin/bash
# Measures one built app, or two in turn, in scratch homes, and prints Markdown tables.
# docs/develop/measuring.md says how to run it, how long it takes and what spoils a pass.
set -euo pipefail

if [ "$(uname -s)" != Darwin ]; then
    echo "$0 reads a process's use as macOS keeps it, so it runs on a Mac alone" >&2
    exit 64
fi

# The system's own, as another may be missing or older. Neither the account's
# packages nor its environment is read, and no compiled files are left behind.
exec /usr/bin/python3 -B -E -s "$(dirname "${BASH_SOURCE[0]}")/measure" "$@"
