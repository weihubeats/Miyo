-- 批次套件级变量上下文开关（0040）。
--
-- pass_vars = 串行执行时把前一个场景提取的变量合并进下一个场景的初始变量
-- （电商链路「登录 → 下单 → 支付」跨场景传递）。随批次持久化：恢复 / 重跑
-- 保留语义；默认 0（关闭，行为与旧行一致）。
ALTER TABLE test_run_batches ADD COLUMN pass_vars INTEGER NOT NULL DEFAULT 0;
