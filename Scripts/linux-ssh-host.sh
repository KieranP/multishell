#!/bin/sh
# Runs the Linux test image as an ssh host on 127.0.0.1, for the remote host
# check. `start DIR` writes a scratch key, an ssh config naming the host
# linux-box and DIR/bin/ssh, which uses only those; `stop` ends it. Nothing
# under ~/.ssh is read or written.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
name="multishell-ssh-host${MULTISHELL_TARGET_SUFFIX:-}"
port=${MULTISHELL_SSH_PORT:-2222}
tag=$(shasum -a 256 "$root/Scripts/linux/Containerfile" | cut -c1-12)
image=multishell-rust-linux:$tag
case "${1:-}" in
start)
  [ $# -eq 2 ] || { echo "usage: $0 start DIR | stop" >&2; exit 64; }
  mkdir -p "$2"
  dir=$(cd "$2" && pwd -P)
  # linux-run.sh builds the image where it is missing.
  "$root/Scripts/linux-run.sh" true
  [ -f "$dir/id_ed25519" ] || ssh-keygen -q -t ed25519 -N '' -C multishell-ssh-host -f "$dir/id_ed25519"
  : > "$dir/known_hosts"
  cat > "$dir/ssh_config" <<CONFIG
Host linux-box
  HostName 127.0.0.1
  Port $port
  User dev
  IdentityFile "$dir/id_ed25519"
  IdentitiesOnly yes
  IdentityAgent none
  UserKnownHostsFile "$dir/known_hosts"
  StrictHostKeyChecking accept-new
CONFIG
  mkdir -p "$dir/bin"
  cat > "$dir/bin/ssh" <<WRAPPER
#!/bin/sh
exec /usr/bin/ssh -F '$dir/ssh_config' "\$@"
WRAPPER
  chmod 755 "$dir/bin/ssh"
  container run -d --rm --init --name "$name" -p "127.0.0.1:$port:22" \
    -v "$dir/id_ed25519.pub:/authorized_keys:ro" \
    -v "$root/Scripts/linux/ssh-host-setup.sh:/setup.sh:ro" \
    "$image" sh /setup.sh
  ;;
stop)
  container stop "$name"
  ;;
*)
  echo "usage: $0 start DIR | stop" >&2
  exit 64
  ;;
esac
