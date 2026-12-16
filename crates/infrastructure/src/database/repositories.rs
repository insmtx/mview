//! SQLite Repository 实现（Session / Profile / Template / Group / Log / Settings / RuntimeQuery）。

use async_trait::async_trait;
use mview_application::commands::SessionQuery;
use mview_application::ports::{
    GroupRepository, OperationLogRepository, ProfileRepository, RuntimeQuery, RuntimeRepository,
    SessionRepository, SettingsRepository, SnapshotRepository, TemplateRepository,
};
use mview_domain::browser::BrowserState;
use mview_domain::operation::OperationLog;
use mview_domain::profile::Profile;
use mview_domain::runtime::RuntimeInstance;
use mview_domain::session::{Session, SessionGroup};
use mview_domain::snapshot::{SnapshotRecord, SnapshotStatus};
use mview_domain::template::SessionTemplate;
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use rusqlite::{params, Connection, OptionalExtension, Row};

use super::Db;

fn sql_err(context: &str, err: rusqlite::Error) -> AppError {
    AppError::new("SYSTEM_DATABASE_ERROR", format!("{context}: {err}"))
}

// ---------------------------------------------------------------------------
// SessionRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteSessionRepository {
    db: Db,
}

impl SqliteSessionRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

const SESSION_COLUMNS: &str =
    "id, name, note, start_url, group_id, profile_id, proxy_id, template_id, ua_override, created_at, updated_at";

fn session_from_row(row: &Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        name: row.get(1)?,
        note: row.get(2)?,
        start_url: row.get(3)?,
        group_id: row.get(4)?,
        tags: Vec::new(),
        profile_id: row.get(5)?,
        proxy_id: row.get(6)?,
        template_id: row.get(7)?,
        extension_ids: Vec::new(),
        ua_override: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
    })
}

fn load_tags(conn: &Connection, session_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt =
        conn.prepare("SELECT tag FROM session_tags WHERE session_id = ?1 ORDER BY tag")?;
    let rows = stmt.query_map([session_id], |r| r.get::<_, String>(0))?;
    rows.collect()
}

fn load_extensions(conn: &Connection, session_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT extension_id FROM session_extensions WHERE session_id = ?1 ORDER BY extension_id",
    )?;
    let rows = stmt.query_map([session_id], |r| r.get::<_, String>(0))?;
    rows.collect()
}

impl SqliteSessionRepository {
    fn hydrate(conn: &Connection, mut session: Session) -> AppResult<Session> {
        session.tags = load_tags(conn, &session.id).map_err(|e| sql_err("load tags", e))?;
        session.extension_ids =
            load_extensions(conn, &session.id).map_err(|e| sql_err("load extensions", e))?;
        Ok(session)
    }
}

#[async_trait]
impl SessionRepository for SqliteSessionRepository {
    async fn get(&self, id: &str) -> AppResult<Option<Session>> {
        self.db.with(|conn| {
            let sql = format!("SELECT {SESSION_COLUMNS} FROM sessions WHERE id = ?1");
            let session = conn
                .query_row(&sql, [id], session_from_row)
                .optional()
                .map_err(|e| sql_err("get session", e))?;
            match session {
                Some(session) => Ok(Some(Self::hydrate(conn, session)?)),
                None => Ok(None),
            }
        })
    }

