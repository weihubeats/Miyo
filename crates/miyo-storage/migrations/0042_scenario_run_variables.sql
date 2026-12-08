-- 场景单次运行变量：每次运行开始时求值一次，供后续步骤复用同一个动态值。
--
-- 增量列 + 默认空数组：旧行读出来是 []，行为与加列前一致。
-- 回滚：SQLite ≥ 3.35 可 `ALTER TABLE scenarios DROP COLUMN variables_json`。
ALTER TABLE scenarios ADD COLUMN variables_json TEXT NOT NULL DEFAULT '[]';
