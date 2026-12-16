#!/usr/bin/env bash
# 校验 ARCHITECTURE.md §2.4 的硬性依赖规则。
set -euo pipefail

cd "$(dirname "$0")/.."

fail=0

check_absent() {
  local file="$1"
  shift
  if [ ! -f "$file" ]; then
    echo "missing manifest: $file" >&2
    fail=1
    return
  fi
  local dep
  for dep in "$@"; do
    if grep -Eq "^[[:space:]]*${dep}([[:space:]]*=|\.)" "$file"; then
      echo "forbidden dependency '${dep}' in ${file}" >&2
      fail=1
    fi
  done
}

# domain 不依赖 Tauri、SQLite、Chrome、网络
check_absent "crates/domain/Cargo.toml" \
  tauri rusqlite sqlx tokio-tungstenite reqwest hyper tungstenite

# contracts 不含业务逻辑实现，不依赖运行时适配器
check_absent "crates/contracts/Cargo.toml" \
  tauri rusqlite mview-infrastructure mview-application

# application 不直接依赖基础设施与桌面壳
check_absent "crates/application/Cargo.toml" \
  tauri rusqlite mview-infrastructure

if [ "$fail" -ne 0 ]; then
  echo "architecture boundary check failed" >&2
  exit 1
fi

echo "architecture boundary check passed"