    async fn list(&self, query: &SessionQuery) -> AppResult<Vec<Session>> {
        self.db.with(|conn| {
            let mut sql = format!("SELECT {SESSION_COLUMNS} FROM sessions s WHERE 1=1");
            let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

            if let Some(keyword) = query.keyword.as_ref().filter(|k| !k.trim().is_empty()) {
                sql.push_str(" AND (s.name LIKE ? OR s.note LIKE ?)");
                let pattern = format!("%{}%", keyword.trim());
                values.push(Box::new(pattern.clone()));
                values.push(Box::new(pattern));
            }
            if let Some(group_id) = query.group_id.as_ref().filter(|g| !g.is_empty()) {
                sql.push_str(" AND s.group_id = ?");
                values.push(Box::new(group_id.clone()));
            }
            if let Some(tag) = query.tag.as_ref().filter(|t| !t.is_empty()) {
                sql.push_str(
                    " AND EXISTS (SELECT 1 FROM session_tags t WHERE t.session_id = s.id AND t.tag = ?)",
                );
                values.push(Box::new(tag.clone()));
            }
            if let Some(state) = query.state.as_ref().filter(|s| !s.is_empty()) {
                let active_states = "('starting','running','stopping','recovering')";
                if state == "stopped" {
                    sql.push_str(&format!(
                        " AND NOT EXISTS (SELECT 1 FROM runtime_instances r WHERE r.session_id = s.id AND r.state IN {active_states})"
                    ));
                } else {
                    sql.push_str(" AND EXISTS (SELECT 1 FROM runtime_instances r WHERE r.session_id = s.id AND r.state = ?)");
                    values.push(Box::new(state.clone()));
                }
            }
            sql.push_str(" ORDER BY s.created_at DESC, s.id DESC");

            let params: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v.as_ref()).collect();
            let mut stmt = conn.prepare(&sql).map_err(|e| sql_err("list sessions", e))?;
            let rows = stmt
                .query_map(params.as_slice(), session_from_row)
                .map_err(|e| sql_err("list sessions", e))?;
            let mut sessions = Vec::new();
            for row in rows {
                let session = row.map_err(|e| sql_err("list sessions row", e))?;
                sessions.push(Self::hydrate(conn, session)?);
            }
            Ok(sessions)
        })
    }

    async fn save(&self, session: &Session) -> AppResult<()> {
        self.db.with_transaction(|tx| {
            tx.execute(
                "INSERT INTO sessions
                    (id, name, note, start_url, group_id, profile_id, proxy_id, template_id, ua_override, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    note = excluded.note,
                    start_url = excluded.start_url,
                    group_id = excluded.group_id,
                    profile_id = excluded.profile_id,
                    proxy_id = excluded.proxy_id,
                    template_id = excluded.template_id,
                    ua_override = excluded.ua_override,
                    updated_at = excluded.updated_at",
                params![
                    session.id,
                    session.name,
                    session.note,
                    session.start_url,
                    session.group_id,
                    session.profile_id,
                    session.proxy_id,
                    session.template_id,
                    session.ua_override,
                    session.created_at,
                    session.updated_at,
                ],
            )
            .map_err(|e| map_constraint(e, "save session"))?;

            tx.execute("DELETE FROM session_tags WHERE session_id = ?1", [&session.id])
                .map_err(|e| sql_err("clear session tags", e))?;
            for tag in &session.tags {
                tx.execute(
                    "INSERT OR IGNORE INTO session_tags (session_id, tag) VALUES (?1, ?2)",
                    params![session.id, tag],
                )
                .map_err(|e| sql_err("insert session tag", e))?;
            }

            tx.execute(
                "DELETE FROM session_extensions WHERE session_id = ?1",
                [&session.id],
            )
            .map_err(|e| sql_err("clear session extensions", e))?;
            for extension_id in &session.extension_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO session_extensions (session_id, extension_id, enabled)
                     VALUES (?1, ?2, 1)",
                    params![session.id, extension_id],
                )
                .map_err(|e| map_constraint(e, "insert session extension"))?;
            }
            Ok(())
        })
    }

    async fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM sessions WHERE id = ?1", [id])
                .map_err(|e| sql_err("delete session", e))?;
            Ok(())
        })
    }
}

fn map_constraint(err: rusqlite::Error, context: &str) -> AppError {
    match err {
        rusqlite::Error::SqliteFailure(e, _)
            if e.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            AppError::new(
                "VALIDATION_CONFLICT",
                format!("{context}: referenced record missing or violates unique constraint"),
            )
        }
        other => sql_err(context, other),
    }
}

