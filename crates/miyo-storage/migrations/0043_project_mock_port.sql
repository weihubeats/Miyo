-- 项目 Mock 固定端口。NULL = 尚未分配，首次启动时从 4010 起探测并写回。
-- 增量可空列：旧行读出来是 NULL，行为与加列前一致（仍自动分配）。
-- 回滚：SQLite ≥ 3.35 可 `ALTER TABLE projects DROP COLUMN mock_port`。
ALTER TABLE projects ADD COLUMN mock_port INTEGER;
