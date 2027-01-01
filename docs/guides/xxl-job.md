# XXL-JOB 工作台

> 使用 XXL-JOB 插件管理 Admin 实例、任务、GLUE、Cron 与日志。

## XXL-JOB 插件能力与安装

- 插件 `com.miyo.xxl-job` 为独立发布的 `ui-sidecar` 插件，所有业务数据来自 XXL-JOB Admin HTTP API，不直连数据库。版本、最低 Miyo 版本与支持平台以插件中心实时展示为准。
- 能力：多 Admin 实例管理（密码 AES-256-GCM 加密）、登录会话适配（旧版 `/login` 与 3.2+ xxl-sso 自动回退）、调度总览、任务管理与手动触发、GLUE 开发工作台（源码编辑 / 差异预览 / 历史版本与回滚）、Cron 调试（Quartz 校验、模板、时区与 DST）、执行器管理、调度 / 执行日志与失败重跑 / 终止。
- 发布与安装：插件中心 / 对应插件 Release 提供四平台 `.miyo` 与 `SHA256SUMS.txt`，也可在插件市场远程安装。
- 完整安装、配置、安全与排错见 [plugins/xxl-job/README.md](../../plugins/xxl-job/README.md)。

---

## 相关功能和下一步

[插件管理](plugin-management.md) · [XXL-JOB 插件文档](https://github.com/weihubeats/Miyo/blob/main/plugins/xxl-job/README.md)
