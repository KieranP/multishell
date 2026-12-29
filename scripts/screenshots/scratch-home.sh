# shellcheck shell=bash disable=SC2154
# Sourced by a fixture that has set home and shell_prompt: writes the home's git
# config, shell and terminal config, and gives what fills its repositories.

cat > "$home/.gitconfig" <<'EOF'
[user]
	name = Ada Lovelace
	email = ada@example.com
[init]
	defaultBranch = main
[commit]
	gpgsign = false
[tag]
	gpgsign = false
[core]
	autocrlf = false
	pager = cat
[advice]
	detachedHead = false
[color]
	ui = auto
EOF

# Reads no startup files, keeps no history, draws a fixed prompt. Named sh so the
# app hands it sh's login and command flags.
mkdir -p "$home/bin"
cat > "$home/bin/sh" <<EOF
#!/bin/bash
export HOME=$home
export HISTFILE=
export BASH_SILENCE_DEPRECATION_WARNING=1
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
export LANG=en_US.UTF-8
export TZ=UTC
export PS1='$shell_prompt'
exec /bin/bash --noprofile --norc "\$@"
EOF
chmod +x "$home/bin/sh"

# A blinking cursor lands in some shots and not others.
mkdir -p "$home/.config/ghostty"
cat > "$home/.config/ghostty/config" <<'EOF'
cursor-style-blink = false
EOF

export HOME="$home"
export GIT_CONFIG_GLOBAL="$home/.gitconfig"
export GIT_CONFIG_NOSYSTEM=1
export TZ=UTC
export LC_ALL=C
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE

commit_at() {
    local repository=$1 date=$2 message=$3
    GIT_AUTHOR_DATE="$date" GIT_COMMITTER_DATE="$date" \
        git -C "$repository" commit --quiet --no-verify -m "$message"
}

write() {
    mkdir -p "$(dirname "$1")"
    cat > "$1"
}

# Upstream refs and config by hand: a remote on GitHub that is never fetched
# from, which the pull request stand-in matches by owner and name.
track() {
    local repository=$1 branch=$2
    git -C "$repository" update-ref "refs/remotes/origin/$branch" "refs/heads/$branch"
    git -C "$repository" config "branch.$branch.remote" origin
    git -C "$repository" config "branch.$branch.merge" "refs/heads/$branch"
}
