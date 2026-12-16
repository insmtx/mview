-- 0002_runtime_chrome_version.sql
-- 运行态记录启动时探测到的 Chrome 版本（路径由 exe_path 记录），满足阶段三
-- “Chrome 版本/路径写入运行态”的要求。

ALTER TABLE runtime_instances ADD COLUMN chrome_version TEXT;
