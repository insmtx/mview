# AGENTS.md

Local multi-session Chrome manager: Tauri 2 + React/TS frontend, Rust workspace core, optional relay service. Docs and code comments are primarily Chinese; keep new docs/comments consistent.

## Commands (match CI)

```bash
bash scripts/verify-boundaries.sh
pnpm --filter @mview/desktop typecheck
pnpm --filter @mview/desktop build
cargo check --workspace --all-targets
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

- Run a single Rust test: `cargo test -p mview-infrastructure <test_name>` (e.g. `snapshot_flow`).
- Frontend requires pnpm 9.15.0 (`packageManager`); `pnpm install --no-frozen-lockfile` is what CI uses.
- There is no frontend lint script despite mentions in `docs/实施路线图.md`.
- Dev app: `pnpm tauri dev` (Vite fixed to port 1420, `strictPort`; Rust logs visible in terminal).

## Architecture & boundaries

- `crates/domain`: pure models/state machines, no I/O. `crates/application`: use cases + port traits, no infrastructure/Tauri/SQLite. `crates/infrastructure`: adapters implementing application ports. `crates/contracts`: shared DTOs/protocol, no business logic. `apps/desktop/src-tauri`: Tauri shell/composition root. `services/relay`: independent relay service.
- `scripts/verify-boundaries.sh` greps crate manifests for forbidden deps; CI fails on violations. Do not "fix" layering by adding deps across these crates.
- Composition root is `apps/desktop/src-tauri/src/bootstrap.rs`; registering a new Tauri command also requires adding it to `tauri::generate_handler!` in `src/app.rs`, plus DTOs in `crates/contracts/src/commands.rs` and frontend IPC types in `apps/desktop/src/services/ipc/types.ts`. Serde structs use `#[serde(rename_all = "camelCase")]`; Rust validation is authoritative, frontend Zod is preliminary.
- `crates/shared` must stay dependency-light (no business/Tauri/SQLite/network deps).

## Data & migrations

- SQL migrations live in `migrations/*.sql` and are embedded via `include_str!` in `crates/infrastructure/src/database/migrations.rs`; adding a migration requires appending a `Migration` entry to `MIGRATIONS` with a strictly increasing version. `Db::open` applies them transactionally and rejects DBs newer than the binary supports.
- SQLite is WAL + foreign keys; tests use `Db::open_in_memory()` (applies all migrations). Runtime data dirs are per-OS defaults in `bootstrap.rs`.
- Never store Cookie/localStorage plaintext or snapshot tokens/keys in SQLite or audit logs; snapshots store ciphertext + token SHA-256 hash, redeem once, destroy blob.

## Cargo/workspace quirks

- Root `Cargo.toml` `members` includes `apps/desktop/src-tauri` but `exclude` lists `apps/desktop`; pnpm workspace (`pnpm-workspace.yaml`) covers `apps/desktop` only (`packages/*` is currently absent).
- `tests/` subdirectories (`unit`, `integration`, `recovery`, `security`, `compatibility`, `e2e`) are empty placeholders; real Rust tests are inline `#[cfg(test)]` modules and `crates/infrastructure/tests/`.
- CI runs Ubuntu + Windows matrices (Rust on ubuntu-22.04/windows-latest, frontend ubuntu/windows). Linux builds need Tauri apt deps listed in `.github/workflows/ci.yml`.

## Release

- Workflow triggers only on tags matching `vX.Y.Z` (no pre-release suffix, no leading zeros). Bump versions together in `Cargo.toml` (`workspace.package`), `package.json`, `apps/desktop/package.json`, `apps/desktop/src-tauri/tauri.conf.json`; `scripts/check-version.py <version>` verifies them.
