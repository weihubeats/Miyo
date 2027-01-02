# Kafka 工作台

> 使用 Kafka 插件调试集群、Topic、消息生产消费与 Consumer Group。

## Kafka 插件能力、安全与安装

- 插件 `com.miyo.kafka` 为独立发布的 `ui-sidecar` 插件，自带 `rdkafka` Sidecar；可在插件市场远程安装，或从插件中心 / 对应插件 Release 下载平台包本地安装。版本、最低 Miyo 版本与支持平台以插件中心实时展示为准。
- 能力：多集群连接配置（PLAINTEXT / SSL / SASL_PLAINTEXT / SASL_SSL、PLAIN / SCRAM-SHA-256/512）、Topic 管理与配置、消息生产（JSON / Text / Raw、Headers、模板、连续发送）、独立调试消费（Earliest / Latest / Offset / 时间范围、暂停继续、跨 Tab 保持运行、虚拟滚动）、Consumer Group 只读观察（成员、Offset、LEO、Lag）、Topic 消费者与消息检索（业务 messageId / Partition+Offset 与消费进度推断）、Brokers 视图。
- 安全：密码与客户端私钥 AES-256-GCM 加密；调试消费使用独立 Group 且不提交 Offset，不影响业务消费组。
- 完整安装、配置与排错见 [plugins/kafka/README.md](../../plugins/kafka/README.md) 及 `plugins/kafka/docs/`。

---

## 相关功能和下一步

[插件管理](plugin-management.md) · [Kafka 插件文档](https://github.com/weihubeats/Miyo/blob/main/plugins/kafka/README.md)
