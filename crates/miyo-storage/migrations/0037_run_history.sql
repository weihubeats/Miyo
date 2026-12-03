-- 执行历史与批次报告增强（0037）。
--
-- 目标：历史页可按场景 / 目录 / 套件 / 批次 / 环境 / 状态 / 时间筛选与分页，
-- 批次报告可展示失败步骤与失败分类；同时不新增任何响应正文副本。
--
-- * scenario_runs 增加快照 / 归属 / 触发方式 / 批次关联 / 失败分类列：
--   - scenario_name / folder_id 为运行当时的快照（场景改名或移动后历史仍可读）；
--   - batch_id 关联批次（无外键：批次历史与单场景历史互不级联删除）；
--   - failure_kind 为失败分类（http_request / http_status / assertion /
--     extract / script / environment / timeout / other）。
-- * test_run_batch_items 增加失败步骤位次 / 名称 / 失败分类，批次报告不必
--   回读每条完整 results_json 即可展示「哪个步骤失败、为什么」。
-- * 索引覆盖历史页常用过滤与排序；批次明细按 execution_record_id 支持反查。
ALTER TABLE scenario_runs ADD COLUMN scenario_name TEXT NOT NULL DEFAULT '';
ALTER TABLE scenario_runs ADD COLUMN folder_id TEXT;
ALTER TABLE scenario_runs ADD COLUMN trigger TEXT NOT NULL DEFAULT 'manual';
ALTER TABLE scenario_runs ADD COLUMN batch_id TEXT;
ALTER TABLE scenario_runs ADD COLUMN failure_kind TEXT;

-- 回填历史行的场景名 / 目录快照（已删除场景的孤儿行保持空串）。
UPDATE scenario_runs
SET scenario_name = COALESCE(
        (SELECT name FROM scenarios WHERE scenarios.id = scenario_runs.scenario_id),
        scenario_name
    ),
    folder_id = COALESCE(
        folder_id,
        (SELECT folder_id FROM scenarios WHERE scenarios.id = scenario_runs.scenario_id)
    )
WHERE scenario_name = '' OR folder_id IS NULL;

-- 批次执行历史：旧行 meta_json 已带 batch.batchId，回填关联与触发方式。
UPDATE scenario_runs
SET trigger = 'batch',
    batch_id = json_extract(meta_json, '$.batch.batchId')
WHERE meta_json IS NOT NULL
  AND json_extract(meta_json, '$.batch.batchId') IS NOT NULL;

-- 矩阵执行历史：旧行 meta_json.matrix 存在即视为 matrix 触发。
UPDATE scenario_runs
SET trigger = 'matrix'
WHERE trigger = 'manual'
  AND meta_json IS NOT NULL
  AND json_extract(meta_json, '$.matrix') IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_scenario_runs_finished
    ON scenario_runs(finished_at DESC);
CREATE INDEX IF NOT EXISTS idx_scenario_runs_batch
    ON scenario_runs(batch_id);
CREATE INDEX IF NOT EXISTS idx_scenario_runs_env
    ON scenario_runs(environment_id, finished_at DESC);
CREATE INDEX IF NOT EXISTS idx_scenario_runs_folder
    ON scenario_runs(folder_id, finished_at DESC);
CREATE INDEX IF NOT EXISTS idx_scenario_runs_trigger
    ON scenario_runs(trigger, finished_at DESC);

ALTER TABLE test_run_batch_items ADD COLUMN failed_step_index INTEGER;
ALTER TABLE test_run_batch_items ADD COLUMN failed_step_name TEXT;
ALTER TABLE test_run_batch_items ADD COLUMN failure_kind TEXT;

CREATE INDEX IF NOT EXISTS idx_test_run_batch_items_run
    ON test_run_batch_items(execution_record_id);