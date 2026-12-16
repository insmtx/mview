#!/usr/bin/env bash
# Run a cargo command in CI and surface the tail of failure output as a
# check-run annotation so compiler diagnostics remain visible without access
# to raw job logs.
set -uo pipefail

label="$1"
shift
log_file="$(mktemp)"

set +e
cargo "$@" 2>&1 | tee "$log_file"
status=${PIPESTATUS[0]}
set -e

if [ "$status" -ne 0 ]; then
  message="$(sed 's/\x1b\[[0-9;]*m//g' "$log_file" | tail -n 150 | sed 's/%/%25/g' | awk '{ printf "%s%%0A", $0 }')"
  echo "::error title=${label} failed::${message}"
fi

rm -f "$log_file"
exit "$status"
