-- 执行历史失败步骤定位（0039）。
--
-- 历史页行内直接展示「哪个步骤失败」，不必点进详情回读 results_json：
-- * scenario_runs 增加首个失败主步骤的位次 / 名称列（口径与批次明细一致：
--   取步骤自身 step_index（启用步骤 0-based）与 endpoint_name，首个
--   failed / blocked 主步骤）。
-- * 存量行从 results_json 回填（best-effort：旧结果缺 step_status 时按
--   cancelled / ok 推导，与 effective_status 同口径）。
-- * 失败分类筛选索引（历史页按 failure_kind 过滤 + 按完成时间排序）。
ALTER TABLE scenario_runs ADD COLUMN failed_step_index INTEGER;
ALTER TABLE scenario_runs ADD COLUMN failed_step_name TEXT;

-- 回填存量失败行（只处理 fail_count > 0；只看主步骤 phase IS NULL，
-- 与落库分类口径一致）。位次优先取步骤自身 step_index，缺省回退数组下标。
UPDATE scenario_runs
SET failed_step_index = COALESCE(
        json_extract(failed.value, '$.step_index'),
        CAST(failed.key AS INTEGER)
    ),
    failed_step_name = json_extract(failed.value, '$.endpoint_name')
FROM json_each(scenario_runs.results_json) AS failed
WHERE scenario_runs.fail_count > 0
  AND json_extract(failed.value, '$.phase') IS NULL
  AND COALESCE(json_extract(failed.value, '$.cancelled'), 0) = 0
  AND (
        COALESCE(json_extract(failed.value, '$.step_status'), '') IN ('failed', 'blocked')
        OR (
            json_extract(failed.value, '$.step_status') IS NULL
            AND COALESCE(json_extract(failed.value, '$.ok'), 1) = 0
        )
      )
  AND CAST(failed.key AS INTEGER) = (
        SELECT MIN(CAST(inner_step.key AS INTEGER))
        FROM json_each(scenario_runs.results_json) AS inner_step
        WHERE json_extract(inner_step.value, '$.phase') IS NULL
          AND COALESCE(json_extract(inner_step.value, '$.cancelled'), 0) = 0
          AND (
                COALESCE(json_extract(inner_step.value, '$.step_status'), '') IN ('failed', 'blocked')
                OR (
                    json_extract(inner_step.value, '$.step_status') IS NULL
                    AND COALESCE(json_extract(inner_step.value, '$.ok'), 1) = 0
                )
              )
      );

CREATE INDEX IF NOT EXISTS idx_scenario_runs_failure_kind
    ON scenario_runs(failure_kind, finished_at DESC);