// ---------------------------------------------------------------------------
// GroupRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteGroupRepository {
    db: Db,
}

impl SqliteGroupRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

#[async_trait]
impl GroupRepository for SqliteGroupRepository {
    async fn list_groups(&self) -> AppResult<Vec<SessionGroup>> {
        self.db.with(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, sort_order FROM session_groups ORDER BY sort_order, name",
                )
                .map_err(|e| sql_err("list groups", e))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok(SessionGroup {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        sort_order: row.get(2)?,
                    })
                })
                .map_err(|e| sql_err("list groups", e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| sql_err("list groups row", e))
        })
    }

    async fn save_group(&self, group: &SessionGroup) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO session_groups (id, name, sort_order) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name, sort_order = excluded.sort_order",
                params![group.id, group.name, group.sort_order],
            )
            .map_err(|e| map_constraint(e, "save group"))?;
            Ok(())
        })
    }

    async fn delete_group(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM session_groups WHERE id = ?1", [id])
                .map_err(|e| sql_err("delete group", e))?;
            Ok(())
        })
    }
}

// ---------------------------------------------------------------------------
// ProfileRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteProfileRepository {
    db: Db,
}

impl SqliteProfileRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

fn profile_from_row(row: &Row<'_>) -> rusqlite::Result<Profile> {
    Ok(Profile {
        id: row.get(0)?,
        directory: row.get(1)?,
        size: row.get::<_, i64>(2)?.max(0) as u64,
        chrome_version: row.get(3)?,
        created_at: row.get(4)?,
        last_used_at: row.get(5)?,
    })
}

#[async_trait]
impl ProfileRepository for SqliteProfileRepository {
    async fn get(&self, id: &str) -> AppResult<Option<Profile>> {
        self.db.with(|conn| {
            conn.query_row(
                "SELECT id, directory, size, chrome_version, created_at, last_used_at
                 FROM profiles WHERE id = ?1",
                [id],
                profile_from_row,
            )
            .optional()
            .map_err(|e| sql_err("get profile", e))
        })
    }

    async fn list(&self) -> AppResult<Vec<Profile>> {
        self.db.with(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, directory, size, chrome_version, created_at, last_used_at
                     FROM profiles ORDER BY created_at DESC",
                )
                .map_err(|e| sql_err("list profiles", e))?;
            let rows = stmt
                .query_map([], profile_from_row)
                .map_err(|e| sql_err("list profiles", e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| sql_err("list profiles row", e))
        })
    }

    async fn save(&self, profile: &Profile) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO profiles (id, directory, size, chrome_version, created_at, last_used_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(id) DO UPDATE SET
                    directory = excluded.directory,
                    size = excluded.size,
                    chrome_version = excluded.chrome_version,
                    last_used_at = excluded.last_used_at",
                params![
                    profile.id,
                    profile.directory,
                    profile.size.min(i64::MAX as u64) as i64,
                    profile.chrome_version,
                    profile.created_at,
                    profile.last_used_at,
                ],
            )
            .map_err(|e| map_constraint(e, "save profile"))?;
            Ok(())
        })
    }

    async fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM profiles WHERE id = ?1", [id])
                .map_err(|e| map_constraint(e, "delete profile"))?;
            Ok(())
        })
    }
}

// ---------------------------------------------------------------------------
// TemplateRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteTemplateRepository {
    db: Db,
}

impl SqliteTemplateRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

