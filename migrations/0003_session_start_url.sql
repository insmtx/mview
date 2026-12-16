-- 0003_session_start_url.sql
-- 会话可配置初始页面 URL；旧数据默认空字符串。
ALTER TABLE sessions ADD COLUMN start_url TEXT NOT NULL DEFAULT '';
