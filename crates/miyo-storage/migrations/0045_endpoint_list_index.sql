-- 0045：接口列表稳定分页索引
--
-- list_endpoints 按 (sort_order, created_at, id) 稳定排序并用 LIMIT/OFFSET 翻页；
-- 复合索引让 SQLite 直接按序扫描并提前停止，避免全项目行取出后临时排序。
-- name/path 子串检索（lower(...) LIKE '%...%'）不使用 B-tree 索引，故不额外建索引。

CREATE INDEX IF NOT EXISTS idx_endpoints_project_sort
    ON endpoints (project_id, sort_order, created_at, id);
