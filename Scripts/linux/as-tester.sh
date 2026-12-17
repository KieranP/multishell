#!/bin/sh
# Inside the Linux image: runs a command as a plain user, since root can read a
# file whose mode refuses it and the tests of that would prove nothing.
set -eu
# A runner's checkout belongs to the runner; a Mac's mounts as root's.
id=$(stat -c %u /src)
[ "$id" != 0 ] || id=1000
id tester > /dev/null 2>&1 || useradd --create-home --shell /bin/bash --uid "$id" tester
for folder in /usr/local/cargo/registry /usr/local/cargo/git; do
  if [ -d "$folder" ] && [ "$(stat -c %u "$folder")" != "$id" ]; then
    chown -R tester "$folder"
  fi
done
git config --system --get-all safe.directory > /dev/null 2>&1 \
  || git config --system --add safe.directory /src
exec setpriv --reuid tester --regid tester --init-groups \
  env HOME=/home/tester USER=tester LOGNAME=tester SHELL=/bin/bash "$@"
