#!/bin/sh
# Inside the Linux image: a user `dev` whose key is /authorized_keys, a
# repository with a linked worktree and uncommitted changes, and sshd.
set -eu
useradd --create-home --shell /bin/bash dev
install -d -m 700 -o dev -g dev /home/dev/.ssh
install -m 600 -o dev -g dev /authorized_keys /home/dev/.ssh/authorized_keys
su dev -c 'sh -eu' <<'SETUP'
cd /home/dev
git config --global user.name "Ada Lovelace"
git config --global user.email ada@example.com
git config --global init.defaultBranch main
mkdir -p code/widgets
cd code/widgets
git init --quiet
printf 'widgets\n' > README.md
printf 'fn main() {}\n' > main.rs
git add README.md main.rs
git commit --quiet -m "Start widgets"
git worktree add --quiet -b feature/remote ../widgets-remote
printf 'fn main() {\n    println!("remote");\n}\n' > ../widgets-remote/main.rs
printf 'notes\n' > ../widgets-remote/NOTES.md
SETUP
ssh-keygen -A
# No shell the host starts keeps a history file.
printf 'SetEnv HISTFILE=\nPasswordAuthentication no\n' > /etc/ssh/sshd_config.d/multishell.conf
exec /usr/sbin/sshd -D -e
