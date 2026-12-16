# mview 构建命令
#
# 直接构建可执行程序（不生成 dmg / msi / nsis 安装包），输出到仓库根目录 bundle/。
# macOS 程序必须在 macOS 上构建；Windows 程序必须在 Windows 上构建。

PNPM ?= pnpm

ifeq ($(OS),Windows_NT)
build: build-windows

build-mac:
	@echo 错误：macOS 可执行程序必须在 macOS 上构建 & exit /b 1

build-windows:
	$(PNPM) --filter @mview/desktop tauri build --no-bundle
	powershell -NoProfile -Command "if (Test-Path bundle) { Remove-Item -Recurse -Force bundle }; New-Item -ItemType Directory bundle | Out-Null; Copy-Item target/release/mview-desktop.exe bundle/mview-desktop.exe"
else
build: build-mac

build-mac:
	@if [ "$$(uname -s)" != "Darwin" ]; then \
		echo "错误：macOS 可执行程序必须在 macOS 上构建"; \
		exit 1; \
	fi
	$(PNPM) --filter @mview/desktop tauri build --no-bundle
	rm -rf bundle
	mkdir -p bundle
	cp target/release/mview-desktop bundle/mview-desktop

build-windows:
	@echo "错误：Windows 可执行程序必须在 Windows 上构建（或在 Windows CI runner 上运行）；macOS 上可尝试 make build-windows-cross" >&2
	@exit 1

# 在 macOS 上交叉编译 Windows x64 可执行程序。
# 依赖：rustup target、cargo-xwin、LLVM（llvm-rc / llvm-lib / lld）。
build-windows-cross:
	@if [ "$$(uname -s)" != "Darwin" ]; then \
		echo "错误：build-windows-cross 仅用于在 macOS 上交叉编译 Windows 程序"; \
		exit 1; \
	fi
	@command -v cargo-xwin >/dev/null 2>&1 || (echo "缺少 cargo-xwin，请先执行: cargo install cargo-xwin" >&2; exit 1)
	@command -v llvm-rc >/dev/null 2>&1 || (echo "缺少 llvm-rc，请先执行: brew install llvm 并将 llvm/bin 加入 PATH" >&2; exit 1)
	rustup target add x86_64-pc-windows-msvc
	$(PNPM) --filter @mview/desktop tauri build --no-bundle --runner cargo-xwin --target x86_64-pc-windows-msvc
	rm -rf bundle
	mkdir -p bundle
	cp target/x86_64-pc-windows-msvc/release/mview-desktop.exe bundle/mview-desktop.exe
endif

.PHONY: help install build build-mac build-windows build-windows-cross clean

help:
	@echo "可用命令："
	@echo "  make install        安装前端依赖"
	@echo "  make build          构建当前平台可执行程序并输出到 bundle/"
	@echo "  make build-mac      在 macOS 上构建可执行程序 bundle/mview-desktop"
	@echo "  make build-windows  在 Windows 上构建可执行程序 bundle/mview-desktop.exe"
	@echo "  make build-windows-cross  在 macOS 上交叉编译 bundle/mview-desktop.exe"
	@echo "  make clean          清理构建产物"

install:
	$(PNPM) install --frozen-lockfile

clean:
ifeq ($(OS),Windows_NT)
	powershell -NoProfile -Command "Remove-Item -Recurse -Force apps/desktop/dist, target/release/bundle, bundle -ErrorAction SilentlyContinue"
else
	rm -rf apps/desktop/dist target/release/bundle bundle
endif