#[async_trait]
impl TemplateRepository for SqliteTemplateRepository {
    async fn get(&self, id: &str) -> AppResult<Option<SessionTemplate>> {
        self.db.with(|conn| {
            let raw: Option<(String, String)> = conn
                .query_row(
                    "SELECT name, config_json FROM templates WHERE id = ?1",
                    [id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(|e| sql_err("get template", e))?;
            match raw {
                None => Ok(None),
                Some((name, config_json)) => {
                    let mut template: SessionTemplate = serde_json::from_str(&config_json)
                        .map_err(|e| AppError::internal(format!("corrupt template json: {e}")))?;
                    template.id = id.to_string();
                    template.name = name;
                    Ok(Some(template))
                }
            }
        })
    }

    async fn list(&self) -> AppResult<Vec<SessionTemplate>> {
        self.db.with(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, name, config_json FROM templates ORDER BY updated_at DESC, id")
                .map_err(|e| sql_err("list templates", e))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(|e| sql_err("list templates", e))?;
            let mut templates = Vec::new();
            for row in rows {
                let (id, name, config_json) = row.map_err(|e| sql_err("list templates row", e))?;
                let mut template: SessionTemplate = serde_json::from_str(&config_json)
                    .map_err(|e| AppError::internal(format!("corrupt template json: {e}")))?;
                template.id = id;
                template.name = name;
                templates.push(template);
            }
            Ok(templates)
        })
    }

    async fn save(&self, template: &SessionTemplate) -> AppResult<()> {
        self.db.with(|conn| {
            let config = serde_json::to_string(template)
                .map_err(|e| AppError::internal(format!("serialize template: {e}")))?;
            let now = now_unix_secs();
            conn.execute(
                "INSERT INTO templates
                    (id, name, description, config_json, schema_version, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    description = excluded.description,
                    config_json = excluded.config_json,
                    schema_version = excluded.schema_version,
                    updated_at = excluded.updated_at",
                params![
                    template.id,
                    template.name,
                    template.description,
                    config,
                    template.schema_version,
                    now,
                    now
                ],
            )
            .map_err(|e| map_constraint(e, "save template"))?;
            Ok(())
        })
    }

    async fn delete(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute("DELETE FROM templates WHERE id = ?1", [id])
                .map_err(|e| sql_err("delete template", e))?;
            Ok(())
        })
    }
}

// ---------------------------------------------------------------------------
// OperationLogRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteOperationLogRepository {
    db: Db,
}

impl SqliteOperationLogRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

#[async_trait]
impl OperationLogRepository for SqliteOperationLogRepository {
    async fn append(&self, log: &OperationLog) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO operation_logs
                    (id, session_id, actor, operation, status, message, trace_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    log.id,
                    log.session_id,
                    log.actor,
                    log.operation,
                    log.status,
                    log.message,
                    log.trace_id,
                    log.created_at
                ],
            )
            .map_err(|e| sql_err("append operation log", e))?;
            Ok(())
        })
    }

    async fn list(&self, session_id: Option<&str>, limit: u32) -> AppResult<Vec<OperationLog>> {
        self.db.with(|conn| {
            let limit = limit.clamp(1, 1000) as i64;
            let map_row = |row: &Row<'_>| {
                Ok(OperationLog {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    actor: row.get(2)?,
                    operation: row.get(3)?,
                    status: row.get(4)?,
                    message: row.get(5)?,
                    trace_id: row.get(6)?,
                    created_at: row.get(7)?,
                })
            };
            let mut logs = Vec::new();
            if let Some(session_id) = session_id {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, session_id, actor, operation, status, message, trace_id, created_at
                         FROM operation_logs WHERE session_id = ?1
                         ORDER BY created_at DESC, id DESC LIMIT ?2",
                    )
                    .map_err(|e| sql_err("list operation logs", e))?;
                let rows = stmt
                    .query_map(params![session_id, limit], map_row)
                    .map_err(|e| sql_err("list operation logs", e))?;
                for row in rows {
                    logs.push(row.map_err(|e| sql_err("list operation logs row", e))?);
                }
            } else {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, session_id, actor, operation, status, message, trace_id, created_at
                         FROM operation_logs ORDER BY created_at DESC, id DESC LIMIT ?1",
                    )
                    .map_err(|e| sql_err("list operation logs", e))?;
                let rows = stmt
                    .query_map([limit], map_row)
                    .map_err(|e| sql_err("list operation logs", e))?;
                for row in rows {
                    logs.push(row.map_err(|e| sql_err("list operation logs row", e))?);
                }
            }
            Ok(logs)
        })
    }
}

