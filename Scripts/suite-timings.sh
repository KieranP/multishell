#!/bin/bash
# Prints each test suite's summed test time from swift test's xUnit reports, for
# Scripts/test-shard.sh to split CI's runners by. Why: Docs/develop/build/continuous-integration.md.
set -euo pipefail

awk '
  /<testcase / && match($0, /classname="[^"]*"/) {
    suite = substr($0, RSTART + 11, RLENGTH - 12)
    if (match($0, / time="[^"]*"/)) seconds[suite] += substr($0, RSTART + 7, RLENGTH - 8)
  }
  END { for (suite in seconds) printf "%.3f\t%s\n", seconds[suite], suite }
' "$@" | LC_ALL=C sort -t $'\t' -k2,2
