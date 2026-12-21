#!/usr/bin/env bash
# 下载固定版本的 WebView2 Runtime 109.0.1518.78 离线安装包（x64），供 NSIS 安装器内嵌。
#
# 微软已下架 109 的官方固定版本下载入口，这里使用社区归档的原始 Microsoft 安装包，
# 并通过 SHA-256 校验保证文件未被篡改。可用 WEBVIEW2_WIN7_INSTALLER_URL 指向内部镜像。
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION="109.0.1518.78"
ASSET_NAME="MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
URL="${WEBVIEW2_WIN7_INSTALLER_URL:-https://github.com/aedancullen/webview2-evergreen-standalone-installer-archive/releases/download/${VERSION}/${ASSET_NAME}}"
EXPECTED_SHA256="f2cc49863e221402d4664d9fa944a47f22543da2dcb363438c3e598789b9fd5b"
TARGET="apps/desktop/src-tauri/windows/MicrosoftEdgeWebView2RuntimeInstallerX64_${VERSION}.exe"

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$1"
  fi
}

if [ -f "$TARGET" ] && [ "$(sha256_of "$TARGET")" = "$EXPECTED_SHA256" ]; then
  echo "WebView2 ${VERSION} installer already present: $TARGET"
  exit 0
fi

mkdir -p "$(dirname "$TARGET")"
TMP="${TARGET}.download"
trap 'rm -f "$TMP"' EXIT

echo "Downloading WebView2 ${VERSION} standalone installer..."
curl -fL --retry 3 --connect-timeout 20 --max-time 600 -o "$TMP" "$URL"

ACTUAL_SHA256="$(sha256_of "$TMP")"
if [ "$ACTUAL_SHA256" != "$EXPECTED_SHA256" ]; then
  echo "SHA-256 mismatch for WebView2 installer" >&2
  echo "  expected: $EXPECTED_SHA256" >&2
  echo "  actual:   $ACTUAL_SHA256" >&2
  exit 1
fi

mv "$TMP" "$TARGET"
trap - EXIT
echo "Saved WebView2 ${VERSION} installer to $TARGET"