// ---------------------------------------------------------------------------
// SettingsRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteSettingsRepository {
    db: Db,
}

impl SqliteSettingsRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

#[async_trait]
impl SettingsRepository for SqliteSettingsRepository {
    async fn get(&self, key: &str) -> AppResult<Option<String>> {
        self.db.with(|conn| {
            conn.query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                [key],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| sql_err("get setting", e))
        })
    }

    async fn set(&self, key: &str, value: &str) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, value, now_unix_secs()],
            )
            .map_err(|e| sql_err("set setting", e))?;
            Ok(())
        })
    }
}

// ---------------------------------------------------------------------------
// RuntimeQuery
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteRuntimeQuery {
    db: Db,
}

impl SqliteRuntimeQuery {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

const ACTIVE_RUNTIME_STATES: &str = "('starting','running','stopping','recovering')";

#[async_trait]
impl RuntimeQuery for SqliteRuntimeQuery {
    async fn is_session_active(&self, session_id: &str) -> AppResult<bool> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT EXISTS(SELECT 1 FROM runtime_instances WHERE session_id = ?1 AND state IN {ACTIVE_RUNTIME_STATES})"
            );
            let active: bool = conn
                .query_row(&sql, [session_id], |row| row.get(0))
                .map_err(|e| sql_err("check session active", e))?;
            Ok(active)
        })
    }

    async fn is_profile_active(&self, profile_id: &str) -> AppResult<bool> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT EXISTS(SELECT 1 FROM runtime_instances WHERE profile_id = ?1 AND state IN {ACTIVE_RUNTIME_STATES})"
            );
            let active: bool = conn
                .query_row(&sql, [profile_id], |row| row.get(0))
                .map_err(|e| sql_err("check profile active", e))?;
            Ok(active)
        })
    }
}

// ---------------------------------------------------------------------------
// RuntimeRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteRuntimeRepository {
    db: Db,
}

impl SqliteRuntimeRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

const RUNTIME_COLUMNS: &str = "id, session_id, profile_id, pid, process_started_at, exe_path, chrome_version, profile_dir, debug_port, ws_endpoint, state, last_heartbeat_at, error_code, started_at, stopped_at";

fn runtime_from_row(row: &Row<'_>) -> rusqlite::Result<RuntimeInstance> {
    let state_raw: String = row.get(10)?;
    let state = state_raw.parse::<BrowserState>().map_err(|_| {
        rusqlite::Error::FromSqlConversionFailure(
            10,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unknown runtime state: {state_raw}"),
            )),
        )
    })?;
    Ok(RuntimeInstance {
        id: row.get(0)?,
        session_id: row.get(1)?,
        profile_id: row.get(2)?,
        pid: row
            .get::<_, Option<i64>>(3)?
            .and_then(|p| u32::try_from(p).ok()),
        process_started_at: row.get(4)?,
        exe_path: row.get(5)?,
        chrome_version: row.get(6)?,
        profile_dir: row.get(7)?,
        debug_port: row
            .get::<_, Option<i64>>(8)?
            .and_then(|p| u16::try_from(p).ok()),
        ws_endpoint: row.get(9)?,
        state,
        last_heartbeat_at: row.get(11)?,
        error_code: row.get(12)?,
        started_at: row.get(13)?,
        stopped_at: row.get(14)?,
    })
}

