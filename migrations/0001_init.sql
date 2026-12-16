-- 0001_init.sql
-- 结构化元数据（Session/Profile/Runtime/Snapshot/Device/审计/设置）。
-- 不存储 Cookie、LocalStorage 等身份数据明文；快照仅存密文文件与元数据。

CREATE TABLE IF NOT EXISTS profiles (
    id TEXT PRIMARY KEY,
    directory TEXT NOT NULL UNIQUE,
    size INTEGER NOT NULL DEFAULT 0,
    chrome_version TEXT,
    created_at INTEGER NOT NULL,
    last_used_at INTEGER
);

CREATE TABLE IF NOT EXISTS session_groups (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS proxies (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('http', 'https', 'socks5')),
    host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port > 0 AND port <= 65535),
    username TEXT,
    credential_ref TEXT,
    note TEXT NOT NULL DEFAULT '',
    group_id TEXT,
    last_check_json TEXT
);

CREATE TABLE IF NOT EXISTS extensions (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    manifest_version INTEGER NOT NULL,
    install_path TEXT NOT NULL,
    manifest_hash TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('local', 'imported')),
    enabled INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    config_json TEXT NOT NULL,
    schema_version INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    note TEXT NOT NULL DEFAULT '',
    group_id TEXT REFERENCES session_groups(id) ON DELETE SET NULL,
    profile_id TEXT NOT NULL UNIQUE REFERENCES profiles(id),
    proxy_id TEXT REFERENCES proxies(id) ON DELETE SET NULL,
    template_id TEXT REFERENCES templates(id) ON DELETE SET NULL,
    ua_override TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS session_tags (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    tag TEXT NOT NULL,
    PRIMARY KEY (session_id, tag)
);

CREATE TABLE IF NOT EXISTS session_extensions (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    extension_id TEXT NOT NULL REFERENCES extensions(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (session_id, extension_id)
);

CREATE TABLE IF NOT EXISTS runtime_instances (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    profile_id TEXT NOT NULL REFERENCES profiles(id),
    pid INTEGER,
    process_started_at INTEGER,
    exe_path TEXT,
    profile_dir TEXT NOT NULL,
    debug_port INTEGER,
    ws_endpoint TEXT,
    state TEXT NOT NULL CHECK (state IN (
        'stopped', 'starting', 'running', 'stopping', 'crashed', 'recovering', 'error'
    )),
    last_heartbeat_at INTEGER,
    error_code TEXT,
    started_at INTEGER NOT NULL,
    stopped_at INTEGER
);

CREATE TABLE IF NOT EXISTS snapshots (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    blob_path TEXT NOT NULL,
    algorithm TEXT NOT NULL,
    size INTEGER NOT NULL DEFAULT 0,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    redeemed_at INTEGER,
    destroyed_at INTEGER
);

CREATE TABLE IF NOT EXISTS devices (
    device_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    public_key TEXT NOT NULL,
    paired_at INTEGER NOT NULL,
    last_seen_at INTEGER,
    status TEXT NOT NULL CHECK (status IN ('online', 'offline', 'revoked')),
    scopes TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE IF NOT EXISTS operation_logs (
    id TEXT PRIMARY KEY,
    session_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
    actor TEXT NOT NULL,
    operation TEXT NOT NULL,
    status TEXT NOT NULL,
    message TEXT NOT NULL DEFAULT '',
    trace_id TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

-- 同一会话 / Profile 同一时间只允许一个有效运行实例。
CREATE UNIQUE INDEX IF NOT EXISTS idx_runtime_active_session
    ON runtime_instances(session_id)
    WHERE state IN ('starting', 'running', 'stopping', 'recovering');

CREATE UNIQUE INDEX IF NOT EXISTS idx_runtime_active_profile
    ON runtime_instances(profile_id)
    WHERE state IN ('starting', 'running', 'stopping', 'recovering');

CREATE INDEX IF NOT EXISTS idx_snapshots_expiry
    ON snapshots(status, expires_at);

CREATE INDEX IF NOT EXISTS idx_sessions_group
    ON sessions(group_id);

CREATE INDEX IF NOT EXISTS idx_sessions_updated
    ON sessions(updated_at, id);

CREATE INDEX IF NOT EXISTS idx_session_tags_tag
    ON session_tags(tag);

CREATE INDEX IF NOT EXISTS idx_operation_logs_session
    ON operation_logs(session_id, created_at);
