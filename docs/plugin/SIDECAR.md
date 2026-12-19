# Sidecar Runtime 设计

> 实现：`crates/miyo-sidecar`（Supervisor / protocol / limits）
> + `crates/miyo-tauri/src/commands/sidecar.rs`（门禁编排）。
> 参考实现与测试目标：`crates/miyo-sidecar/src/bin/echo-sidecar.rs`（真实进程）。

## 定位

- **常驻型**插件 sidecar（UI+Sidecar 插件的后端进程）；
- 短命令型 sidecar（如 Java attach launcher）**不经过**本模块——一次性进程
  设计（spawn → 单命令 → 退出）已由 miyo-java-attach 承担。

## 协议（sidecar.protocol = 1）

stdio 传输：**4 字节小端长度前缀 + UTF-8 JSON 帧**，单帧上限 8 MiB。

| 方向 | 帧 | 说明 |
|---|---|---|
| 宿主 → sidecar | `hello` | 握手：一次性会话 token + 协议版本（**stdin 下发，不经 argv**） |
| sidecar → 宿主 | `hello_ack` | token **回显**（不匹配即断链）+ 协议版本 + sidecar_version |
| 宿主 → sidecar | `ping` | 心跳 |
| sidecar → 宿主 | `pong` | 心跳应答 |
| 宿主 → sidecar | `req` | 请求（id 关联 / method / params） |
| sidecar → 宿主 | `res` | 响应（ok / result / error{code,message}） |
| sidecar → 宿主 | `evt` | 事件推送 |
| sidecar → 宿主 | `log` | 日志（level / message → 宿主 plugin_logs） |

## Supervisor 职责与参数

| 能力 | 实现 | 参数 |
|---|---|---|
| 握手鉴权 | token stdin 下发 + 回显校验 + 协议一致 | 握手超时 15s |
| 心跳 | 周期 ping；距最后 pong 超限判死 | 10s / 30s |
| 崩溃恢复 | on-crash 指数退避重启（换代续监） | 1s→2s→4s→8s→16s |
| 防启动循环 | 1 小时窗口重启计数超限 → 放弃 + error 日志 | 5 次/小时 |
| 实例限额 | 总量 / 单插件幂等替换（旧实例先停） | 总 8 / 插件 1 |
| 请求转发 | id 关联 oneshot + 超时清理 | 30s |
| 日志采集 | log 帧 + stderr 行 → plugin_logs | 消息截断 2000 |
| 退出清理 | 进程组 kill + kill_on_drop + waitpid 回收 | ExitRequested 钩子 |
| 防僵尸 | wait 任务归数 + terminate 全挂起请求清空 | – |

## 进程安全（manifest.sidecar → spawn）

- **token 不经 argv**：`ps` 不可见（Java Attach 收口经验复用）；
- **最小环境变量**：env_clear + 白名单（PATH / HOME / TMPDIR / LANG / SYSTEMROOT）；
- IPC 仅 stdio（无网络端口、无命名管道）；
- 可执行文件必须在包内且过 files 清单校验；unix 安装 / 启动前兜底 chmod +x。

## 隔离等级矩阵（诚实边界）

> **启动子进程 ≠ 安全沙箱。** 下表如实标注每平台实际能力。

| 平台 | 实现 | 明确不提供 |
|---|---|---|
| Linux | setsid 进程组 + `RLIMIT_AS` 内存硬限 + `RLIMIT_NOFILE`(256) + 最小 env | seccomp / cgroup v2（需特权）；Landlock 收口为路线图 |
| macOS | setsid + `RLIMIT_NOFILE` + 最小 env。**内存硬限不可用**：Darwin 未实现 `setrlimit(RLIMIT_AS)`（恒 EINVAL，实测） | seatbelt profile（sandbox-exec 已废弃） |
| Windows | Job Object：KILL_ON_JOB_CLOSE + 进程内存上限 + TerminateJobObject | AppContainer |

结论：本模块提供**进程级隔离 + 资源限额 + 最小权限环境**；不可信代码的
强隔离仍需 OS 级机制（各平台沙箱），在文档与 UI 中不夸大。

## 命令面（后端强制）

| 命令 | 权限 |
|---|---|
| plugin_sidecar_start | runtime.process.start |
| plugin_sidecar_stop | runtime.process.stop |
| plugin_sidecar_request | runtime.process.start（方法名白名单字符校验） |
| plugin_sidecar_status | 宿主视图（不经 SDK 暴露） |

SDK 侧：`ctx.commands.invoke('plugin_sidecar_start')` → RPC host → 后端门禁
（granted 快照逐调用查）→ Supervisor。

启动前 `build_spec` 校验 `manifest.sidecar.protocol` 与宿主协议一致，不一致返回校验错误，不拉起进程。

## 长任务与事件模型

`req` 适合短 RPC；长任务（Kafka 消费等）必须是「启动 → 立即返回 task_id → 事件推进 → 独立取消」：

1. `consume_start`（或等价方法）启动后台任务后立即返回 `task_id`，不在请求里等待结束；
2. 进度 / 批次 / 终止通过 sidecar `evt` 帧推送（如 `task.started` / `consume.batch` / `task.cancelled`）；
3. `consume_stop` / `task_cancel` 是独立短 RPC，协作式通知任务退出并等待回收，超时强制 abort；
4. 断连（`disconnect`）按连接取消名下任务；宿主停止 / 停用 / 卸载进程时终止进程组，所有连接与任务随之释放。

Kafka Sidecar 将业务错误放在 `res.ok=true` 的 `res.result` 信封中（`success:false, error:{code,message,retryable}`），
避免 Supervisor 把协议错误码压平成文本；`res.ok=false` 只用于传输 / 协议级异常。

## 生命周期与业务事件转发

Supervisor 额外维护两个广播通道（`subscribe_lifecycle` / `subscribe_events`），Tauri 装配后经
`spawn_host_event_forwarder` 转发到 WebView：

| Tauri 事件 | 载荷 | 用途 |
|---|---|---|
| `miyo:sidecar-lifecycle` | `started / stopped / crashed / restarting / restart_failed / restart_blocked / abandoned` | 前端展示进程状态、重启退避与放弃恢复错误 |
| `miyo:plugin-sidecar-event` | `{ plugin_id, event, payload }` | 转发 sidecar `evt` 业务事件到插件事件总线 |

前端 `PluginManager` 监听这两个事件，维护 `sidecarStates` 并在插件 iframe 宿主页 / 管理中心展示；
同时把业务事件路由到 `${pluginId}:sidecar.event`，插件通过 SDK `events.subscribe('sidecar.event')` 订阅。
主动停止的 `Stopped` 事件带 pid；`started` 换代后旧进程迟到的 `stopped/crashed` 会被前端按 pid 丢弃，
不会覆盖新进程状态。

`ui-sidecar` 激活顺序：先 `plugin_sidecar_start`，成功后再注册导航与 iframe；失败则进入 `error` 并回收半激活资源。
停用 / 卸载时前端先调用 `plugin_sidecar_stop`，后端停用 / 卸载命令再次兜底停止，重启门禁阻止已停用插件被崩溃重启复活。
