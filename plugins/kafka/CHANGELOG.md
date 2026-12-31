# Changelog

## 0.1.3

- 统一下拉选择组件，全部原生 select 替换为与 XXL-JOB 工作台一致的自定义下拉样式；
- 修复 Topic 消费者查询：调整查询预算与 Group 保留逻辑，保留有活跃成员分配的 Consumer Group 并展示失败原因。

## 0.1.1

- Topic 详情新增「消费者」：列出在此 Topic 上有成员分配或已提交 Offset 的 Consumer Groups，展示状态、成员分配、Committed Offset、LEO、Lag；
- Topic 详情新增「消息查询」：支持按 Partition + Offset 精确定位、读取最新 / 最早消息，并按业务 messageId 在 Key / Header / Value 中做有上限的子串匹配；
- 选中消息后展示各 Consumer Group 的 committed offset 与该消息 Offset 的关系（已提交覆盖 / 提交位点等于该消息 / 提交位点落后 / 无法判断），并明确 Kafka 不保存逐条消息业务处理结果；
- 新增 Sidecar 操作 `topic_consumers`、`topic_message_search`、`message_consumers`，真实 Kafka 测试覆盖 Topic 消费者、messageId 过滤、精确位点查询与消息消费状态推断。

## 0.1.0

首个独立发布版本（Task 0–9）：

- Kafka 多集群连接配置、测试连接、真实连接与断开；支持 PLAINTEXT / SSL / SASL_PLAINTEXT / SASL_SSL 与 PLAIN / SCRAM-SHA-256 / SCRAM-SHA-512；
- 真实 Topic 管理：列表、详情、创建、配置修改、增加 Partition、删除（确认门禁）；
- 真实消息生产：JSON / Text / Raw、Headers、Partition、发送确认、超时与模板；
- 真实调试消费：手动 Assign、Earliest / Latest / Offset / 时间范围定位、暂停 / 继续 / 停止、批量事件、最大条数 / 最大时长；
- Consumer Group 只读观察：列表、成员、分配、Offset、LEO、Lag；
- 工作台 UI、多 Topic 标签、全局确认弹窗、深浅主题、快捷键与窄屏适配；
- 稳定性与发布：断连自动重连继续消费、Consumer 退出路径显式释放、重复升级 / 回滚修复、卸载清理回滚备份、三平台 CI 与独立签名发布工作流。
