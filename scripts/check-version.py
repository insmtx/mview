#!/usr/bin/env python3
"""校验发布 tag 版本与各版本文件一致。

用法：python3 scripts/check-version.py 1.2.3
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python < 3.11
    tomllib = None  # type: ignore[assignment]

ROOT = Path(__file__).resolve().parent.parent


def expected_version() -> str:
    if len(sys.argv) != 2:
        raise SystemExit("usage: check-version.py <version>")
    version = sys.argv[1].strip()
    if not version:
        raise SystemExit("version must not be empty")
    return version


def read_cargo_version() -> str:
    cargo = ROOT / "Cargo.toml"
    if tomllib is not None:
        with cargo.open("rb") as fh:
            data = tomllib.load(fh)
        return data["workspace"]["package"]["version"]
    for line in cargo.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped.startswith("version = "):
            return stripped.split("=", 1)[1].strip().strip('"')
    raise SystemExit("cannot read workspace version from Cargo.toml")


def read_json_version(path: Path) -> str:
    return json.loads(path.read_text(encoding="utf-8"))["version"]


def main() -> int:
    version = expected_version()
    checks = {
        "Cargo.toml (workspace.package)": read_cargo_version(),
        "package.json": read_json_version(ROOT / "package.json"),
        "apps/desktop/package.json": read_json_version(
            ROOT / "apps/desktop/package.json"
        ),
        "apps/desktop/src-tauri/tauri.conf.json": read_json_version(
            ROOT / "apps/desktop/src-tauri/tauri.conf.json"
        ),
    }

    mismatches = [
        f"  {name}: {actual} (expected {version})"
        for name, actual in checks.items()
        if actual != version
    ]
    if mismatches:
        print("Version mismatch between tag and project files:", file=sys.stderr)
        print("\n".join(mismatches), file=sys.stderr)
        return 1

    print(f"All project versions match release tag version {version}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
