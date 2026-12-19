-- 0044：卸载「保留插件数据」时保存 plugin_data KV 的暂存区。
--
-- plugin_data 通过 FK 级联随 plugins 行删除，但卸载弹窗承诺保留配置。
-- 卸载 keepData=true 时把该插件的 KV 复制到这里，重新安装同一插件时还原；
-- keepData=false 时删除归档。归档不设 FK，插件行删除后仍需保留。

CREATE TABLE IF NOT EXISTS plugin_data_archive (
    plugin_id   TEXT NOT NULL,
    key         TEXT NOT NULL,
    value_json  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    archived_at TEXT NOT NULL,
    PRIMARY KEY (plugin_id, key)
);

CREATE INDEX IF NOT EXISTS idx_plugin_data_archive_plugin
    ON plugin_data_archive (plugin_id);
