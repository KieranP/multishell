#!/bin/sh
# Runs the command with no login shell of the account's for a test to fall back to.
# Why: Docs/develop/tests/conventions.md.
set -eu

# Runnable but named for no shell, so the app runs `/bin/sh -c` in its place.
export SHELL=/usr/bin/false
# The startup files a bash `-c` and an interactive sh read, where a test names none.
unset BASH_ENV ENV
exec "$@"