#[async_trait]
impl RuntimeRepository for SqliteRuntimeRepository {
    async fn find_active_for_session(
        &self,
        session_id: &str,
    ) -> AppResult<Option<RuntimeInstance>> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT {RUNTIME_COLUMNS} FROM runtime_instances
                 WHERE session_id = ?1 AND state IN {ACTIVE_RUNTIME_STATES}
                 ORDER BY started_at DESC LIMIT 1"
            );
            conn.query_row(&sql, [session_id], runtime_from_row)
                .optional()
                .map_err(|e| sql_err("find active runtime", e))
        })
    }

    async fn find_active_for_profile(
        &self,
        profile_id: &str,
    ) -> AppResult<Option<RuntimeInstance>> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT {RUNTIME_COLUMNS} FROM runtime_instances
                 WHERE profile_id = ?1 AND state IN {ACTIVE_RUNTIME_STATES}
                 ORDER BY started_at DESC LIMIT 1"
            );
            conn.query_row(&sql, [profile_id], runtime_from_row)
                .optional()
                .map_err(|e| sql_err("find active runtime by profile", e))
        })
    }

    async fn latest_for_session(&self, session_id: &str) -> AppResult<Option<RuntimeInstance>> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT {RUNTIME_COLUMNS} FROM runtime_instances
                 WHERE session_id = ?1 ORDER BY started_at DESC, id DESC LIMIT 1"
            );
            conn.query_row(&sql, [session_id], runtime_from_row)
                .optional()
                .map_err(|e| sql_err("latest runtime", e))
        })
    }

    async fn list_active(&self) -> AppResult<Vec<RuntimeInstance>> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT {RUNTIME_COLUMNS} FROM runtime_instances
                 WHERE state IN {ACTIVE_RUNTIME_STATES} ORDER BY started_at ASC"
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| sql_err("list active runtimes", e))?;
            let rows = stmt
                .query_map([], runtime_from_row)
                .map_err(|e| sql_err("list active runtimes", e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| sql_err("list active runtime row", e))
        })
    }

    async fn list_latest(&self) -> AppResult<Vec<RuntimeInstance>> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT {RUNTIME_COLUMNS} FROM runtime_instances r
                 WHERE r.rowid = (
                    SELECT r2.rowid FROM runtime_instances r2
                    WHERE r2.session_id = r.session_id
                    ORDER BY r2.started_at DESC, r2.id DESC LIMIT 1
                 )"
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| sql_err("list latest runtimes", e))?;
            let rows = stmt
                .query_map([], runtime_from_row)
                .map_err(|e| sql_err("list latest runtimes", e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| sql_err("list latest runtime row", e))
        })
    }

    async fn save(&self, instance: &RuntimeInstance) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO runtime_instances
                    (id, session_id, profile_id, pid, process_started_at, exe_path, chrome_version,
                     profile_dir, debug_port, ws_endpoint, state, last_heartbeat_at, error_code,
                     started_at, stopped_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                 ON CONFLICT(id) DO UPDATE SET
                    pid = excluded.pid,
                    process_started_at = excluded.process_started_at,
                    exe_path = excluded.exe_path,
                    chrome_version = excluded.chrome_version,
                    profile_dir = excluded.profile_dir,
                    debug_port = excluded.debug_port,
                    ws_endpoint = excluded.ws_endpoint,
                    state = excluded.state,
                    last_heartbeat_at = excluded.last_heartbeat_at,
                    error_code = excluded.error_code,
                    stopped_at = excluded.stopped_at",
                params![
                    instance.id,
                    instance.session_id,
                    instance.profile_id,
                    instance.pid.map(i64::from),
                    instance.process_started_at,
                    instance.exe_path,
                    instance.chrome_version,
                    instance.profile_dir,
                    instance.debug_port.map(i64::from),
                    instance.ws_endpoint,
                    instance.state.as_str(),
                    instance.last_heartbeat_at,
                    instance.error_code,
                    instance.started_at,
                    instance.stopped_at,
                ],
            )
            .map_err(|e| map_constraint(e, "save runtime instance"))?;
            Ok(())
        })
    }
}

