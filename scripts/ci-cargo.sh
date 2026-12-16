#!/usr/bin/env bash
# Run a cargo command in CI and surface compiler/test diagnostics as a
# check-run annotation so failures remain visible without access to raw logs.
set -uo pipefail

label="$1"
shift
log_file="$(mktemp)"

set +e
cargo "$@" 2>&1 | tee "$log_file"
status=${PIPESTATUS[0]}
set -e

if [ "$status" -ne 0 ]; then
  # Keep diagnostic headers plus a few context lines, capped to fit GitHub's
  # annotation message size limit.
  diagnostics="$(sed 's/\x1b\[[0-9;]*m//g' "$log_file" | awk '
    /^error(\[|:)|^warning:|^test .* FAILED|^failures:|panicked at/ { print; keep = 8; next }
    keep > 0 { print; keep-- }
  ' | head -n 80 | head -c 1900)"
  message="$(printf '%s\n' "$diagnostics" | sed 's/%/%25/g' | awk '{ printf "%s%%0A", $0 }')"
  echo "::error title=${label} failed::${message}"
fi

rm -f "$log_file"
exit "$status"
