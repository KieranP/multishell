#!/bin/sh
# Runs the command with no login shell or git config of the account's for a test to fall back to.
# Why: docs/develop/tests/conventions.md.
set -eu

# Runnable but named for no shell, so the app runs `/bin/sh -c` in its place.
export SHELL=/usr/bin/false
# The startup files a bash `-c` and an interactive sh read, where a test names none.
unset BASH_ENV ENV
# The account's git config, which a test's push or merge would follow.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
exec "$@"
