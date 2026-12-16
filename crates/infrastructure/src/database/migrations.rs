//! 版本化 SQLite Migration 执行器。

use rusqlite::Connection;

use super::DatabaseError;

pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub sql: &'static str,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_init",
        sql: include_str!("../../../../migrations/0001_init.sql"),
    },
    Migration {
        version: 2,
        name: "0002_runtime_chrome_version",
        sql: include_str!("../../../../migrations/0002_runtime_chrome_version.sql"),
    },
    Migration {
        version: 3,
        name: "0003_session_start_url",
        sql: include_str!("../../../../migrations/0003_session_start_url.sql"),
    },
];

/// 按版本号升序在事务内执行未应用的迁移；失败整体回滚。
/// 如果数据库已存在比当前程序支持版本更新的迁移记录，则安全拒绝启动。
pub fn apply_migrations(
    conn: &mut Connection,
    migrations: &[Migration],
) -> Result<(), DatabaseError> {
    for pair in migrations.windows(2) {
        if pair[0].version >= pair[1].version {
            return Err(DatabaseError::InvalidMigration(
                "migration versions must be strictly increasing".into(),
            ));
        }
    }
    let supported = migrations.iter().map(|m| m.version).max().unwrap_or(0);

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let max_applied: Option<u32> =
        conn.query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get::<_, Option<i64>>(0).map(|v| v.map(|v| v as u32))
        })?;
    if let Some(found) = max_applied {
        if found > supported {
            return Err(DatabaseError::SchemaTooNew { found, supported });
        }
    }

    for migration in migrations {
        let applied: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
            [migration.version],
            |row| row.get(0),
        )?;
        if applied {
            continue;
        }

        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)?;
        let now = mview_shared::now_unix_secs();
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            rusqlite::params![migration.version, now],
        )?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_migration_is_rolled_back() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute_batch("CREATE TABLE marker (id INTEGER PRIMARY KEY);")
            .unwrap();

        let failing = [
            Migration {
                version: 1,
                name: "ok_part",
                sql: "INSERT INTO marker (id) VALUES (1);",
            },
            Migration {
                version: 2,
                name: "broken",
                sql: "INSERT INTO marker (id) VALUES (2); THIS IS NOT SQL;",
            },
        ];
        assert!(apply_migrations(&mut conn, &failing).is_err());

        let applied_versions: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(applied_versions, 1);
        let marker_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM marker", [], |r| r.get(0))
            .unwrap();
        // migration 2 失败回滚，不应留下 id=2
        assert_eq!(marker_count, 1);
    }

    #[test]
    fn rejects_non_increasing_versions() {
        let mut conn = Connection::open_in_memory().unwrap();
        let bad = [
            Migration {
                version: 2,
                name: "a",
                sql: "",
            },
            Migration {
                version: 2,
                name: "b",
                sql: "",
            },
        ];
        assert!(matches!(
            apply_migrations(&mut conn, &bad),
            Err(DatabaseError::InvalidMigration(_))
        ));
    }
}