// ---------------------------------------------------------------------------
// SnapshotRepository
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SqliteSnapshotRepository {
    db: Db,
}

impl SqliteSnapshotRepository {
    pub fn new(db: Db) -> Self {
        Self { db }
    }
}

const SNAPSHOT_COLUMNS: &str = "id, session_id, status, blob_path, algorithm, size, token_hash, expires_at, created_at, redeemed_at, destroyed_at";

fn snapshot_status_as_str(status: SnapshotStatus) -> &'static str {
    match status {
        SnapshotStatus::Ready => "ready",
        SnapshotStatus::Redeeming => "redeeming",
        SnapshotStatus::Redeemed => "redeemed",
        SnapshotStatus::Expired => "expired",
        SnapshotStatus::Destroyed => "destroyed",
        SnapshotStatus::Failed => "failed",
    }
}

fn parse_snapshot_status(raw: &str) -> Option<SnapshotStatus> {
    match raw {
        "ready" => Some(SnapshotStatus::Ready),
        "redeeming" => Some(SnapshotStatus::Redeeming),
        "redeemed" => Some(SnapshotStatus::Redeemed),
        "expired" => Some(SnapshotStatus::Expired),
        "destroyed" => Some(SnapshotStatus::Destroyed),
        "failed" => Some(SnapshotStatus::Failed),
        _ => None,
    }
}

fn snapshot_from_row(row: &Row<'_>) -> rusqlite::Result<SnapshotRecord> {
    let status_raw: String = row.get(2)?;
    let status = parse_snapshot_status(&status_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            2,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("unknown snapshot status: {status_raw}"),
            )),
        )
    })?;
    Ok(SnapshotRecord {
        id: row.get(0)?,
        session_id: row.get(1)?,
        status,
        blob_path: row.get(3)?,
        algorithm: row.get(4)?,
        size: row.get::<_, i64>(5)?.max(0) as u64,
        token_hash: row.get(6)?,
        expires_at: row.get(7)?,
        created_at: row.get(8)?,
        redeemed_at: row.get(9)?,
        destroyed_at: row.get(10)?,
    })
}

