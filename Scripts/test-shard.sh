#!/bin/bash
# Runs the command with the test filters for one of CI's runners, given as its shard
# number from 1 and the shard count. Why: Docs/develop/build/continuous-integration.md.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
timings="$root/Tests/suite-timings.tsv"

shard=$1
shard_count=$2
shift 2

if ((shard < 1 || shard > shard_count)); then
  echo "error: no test shard $shard of $shard_count" >&2
  exit 1
fi
if [ ! -s "$timings" ]; then
  echo "error: $timings is missing or empty; make test-timings writes it" >&2
  exit 1
fi

identifier='[A-Za-z_][A-Za-z0-9_]*'
suites="$("$@" list | sed -n "s|^\($identifier\.$identifier\)/.*|\1|p" | LC_ALL=C sort -u)"
if [ -z "$suites" ]; then
  echo "error: $* list listed no tests" >&2
  exit 1
fi

timed_suites() {
  awk -F'\t' 'NR == FNR { seconds[$2] = $1; next } $1 in seconds { print seconds[$1] "\t" $1 }' \
    "$timings" - <<< "$suites" | LC_ALL=C sort -t $'\t' -k1,1nr -k2,2
}

untimed_suites() {
  awk -F'\t' 'NR == FNR { seconds[$2] = $1; next } !($1 in seconds) { print "untimed\t" $1 }' \
    "$timings" - <<< "$suites"
}

# Longest first onto the least loaded shard; suites the timings lack, in turn.
# Every shard computes the whole split, so all of them agree on it.
assignments="$(
  { timed_suites; untimed_suites; } | awk -F'\t' -v count="$shard_count" '
    $1 == "untimed" { untimed++; print ((untimed - 1) % count) + 1 "\t" $2 "\tuntimed"; next }
    {
      best = 1
      for (s = 2; s <= count; s++) if (load[s] < load[best]) best = s
      load[best] += $1
      print best "\t" $2 "\t" $1
    }'
)"

# The last shard skips what the others run rather than filtering to its own share,
# so a test the listing missed still runs somewhere.
flags=()
while IFS=$'\t' read -r assigned suite _; do
  pattern="^${suite//./\\.}/"
  if ((shard < shard_count && assigned == shard)); then
    flags+=(--filter "$pattern")
  elif ((shard == shard_count && assigned != shard)); then
    flags+=(--skip "$pattern")
  fi
done <<< "$assignments"

awk -F'\t' -v shard="$shard" -v count="$shard_count" '
  $1 == shard { suites++; if ($3 != "untimed") seconds += $3 }
  $3 == "untimed" { untimed++ }
  END {
    printf "test shard %d of %d: %d suites, %.0f s timed; %d untimed suites split across all shards\n",
      shard, count, suites, seconds, untimed
  }' <<< "$assignments" >&2

if ((shard < shard_count && ${#flags[@]} == 0)); then
  exit 0
fi

exec "$@" ${flags[@]+"${flags[@]}"}
