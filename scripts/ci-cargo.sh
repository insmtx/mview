#!/usr/bin/env bash
# Run a cargo command in CI and surface failure output as a check-run annotation
# so compiler diagnostics remain visible without access to raw job logs.
set -uo pipefail

label="$1"
shift
log_file="$(mktemp)"

set +e
cargo "$@" 2>&1 | tee "$log_file"
status=${PIPESTATUS[0]}
set -e

if [ "$status" -ne 0 ]; then
  message="$(tail -c 30000 "$log_file" | sed 's/%/%25/g' | awk '{ printf "%s%%0A", $0 }')"
  echo "::error title=${label} failed::${message}"
fi

rm -f "$log_file"
exit "$status"
