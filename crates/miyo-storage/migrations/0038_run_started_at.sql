-- 执行历史开始时间（0038）。
--
-- 历史列表需要展示「开始 / 结束时间」，但 meta_json 还包含步骤快照与变量
-- 快照（可能较大）；摘要查询不应读取该列。这里把开始时刻单独落一列。
-- 旧行从 meta_json.startedAt 回填（没有元信息的行保持 NULL，前端显示 —）。
ALTER TABLE scenario_runs ADD COLUMN started_at TEXT;

UPDATE scenario_runs
SET started_at = json_extract(meta_json, '$.startedAt')
WHERE started_at IS NULL
  AND meta_json IS NOT NULL;
