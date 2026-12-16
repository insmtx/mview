#!/usr/bin/env bash
# Run a cargo command in CI and surface compiler/test diagnostics as check-run
# annotations so failures remain visible without access to raw job logs.
set -uo pipefail

label="$1"
shift
log_file="$(mktemp)"

set +e
cargo "$@" 2>&1 | tee "$log_file"
status=${PIPESTATUS[0]}
set -e

if [ "$status" -ne 0 ]; then
  diagnostics="$(sed -e 's/\x1b\[[0-9;]*m//g' -e 's/\r$//' "$log_file" | awk '
    /^failures:$/ { capture = 1 }
    capture { print; next }
    /^error(\[|:)/ { print; keep = 25; next }
    /^panicked at/ { print; keep = 12; next }
    keep > 0 { print; keep-- }
  ')"
  if [ -z "$diagnostics" ]; then
    diagnostics="$(tail -n 80 "$log_file")"
  fi
  # Emit multiple annotations (each under GitHub's size limit) so all primary
  # diagnostics survive truncation.
  printf '%s\n' "$diagnostics" | awk -v label="$label" '
    {
      gsub(/%/, "%25")
      if (length($0) > 1600) $0 = substr($0, 1, 1600)
      add = length($0) + 3
      if (chunk_len + add > 1800 && buf != "") {
        print "::error title=" label " failed::" buf
        buf = ""
        chunk_len = 0
        n++
        if (n >= 8) exit
      }
      buf = buf $0 "%0A"
      chunk_len += add
    }
    END {
      if (buf != "" && n < 8) print "::error title=" label " failed::" buf
    }
  '
fi

rm -f "$log_file"
exit "$status"
