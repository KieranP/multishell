#!/bin/sh
# The app's copy of its build to a host, over a real sshd. Run by linux-run.sh, in
# a container thrown away after, as it adds a user and starts sshd on port 22.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
if [ "$(uname -s)" != Linux ] || [ "$root" != /src ]; then
  echo "run this as scripts/linux-run.sh scripts/linux/ssh-install-check.sh" >&2
  exit 64
fi
helpers="${CARGO_TARGET_DIR:-$root/target}/bundle/helpers"
[ -d "$helpers" ] || { echo "no $helpers; run make helpers first" >&2; exit 1; }

dir=$(mktemp -d)
ssh-keygen -q -t ed25519 -N '' -C multishell-ssh-check -f "$dir/key"
cp "$dir/key.pub" /authorized_keys
sh "$root/scripts/linux/ssh-host-setup.sh" > "$dir/sshd.log" 2>&1 &
cat > "$dir/config" <<CONFIG
Host linux-box
  HostName 127.0.0.1
  User dev
  IdentityFile "$dir/key"
  IdentitiesOnly yes
  UserKnownHostsFile "$dir/known_hosts"
  StrictHostKeyChecking accept-new
CONFIG
printf '#!/bin/sh\nexec /usr/bin/ssh -F "%s" "$@"\n' "$dir/config" > "$dir/ssh"
chmod 755 "$dir/ssh"
tries=0
until "$dir/ssh" -o ConnectTimeout=2 linux-box true 2> "$dir/refusal"; do
  tries=$((tries + 1))
  [ "$tries" -lt 50 ] || { cat "$dir/refusal" "$dir/sshd.log" >&2; exit 1; }
  sleep 0.2
done

MULTISHELL_CHECK_SSH="$dir/ssh" MULTISHELL_CHECK_HELPERS="$helpers" \
  cargo test --locked -p multishell-cli --test remote_host -- --ignored --nocapture a_real_host
