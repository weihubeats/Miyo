-- Java 方法项目级资产（0041）：目录树 + 已保存方法定义 + 调用历史关联。
-- 对标 HTTP 的 folders + endpoints，把「方法定义」与「易失的 PID / Runtime 会话」解耦。

CREATE TABLE IF NOT EXISTS java_folders (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    parent_id TEXT NULL REFERENCES java_folders(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_java_folders_project
    ON java_folders(project_id, sort_order, created_at);

CREATE TABLE IF NOT EXISTS java_methods (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    folder_id TEXT NULL REFERENCES java_folders(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    sort_order INTEGER NOT NULL DEFAULT 0,
    class_name TEXT NOT NULL,
    method_id TEXT NOT NULL,
    method_name TEXT NOT NULL,
    method_signature TEXT NOT NULL DEFAULT '',
    return_type TEXT NOT NULL DEFAULT 'void',
    return_generic TEXT NOT NULL DEFAULT '',
    static_method INTEGER NOT NULL DEFAULT 0,
    params_schema_json TEXT NOT NULL DEFAULT '[]',
    param_types_json TEXT NOT NULL DEFAULT '[]',
    instance_kind TEXT NOT NULL DEFAULT 'auto',
    bean_name TEXT,
    default_args_json TEXT NOT NULL DEFAULT '[]',
    timeout_ms INTEGER,
    target_mode TEXT NOT NULL DEFAULT 'attach',
    target_hint TEXT NOT NULL DEFAULT '',
    last_run_status TEXT,
    last_run_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_java_methods_project
    ON java_methods(project_id, folder_id, sort_order, created_at);

ALTER TABLE java_invocations ADD COLUMN saved_method_id TEXT;

CREATE INDEX IF NOT EXISTS idx_java_invocations_saved_method
    ON java_invocations(saved_method_id, created_at DESC);
