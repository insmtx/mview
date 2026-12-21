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
	cargo build --release -p mview-cli
	powershell -NoProfile -Command "Copy-Item target/release/mview-cli.exe bundle/mview-cli.exe"
else
build: build-mac

build-mac:
	@if [ "$$(uname -s)" != "Darwin" ]; then \
		echo "错误：macOS 可执行程序必须在 macOS 上构建"; \
		exit 1; \
	fi
	$(PNPM) --filter @mview/desktop tauri build --no-bundle
	cargo build --release -p mview-cli
	rm -rf bundle
	mkdir -p bundle
	cp target/release/mview-desktop bundle/mview-desktop
	cp target/release/mview-cli bundle/mview-cli

build-windows:
	@echo "错误：Windows 可执行程序必须在 Windows 上构建（或使用 GitHub Actions 的 build-exe 工作流）" >&2
	@exit 1
endif

.PHONY: help install build build-mac build-windows clean

help:
	@echo "可用命令："
	@echo "  make install        安装前端依赖"
	@echo "  make build          构建当前平台可执行程序（桌面端与命令行工具）并输出到 bundle/"
	@echo "  make build-mac      在 macOS 上构建可执行程序 bundle/mview-desktop 与 bundle/mview-cli"
	@echo "  make build-windows  在 Windows 上构建可执行程序 bundle/mview-desktop.exe 与 bundle/mview-cli.exe"
	@echo "  make clean          清理构建产物"

install:
	$(PNPM) install --frozen-lockfile

clean:
ifeq ($(OS),Windows_NT)
	powershell -NoProfile -Command "Remove-Item -Recurse -Force apps/desktop/dist, target/release/bundle, bundle -ErrorAction SilentlyContinue"
else
	rm -rf apps/desktop/dist target/release/bundle bundle
endif