#[async_trait]
impl SnapshotRepository for SqliteSnapshotRepository {
    async fn save(&self, record: &SnapshotRecord) -> AppResult<()> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO snapshots
                    (id, session_id, status, blob_path, algorithm, size, token_hash,
                     expires_at, created_at, redeemed_at, destroyed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                    status = excluded.status,
                    blob_path = excluded.blob_path,
                    algorithm = excluded.algorithm,
                    size = excluded.size,
                    token_hash = excluded.token_hash,
                    expires_at = excluded.expires_at,
                    redeemed_at = excluded.redeemed_at,
                    destroyed_at = excluded.destroyed_at",
                params![
                    record.id,
                    record.session_id,
                    snapshot_status_as_str(record.status),
                    record.blob_path,
                    record.algorithm,
                    record.size.min(i64::MAX as u64) as i64,
                    record.token_hash,
                    record.expires_at,
                    record.created_at,
                    record.redeemed_at,
                    record.destroyed_at,
                ],
            )
            .map_err(|e| map_constraint(e, "save snapshot"))?;
            Ok(())
        })
    }

    async fn get(&self, id: &str) -> AppResult<Option<SnapshotRecord>> {
        self.db.with(|conn| {
            let sql = format!("SELECT {SNAPSHOT_COLUMNS} FROM snapshots WHERE id = ?1");
            conn.query_row(&sql, [id], snapshot_from_row)
                .optional()
                .map_err(|e| sql_err("get snapshot", e))
        })
    }

    async fn list(&self, session_id: Option<&str>) -> AppResult<Vec<SnapshotRecord>> {
        self.db.with(|conn| {
            let mut records = Vec::new();
            if let Some(session_id) = session_id {
                let sql = format!(
                    "SELECT {SNAPSHOT_COLUMNS} FROM snapshots
                     WHERE session_id = ?1 ORDER BY created_at DESC, id DESC"
                );
                let mut stmt = conn
                    .prepare(&sql)
                    .map_err(|e| sql_err("list snapshots", e))?;
                let rows = stmt
                    .query_map([session_id], snapshot_from_row)
                    .map_err(|e| sql_err("list snapshots", e))?;
                for row in rows {
                    records.push(row.map_err(|e| sql_err("list snapshots row", e))?);
                }
            } else {
                let sql = format!(
                    "SELECT {SNAPSHOT_COLUMNS} FROM snapshots
                     ORDER BY created_at DESC, id DESC"
                );
                let mut stmt = conn
                    .prepare(&sql)
                    .map_err(|e| sql_err("list snapshots", e))?;
                let rows = stmt
                    .query_map([], snapshot_from_row)
                    .map_err(|e| sql_err("list snapshots", e))?;
                for row in rows {
                    records.push(row.map_err(|e| sql_err("list snapshots row", e))?);
                }
            }
            Ok(records)
        })
    }

    async fn find_by_token_hash(&self, token_hash: &str) -> AppResult<Option<SnapshotRecord>> {
        self.db.with(|conn| {
            let sql = format!("SELECT {SNAPSHOT_COLUMNS} FROM snapshots WHERE token_hash = ?1");
            conn.query_row(&sql, [token_hash], snapshot_from_row)
                .optional()
                .map_err(|e| sql_err("find snapshot by token", e))
        })
    }

    async fn mark_redeeming(&self, id: &str) -> AppResult<bool> {
        self.db.with(|conn| {
            // 单条 UPDATE 保证并发兑换 at-most-once。
            let affected = conn
                .execute(
                    "UPDATE snapshots SET status = 'redeeming'
                     WHERE id = ?1 AND status = 'ready'",
                    [id],
                )
                .map_err(|e| sql_err("mark snapshot redeeming", e))?;
            Ok(affected == 1)
        })
    }

    async fn mark_redeemed(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| {
            let now = now_unix_secs();
            conn.execute(
                "UPDATE snapshots
                 SET status = 'redeemed', redeemed_at = ?2, destroyed_at = ?2
                 WHERE id = ?1",
                params![id, now],
            )
            .map_err(|e| sql_err("mark snapshot redeemed", e))?;
            Ok(())
        })
    }

    async fn mark_expired(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| {
            let now = now_unix_secs();
            conn.execute(
                "UPDATE snapshots
                 SET status = 'expired', destroyed_at = COALESCE(destroyed_at, ?2)
                 WHERE id = ?1 AND status IN ('ready', 'redeeming')",
                params![id, now],
            )
            .map_err(|e| sql_err("mark snapshot expired", e))?;
            Ok(())
        })
    }

    async fn mark_destroyed(&self, id: &str) -> AppResult<()> {
        self.db.with(|conn| {
            let now = now_unix_secs();
            conn.execute(
                "UPDATE snapshots
                 SET status = 'destroyed', destroyed_at = COALESCE(destroyed_at, ?2)
                 WHERE id = ?1 AND status <> 'redeemed'",
                params![id, now],
            )
            .map_err(|e| sql_err("mark snapshot destroyed", e))?;
            Ok(())
        })
    }

    async fn list_expired(&self, now: i64) -> AppResult<Vec<SnapshotRecord>> {
        self.db.with(|conn| {
            let sql = format!(
                "SELECT {SNAPSHOT_COLUMNS} FROM snapshots
                 WHERE status IN ('ready', 'redeeming') AND expires_at <= ?1
                 ORDER BY expires_at ASC"
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| sql_err("list expired snapshots", e))?;
            let rows = stmt
                .query_map([now], snapshot_from_row)
                .map_err(|e| sql_err("list expired snapshots", e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| sql_err("list expired snapshot row", e))
        })
    }
}
