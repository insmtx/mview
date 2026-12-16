//! SQLite 适配器：WAL、外键、事务与版本化 Migration。

pub mod migrations;
pub mod repositories;

use std::path::Path;
use std::sync::{Arc, Mutex};

use mview_shared::error::{AppError, AppResult};
use rusqlite::Connection;

pub use migrations::{apply_migrations, Migration, MIGRATIONS};
pub use repositories::{
    SqliteGroupRepository, SqliteOperationLogRepository, SqliteProfileRepository,
    SqliteRuntimeQuery, SqliteRuntimeRepository, SqliteSessionRepository, SqliteSettingsRepository,
    SqliteSnapshotRepository, SqliteTemplateRepository,
};

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database schema version {found} is newer than supported version {supported}")]
    SchemaTooNew { found: u32, supported: u32 },
    #[error("migration configuration invalid: {0}")]
    InvalidMigration(String),
}

impl DatabaseError {
    pub fn into_app_error(self) -> AppError {
        match self {
            Self::SchemaTooNew { found, supported } => AppError::new(
                "SYSTEM_DATABASE_VERSION_UNSUPPORTED",
                format!(
                    "database schema version {found} is newer than supported version {supported}"
                ),
            ),
            Self::Sqlite(err) => {
                AppError::new("SYSTEM_DATABASE_ERROR", format!("sqlite error: {err}"))
            }
            Self::Io(err) => {
                AppError::new("SYSTEM_DATABASE_ERROR", format!("database io error: {err}"))
            }
            Self::InvalidMigration(msg) => {
                AppError::new("SYSTEM_DATABASE_ERROR", format!("migration error: {msg}"))
            }
        }
    }
}

pub type DbResult<T> = Result<T, DatabaseError>;

/// 线程安全的 SQLite 连接句柄，供各 Repository 共享。
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> DbResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        configure(&conn)?;
        apply_migrations(&mut conn, MIGRATIONS)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> DbResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        configure(&conn)?;
        apply_migrations(&mut conn, MIGRATIONS)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn migrate(&self) -> DbResult<()> {
        let mut conn = self.lock()?;
        apply_migrations(&mut conn, MIGRATIONS)
    }

    /// 在单连接互斥保护下执行数据库操作。
    pub fn with<T>(&self, f: impl FnOnce(&mut Connection) -> AppResult<T>) -> AppResult<T> {
        let mut conn = self.lock().map_err(|e| {
            AppError::new(
                "SYSTEM_DATABASE_ERROR",
                format!("database lock failed: {e}"),
            )
        })?;
        f(&mut conn)
    }

    /// 在事务中执行，闭包返回 Err 时自动回滚。
    pub fn with_transaction<T>(
        &self,
        f: impl FnOnce(&rusqlite::Transaction<'_>) -> AppResult<T>,
    ) -> AppResult<T> {
        let mut conn = self.lock().map_err(|e| {
            AppError::new(
                "SYSTEM_DATABASE_ERROR",
                format!("database lock failed: {e}"),
            )
        })?;
        let tx = conn.transaction().map_err(|e| {
            AppError::new("SYSTEM_DATABASE_ERROR", format!("begin transaction: {e}"))
        })?;
        let value = f(&tx)?;
        tx.commit().map_err(|e| {
            AppError::new("SYSTEM_DATABASE_ERROR", format!("commit transaction: {e}"))
        })?;
        Ok(value)
    }

    fn lock(&self) -> DbResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| DatabaseError::InvalidMigration("database mutex poisoned".into()))
    }
}

pub fn configure(conn: &Connection) -> DbResult<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_in_memory_applies_all_migrations() {
        let db = Db::open_in_memory().unwrap();
        db.with(|conn| {
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, MIGRATIONS.len() as i64);
            let sessions: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='sessions'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(sessions, 1);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn transaction_rolls_back_on_error() {
        let db = Db::open_in_memory().unwrap();
        let result: AppResult<()> = db.with_transaction(|tx| {
            tx.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES ('k', 'v', 1)",
                [],
            )
            .map_err(|e| AppError::internal(e.to_string()))?;
            Err(AppError::internal("forced rollback"))
        });
        assert!(result.is_err());
        db.with(|conn| {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM app_settings WHERE key = 'k'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 0);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn rejects_newer_unknown_schema_version() {
        let mut conn = Connection::open_in_memory().unwrap();
        configure(&conn).unwrap();
        apply_migrations(&mut conn, MIGRATIONS).unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (999, 0)",
            [],
        )
        .unwrap();
        let err = apply_migrations(&mut conn, MIGRATIONS).unwrap_err();
        assert!(matches!(
            err,
            DatabaseError::SchemaTooNew { found: 999, .. }
        ));
    }
}
