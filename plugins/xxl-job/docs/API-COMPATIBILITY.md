# XXL-JOB Admin 接口兼容性设计

> 依据：官方仓库 `xuxueli/xxl-job` 检出 tag `2.3.1`、`2.4.2`、`2.5.0`、`3.0.0`、`3.1.0`、`3.2.0`、`3.3.0`、`3.4.2`、`3.5.0` 与 `main`（3.5.1-SNAPSHOT）逐文件核对。
> 本文只列源码中真实存在的 Controller 接口；任何未在源码中确认的「版本号探测接口」「版本端点」均不假设存在。

---

## 1. 版本族划分

| 版本族 | 代表版本（已核对） | 认证 | 任务/执行器写路径 | 分页/信封 | 任务名字段 |
|---|---|---|---|---|---|
| `legacy` | 2.3.1 / 2.4.2 / 2.5.0 / 3.0.0 / 3.1.0 | `POST /login` → Cookie `XXL_JOB_LOGIN_IDENTITY` | `/jobinfo/add`、`/jobinfo/remove`；`/jobgroup/save`、`/jobgroup/remove` | `start/length` + 裸 `Map{recordsTotal,recordsFiltered,data}`；单对象接口 `ReturnT{code,msg,content}` | `jobDesc` |
| `sso-legacy-api`（混合态） | 3.2.0 | `POST /auth/doLogin` → Cookie `xxl_job_login_token` | 仍为 `add/remove`、`save/remove` | 仍为旧 `Map` + `start/length`；返回 `ReturnT` | `jobDesc` |
| `sso-v33` | 3.3.0 / 3.4.2 | `POST /auth/doLogin` → Cookie `xxl_job_login_token` | `/jobinfo/insert|delete`；`/jobgroup/insert|delete` | `offset/pagesize` + `Response{code,msg,data: PageModel{data,total}}` | `jobDesc` |
| `sso-v35` | 3.5.0 / main（3.5.1-SNAPSHOT） | 同上 | 同 `sso-v33` | 同 `sso-v33`（日志 DTO 化） | **`name`**（`XxlJobInfo.jobDesc` 已更名） |

> 注意：`3.2.0` 不能归入 `sso-v33`，也不能归入 `legacy`：它只切换了认证，管理 API 仍是旧的。插件不能仅根据一个端点的成功/失败推论其余接口形态，必须做能力探测（见 §5）。

---

## 2. 认证接口

| 版本族 | 登录 | 登出 | 登录请求参数 | Cookie 名 | 成功判定 |
|---|---|---|---|---|---|
| legacy | `POST /login` | `POST /logout` | `userName, password, ifRemember`（`ifRemember=on` 表示记住） | `XXL_JOB_LOGIN_IDENTITY` | 响应 `ReturnT.code == 200`；`Set-Cookie` 出现；随后 `GET /jobinfo/pageList` 等能拿到 JSON |
| sso（3.2+） | `POST /auth/doLogin` | `POST /auth/logout` | `userName, password, ifRemember` | `xxl_job_login_token`（`application.properties`: `xxl-sso.token.key=xxl_job_login_token`，默认 7 天 `token.timeout=604800000`） | 响应 `code` 成功；`Set-Cookie` 出现；受保护接口返回 JSON |

补充事实：

- legacy 登录失败：`ReturnT{code:500,msg:"账号或密码错误"（i18n）}`，HTTP 200；密码校验在服务端（2.4.2 用 MD5，3.3+ 用 SHA-256），插件不做客户端哈希，不保存密码哈希。
- legacy 登录成功 `Set-Cookie` 内容为 `XxlJobUser` JSON 的十六进制串（服务端校验数据库用户），按敏感数据对待。
- sso 登录页为 `GET /auth/login`（HTML）；`GET /toLogin` 只存在于 legacy 版本。
- 未登录的受保护请求：
  - legacy：`PermissionInterceptor.preHandle` 设置 HTTP 302 且 `Location: {contextPath}/toLogin`；
  - sso：由 xxl-sso 拦截器处理，可能重定向到 `/auth/login`、返回 401/403，或返回 xxl-sso 的 JSON 失败；不保证单一行为。
- 管理员权限：
  - legacy：`PermissionInterceptor` 的 `@PermissionLimit(adminuser=true)`（`/jobgroup`、`/user`）；
  - sso：`@XxlSso(role = Consts.ADMIN_ROLE)`（`/jobgroup`、`/user` 等）。

---

## 3. 管理接口映射总表

「规范化操作」是插件 Sidecar 对外暴露的操作名（详见 `ARCHITECTURE.md` §4.3）；表中列出它实际调用的 Admin 接口。

| 规范化操作 | legacy / sso-legacy-api | sso-v33 / sso-v35 | 备注 |
|---|---|---|---|
| `overview.get` | `GET/POST /jobgroup/pageList`、`/jobinfo/pageList`、`/joblog/pageList` | 同左 | 聚合失败时降级；不调用 `/chartInfo`（响应结构版本间不一致），避免虚构图表数据 |
| `jobs.list` | `/jobinfo/pageList` | `/jobinfo/pageList` | 参数与响应解包见 §4 |
| `groups.list` | `/jobgroup/pageList` | `/jobgroup/pageList` | legacy/sso-v33 要求管理员角色，普通用户被拒绝时返回 `PERMISSION_DENIED` |
| `logs.list` | `/joblog/pageList` | `/joblog/pageList`（3.3/3.4 要求 `jobId >= 1`；3.5 放宽） | `filterTime` 由插件组装为 `yyyy-MM-dd HH:mm:ss - yyyy-MM-dd HH:mm:ss` |
| `log.tail` | `/joblog/logDetailCat`（`logId, fromLineNum`） | 同左 | 日志内容由 Admin 联系执行器获取；可能因执行器离线失败 |
| `glue.get` | 从 `/jobinfo/pageList` 结果中取 `glueType/glueSource/glueRemark/glueUpdatetime` | 同左 | 没有单独的 JSON 读取接口；若列表未返回源码，目录标注「该 Admin 不提供 GLUE 源码」 |
| `cron.next` | `/jobinfo/nextTriggerTime`（`scheduleType, scheduleConf`） | 同左 | 返回未来 5 个时间字符串（`yyyy-MM-dd HH:mm:ss`） |
| （未来写操作）任务新增 | `/jobinfo/add` | `/jobinfo/insert` | 首版不实现；映射保留供后续阶段 |
| （未来）任务修改 | `/jobinfo/update` | `/jobinfo/update` | 同上 |
| （未来）任务删除 | `/jobinfo/remove`（`id`） | `/jobinfo/delete`（`ids[]`，单个） | 同上；`ids[]` 是数组参数 |
| （未来）启停 | `/jobinfo/start|stop`（`id`） | `/jobinfo/start|stop`（`ids[]`） | 同上 |
| （未来）手动触发 | `/jobinfo/trigger`（`id, executorParam, addressList`） | 同左 | 首版明确不实现（会真实调度任务） |
| （未来）执行器新增 | `/jobgroup/save` | `/jobgroup/insert` | 首版不实现 |
| （未来）执行器删除 | `/jobgroup/remove`（`id`） | `/jobgroup/delete`（`ids[]`） | 首版不实现 |
| （未来）日志 kill / clear | `/joblog/logKill`（`id`）/ `/joblog/clearLog`（`jobGroup,jobId,type`） | 同左 | 首版不实现 |
| （未来）GLUE 保存 | `/jobcode/save`（`id, glueSource, glueRemark`） | 同左 | 首版不实现 |

### 3.1 明确不使用的接口

| 接口 | 原因 |
|---|---|
| `POST /api/{uri}`（`JobApiController` / `OpenApiController`） | 面向执行器注册/回调与 OpenAPI 管理，使用 `appname + XXL-JOB-ACCESS-TOKEN` 而非管理员 Cookie；token 属于执行器配置，不应让工台持有。3.5 新增的 `addJob/updateJob/...` 同样不用于本插件。 |
| `/chartInfo` | 首页图表接口，响应字段随版本变化，且不是本工作台的必要数据；总览用可验证的列表接口聚合。 |
| `/jobinfo`、`/jobgroup`、`/joblog`、`/jobcode` 的 HTML 页面 | 返回模板页面而非 JSON；插件不解析 HTML。 |
| `/user/*` | 用户管理属管理员写操作，首版不涉及。 |
| `/dashboard`、`/help`、`/errorpage` | HTML 页面。 |

---

## 4. 分接口详细契约

### 4.1 `/jobinfo/pageList`

**旧族（legacy / sso-legacy-api）**

- 方法：GET 或 POST 均可（Controller 未限定方法）。
- 参数：
  - `start`（默认 0）、`length`（默认 10）
  - `jobGroup`（int，必填；一般填 `-1` 表示全部）
  - `triggerStatus`（int，必填；一般填 `-1` 表示全部）
  - `jobDesc`（string）、`executorHandler`（string）、`author`（string，均必填但可为空串）
- 响应：裸 JSON 对象
  ```json
  { "recordsTotal": 12, "recordsFiltered": 12, "data": [ { "id": 1, "jobGroup": 1, "jobDesc": "...", "triggerStatus": 1, ... } ] }
  ```
- 注意：没有 `Response` 外层；`recordsFiltered` 与 `recordsTotal` 相同。

**sso-v33 / sso-v35**

- 参数：
  - `offset`（默认 0）、`pagesize`（默认 10）
  - `jobGroup`、`triggerStatus`
  - `jobDesc`（3.3/3.4）或 `name`（3.5+）、`executorHandler`、`author`
- 响应：
  ```json
  { "code": 200, "msg": null, "data": { "total": 12, "data": [ { "id": 1, "jobGroup": 1, "jobDesc": "…", ... } ] } }
  ```
  （3.5+ 对象字段为 `name` 而不是 `jobDesc`；`PageModel` 来自 `com.xxl.tool.response.PageModel`。）
- 3.5+ 的列表字段：`XxlJobInfo` 含 `glueSource/glueRemark/glueUpdatetime`；插件列表默认剥离 `glueSource`，只在 `glue.get` 或详情需要时保留。
- 权限：请求会执行 jobGroup 权限校验，无权限时抛错 / 返回失败信封；普通用户只能查有权限的 jobGroup。

### 4.2 `/jobgroup/pageList`

- 旧族参数：`start, length, appname, title`；响应裸 `Map{recordsTotal, recordsFiltered, data}`。
- 新版参数：`offset, pagesize, appname, title`；响应 `Response<PageModel<XxlJobGroup>>`。
- 权限：legacy 要求 `adminuser=true`；sso 要求 `ADMIN_ROLE`。
- `XxlJobGroup` 字段：`id, appname, title, addressType(0=自动注册,1=手动录入), addressList, updateTime, registryList(系统注册的地址列表)`（`registryList` 在部分版本由服务端填充，缺失时按空数组处理）。

### 4.3 `/joblog/pageList`

- 旧族参数：`start, length, jobGroup, jobId, logStatus, filterTime`（全部是表单字段，`filterTime` 可空）。
- 新版参数：`offset, pagesize, jobGroup, jobId, logStatus, filterTime`。
- 3.3.0–3.4.2：`jobId < 1` 直接返回失败（i18n 文案「请选择任务」）；**插件在 `sso-v33` 上要求用户先选择任务再查日志**，或者按任务逐个查询后在 UI 聚合（不推荐首版做全量聚合）。
- 3.5.0+：移除了该限制，可 `jobId=0` 查询该执行器全部日志（仍按 jobGroup 做权限校验）。
- 响应：
  - 旧族：`Map{recordsTotal, recordsFiltered, data:[XxlJobLog]}`；
  - 新版：`Response{code,msg,data: PageModel{data:[XxlJobLogDTO], total}}`。
- `XxlJobLog` 字段（2.4.2 源码）：`id, jobGroup, jobId, executorAddress, executorHandler, executorParam, executorShardingParam, executorFailRetryCount, triggerTime, triggerCode, triggerMsg, handleTime, handleCode, handleMsg, alarmStatus`。新版 DTO 可能包含相同语义字段，解析使用宽容字段集合。
- `filterTime` 格式由源码分割 `" - "` 后 `DateUtil.parseDateTime`，即 `yyyy-MM-dd HH:mm:ss - yyyy-MM-dd HH:mm:ss`。

### 4.4 `/joblog/logDetailCat`

- 参数：`logId`（long）、`fromLineNum`（int）。
- 响应（旧族 `ReturnT<LogResult>`，新版 `Response<LogData>`）：
  - 成功数据结构包含 `fromLineNum`、`toLineNum`、`logContent`、`isEnd`（旧版字段名以 `LogResult` 为准；新版为 `LogData`，服务端同样设置 `end`）等。
  - 日志内容由 Admin 做 HTML 转义；前端以文本展示。
- 失败：`ReturnT`/`Response` 失败码，或 Admin 无法联系执行器。插件返回 `ADMIN_HTTP_ERROR` / `NOT_FOUND` 等，不伪造日志。
- 增量语义：前端用上一次的 `toLineNum` 作为新的 `fromLineNum`；达到 `isEnd` 停止；首版不做自动长轮询，只提供手动刷新。

### 4.5 `/jobinfo/nextTriggerTime`

- 参数：`scheduleType`（`NONE|CRON|FIX_RATE`）、`scheduleConf`。
- 响应：`ReturnT<List<String>>`（旧族）或 `Response<List<String>>`（新版），成功时包含未来最多 5 个 `yyyy-MM-dd HH:mm:ss` 字符串。
- 异常时返回失败码与错误信息（如 Cron 非法、scheduleType 非法）。
- 时间使用 Admin 服务器时区（Java 默认时区）；UI 应注明「Admin 计算，时区以 Admin 服务器为准」。

### 4.6 `/jobcode/save`

- 只对 GLUE 类型任务有效（非 GLUE 任务页面会报错）；参数 `id`（int）、`glueSource`（string）、`glueRemark`（string，4–100 字符）；成功写入任务和旧代码备份（保留 30 条）。
- 首版不调用；未来若开放，保存前需二次确认并回读校验。

### 4.7 `/jobgroup/loadById`

- 参数 `id`；旧族要求管理员；3.4.2 起注释掉了管理员限制（普通用户可读注册节点）。响应 `ReturnT<XxlJobGroup>` / `Response<XxlJobGroup>`。

---

## 5. 能力探测与适配算法

### 5.1 登录探测（`auth=auto`）

```
1. 尝试 SSO 登录：POST {base}/auth/doLogin (userName,password,ifRemember=off)
   - 如果 HTTP 404/405 或返回 HTML 登录页，则视为不支持 SSO → 尝试 legacy；
   - 如果返回 JSON code==200 且 Set-Cookie 含 xxl_job_login_token → 记录 sso；
   - 记录响应码/类型，失败信息脱敏。
2. 否则尝试 legacy 登录：POST {base}/login (userName,password,ifRemember=off)
   - JSON code==200 且 Set-Cookie 含 XXL_JOB_LOGIN_IDENTITY → legacy；
3. 两种方式都用响应体判定「业务失败」与「路径不存在」；不要以 200 单一条件判断成功。
4. 登录成功后立刻探针一次只读接口（/jobinfo/pageList），以返回结构决定 API 适配器：
   - JSON 顶层有 recordsTotal/data → legacy_api（3.2 的混合态也命中）；
   - JSON 有 code/msg/data 且 data 有 total/data → sso_api；
   - 若请求参数被拒（如 400/绑定错误），换另一组参数（offset/pagesize + jobDesc/name）重试。
```

### 5.2 字段探测

| 探测项 | legacy / 3.2 | 3.3–3.4 | 3.5+ |
|---|---|---|---|
| 任务名 | `jobDesc` | `jobDesc` | `name` |
| 分页参数 | `start,length` | `offset,pagesize` | `offset,pagesize` |
| 列表信封 | 裸 Map | `Response<PageModel>` | `Response<PageModel>` |
| 任务删除 | `remove{id}` | `delete{ids[]}` | `delete{ids[]}` |
| 认证 | `/login` / `/auth/doLogin` | `/auth/doLogin` | `/auth/doLogin` |

- 适配器结果保存在该实例的内存会话中；持久化的 `detected_variant` 只是加速提示，**新登录时重新探测**。
- 如果探测结果不匹配任何已知组合（例如自定义改造的管理端），返回 `API_INCOMPATIBLE`，界面展示「该 Admin 版本/定制接口不受支持」，仍可保留实例配置与登录能力，但数据区不显示假数据。

### 5.3 降级矩阵

| 情况 | 行为 |
|---|---|
| SSO 登录返回 404（老版本） | 回退 legacy 登录 |
| legacy 登录返回 404（新版本） | 回退 SSO 登录 |
| 登录成功但 `/jobinfo/pageList` 返回 HTML（建议登录） | 视为 `SESSION_EXPIRED`，清理内存 Cookie |
| `/jobgroup/pageList` 返回权限错误（普通用户） | 仅执行器页显示 `PERMISSION_DENIED`；其余页面正常 |
| `/joblog/pageList` 在 3.3/3.4 因 `jobId=0` 返回失败 | UI 引导先选任务；不批量循环拉取全库（防止放大请求） |
| `/joblog/logDetailCat` 失败（执行器离线） | 显示错误 + `logId`，不重试无限次 |
| `/jobinfo/nextTriggerTime` 不可用 | Cron 调试显示 Admin 错误；本地仅做语法提示并明确标注「非 Admin 计算」 |
| 响应体超过 2 MiB | 返回 `API_INCOMPATIBLE`（“响应过大，请缩小筛选范围”）并记录脱敏指标 |

---

## 6. 错误码映射

Admin 侧可能与插件错误码对应关系（最终统一成 `ARCHITECTURE.md` 定义的信封错误码）：

| Admin 现象 | 插件错误码 |
|---|---|
| HTTP 302/303 Location 到 `/toLogin` 或 `/auth/login` | `SESSION_EXPIRED`（并清空该实例内存 Cookie） |
| HTTP 401/403，或 sso 返回未登录 | `SESSION_EXPIRED` / `PERMISSION_DENIED`（按是否有会话区分） |
| 登录 JSON 业务失败（密码错误） | `AUTH_FAILED` |
| 业务 JSON `code != 200` 且消息含权限/角色提示 | `PERMISSION_DENIED` |
| 任务 / 日志 / 执行器 ID 不存在 | `NOT_FOUND` |
| 连接被拒绝 / DNS 解析失败 / TLS 证书错误 | `ADMIN_UNREACHABLE` |
| 连接或读超时 | `ADMIN_TIMEOUT` |
| 接口 404 / 字段缺失 / 非 JSON | `API_INCOMPATIBLE`（若探测阶段可回退则回退） |
| 响应过大 | `API_INCOMPATIBLE` |
| 写操作方法被调用（首版） | `NOT_IMPLEMENTED` |

> 所有错误信息的生成都经过脱敏：绝不把密码、Cookie、Set-Cookie 原文、Authorization 放入 `message` 或 `details`。

---

## 7. 版本兼容测试矩阵（设计）

| 版本 | 认证 | jobs.list | groups.list | logs.list | log.tail | glue.get | cron.next |
|---|---|---|---|---|---|---|---|
| 2.3.1 / 2.4.2 / 2.5.0 | legacy | 必须通过 | 管理员 | 必须通过 | 可（取决于执行器） | 可 | 可 |
| 3.0.0 / 3.1.0 | legacy | 必须通过 | 管理员 | 必须通过 | 可 | 可 | 可 |
| 3.2.0 | sso | 必须通过 | 管理员（role） | 必须通过 | 可 | 可 | 可 |
| 3.3.0 / 3.4.2 | sso | 必须通过 | 管理员（role） | `jobId>=1` | 可 | 可 | 可 |
| 3.5.0 / main | sso | 必须通过（name） | 管理员（role） | 可 `jobId=0` | 可 | 可 | 可 |

真实实例矩阵测试建议用官方 Docker 镜像或本地起 Admin（见 `IMPLEMENTATION-PLAN.md` 的测试计划）逐版本验收；无法覆盖的版本用录制的响应固件做契约测试，并在 UI/文档中如实标注支持范围。

---

## 8. API 适配层实现（插件 0.3.0）

### 8.1 代码结构

- `plugins/xxl-job/sidecar/src/api/profile.rs`：`ApiProfile` / `VersionDetector`
- `plugins/xxl-job/sidecar/src/api/parse.rs`：统一响应包装解析（ReturnT / Response / PageModel / 旧分页裸 Map）
- `plugins/xxl-job/sidecar/src/api/job.rs`：`JobApi`
- `plugins/xxl-job/sidecar/src/api/executor.rs`：`ExecutorApi`
- `plugins/xxl-job/sidecar/src/api/log.rs`：`LogApi`
- `plugins/xxl-job/sidecar/src/api/glue.rs`：`GlueApi`
- `plugins/xxl-job/sidecar/src/api/mod.rs`：`XxlJobAdminClient` 与参数 / 表单 / 分页辅助函数

`XxlJobAdminClient` 持有已登录的 `HttpSession`（内存 Cookie Jar）与 `ApiProfile`，登录后由 `InstanceManager::client_for` 提供。所有 API 方法都通过同一个 HTTP Client（rustls、默认证书校验、不跟随重定向）。

### 8.2 API Profile 与版本探测

`ApiProfile` 字段：

| 字段 | 取值 | 说明 |
|---|---|---|
| `family` | `Legacy` / `V33` / `V35` | `Legacy` 覆盖 2.3.x–3.2.x（含 3.2 的 SSO 认证 + 旧 API 混合态） |
| `pagination` | `start/length` / `offset/pagesize` | 分页参数 |
| `job_name_field` | `jobDesc` / `name` | 任务名查询 / 提交字段 |
| `job_write_style` | `add+remove` / `insert+delete` | 任务增删路径 |
| `executor_write_style` | `save+remove` / `insert+delete` | 执行器增删路径 |
| `executor_title_field` | `title` / `name` | 执行器名称字段（3.5+ 为 `name`） |

探测顺序（不依赖版本号字符串）：

1. `GET /jobinfo/pageList?offset=0&pagesize=1&...&jobDesc=`：
   - 返回裸 `Map{recordsTotal,...}` → `Legacy`
   - 返回 `Response<PageModel>` 且首条有 `name` 无 `jobDesc` → `V35`
   - 返回 `Response<PageModel>` → 继续探测 `name` 参数
2. `GET /jobinfo/pageList?offset=0&pagesize=1&...&name=`：
   - 返回 `Response<PageModel>` → `V35`（3.5+ 缺少 `name` 会返回 400）
3. `GET /jobinfo/pageList?start=0&length=1&...&jobDesc=`：
   - 返回裸 Map → `Legacy`
4. 探测都失败时：若实例配置了**显式版本**（2.3/2.4/2.5/3.0/3.1/3.2/3.3/3.4/3.5）则使用对应 Profile；`auto` 返回 `API_INCOMPATIBLE`，不猜测、不静默模拟。

`SessionExpired` 与网络错误不会触发降级，而是原样上报。

### 8.3 规范化能力与 Admin 接口映射

| Sidecar 方法 | 适配层方法 | Legacy / 3.2 | V33（3.3/3.4） | V35（3.5+） |
|---|---|---|---|---|
| `job.list` | `JobApi::page_list` | `/jobinfo/pageList`（start/length + jobDesc） | `/jobinfo/pageList`（offset/pagesize + jobDesc） | `/jobinfo/pageList`（offset/pagesize + name） |
| `job.get` | `JobApi::get` | 分页扫描查找（官方无单任务 JSON 接口） | 同左 | 同左 |
| `job.insert` | `JobApi::insert` | `/jobinfo/add` | `/jobinfo/insert` | `/jobinfo/insert` |
| `job.update` | `JobApi::update` | `/jobinfo/update` | 同左 | 同左 |
| `job.delete` | `JobApi::delete` | `/jobinfo/remove`（`id`） | `/jobinfo/delete`（`ids[]`） | `/jobinfo/delete`（`ids[]`） |
| `job.start` / `job.stop` | `JobApi::start/stop` | `/jobinfo/start|stop`（`id`） | 同路径（`ids[]`） | 同路径（`ids[]`） |
| `job.trigger` | `JobApi::trigger` | `/jobinfo/trigger`（`id,executorParam,addressList`） | 同左 | 同左 |
| `job.next_trigger_time` | `JobApi::next_trigger_time` | `/jobinfo/nextTriggerTime` | 同左 | 同左 |
| `executor.meta` | `ExecutorApi::meta` | 返回 Profile 能力（标题字段、AppName 可编辑性、accessToken 支持） | 同左 | 同左 |
| `executor.list` | `ExecutorApi::page_list` | `/jobgroup/pageList`（`title` 参数） | 同左（新分页 + `title`） | 同左（`name` 参数） |
| `executor.load` | `ExecutorApi::load` | `/jobgroup/loadById` | 同左 | 同左 |
| `executor.registry` | `ExecutorApi::registry_nodes` | `/jobgroup/loadById` → `registryList` / `configured_addresses` | 同左 | 同左 |
| `executor.insert` | `ExecutorApi::insert` | `/jobgroup/save` | `/jobgroup/insert` | `/jobgroup/insert` |
| `executor.update` | `ExecutorApi::update` | `/jobgroup/update` | 同左 | 同左 |
| `executor.delete` | `ExecutorApi::delete` | `/jobgroup/remove`（`id`） | `/jobgroup/delete`（`ids[]`） | `/jobgroup/delete`（`ids[]`） |
| `log.list` | `LogApi::page_list` / `page_list_by_trigger` | `/joblog/pageList` | 同左（`jobId>=1` 必须；`trigger_code` 不可服务端过滤） | 同左（允许 `jobId=0`） |
| `log.meta` | `LogApi::meta` | 返回 Profile 能力（`logs_require_job_id`、分段上限等） | 同左 | 同左 |
| `log.get` | `LogApi::get` | `/joblog/pageList` 有界扫描 | 同左 | 同左 |
| `log.exec_detail` | `LogApi::exec_detail` | `/joblog/logDetailCat`（按 `fromLineNum` 分段，512 KiB 截断） | 同左 | 同左 |
| `log.kill` | `LogApi::kill` | `/joblog/logKill` | 同左 | 同左 |
| `log.status` | `LogApi::status` | 由 `log.list` 对应条目推导（有界扫描） | 同左 | 同左 |
| `glue.get` | `GlueApi::get` | 从任务分页结果取 `glueType/glueSource/...` | 同左 | 同左 |
| `glue.save` | `GlueApi::save` | `/jobcode/save` | 同左 | 同左 |
| `glue.history` | `GlueApi::history` | **`FEATURE_NOT_SUPPORTED`** | 同左 | 同左 |
| `glue.rollback` | `GlueApi::rollback` | **`FEATURE_NOT_SUPPORTED`** | 同左 | 同左 |

说明：

- `job.get` / `glue.get` 依赖任务分页扫描（最多 50 页 × 100 条），这是官方没有单任务 JSON 读取接口的诚实降级；超过上限返回 `NOT_FOUND`。
- 批量启动 / 批量停止是前端队列编排，逐条复用现有 `job.start` / `job.stop` 单任务接口，默认并发 3、上限 4；不假设 Admin 提供统一批量接口。已在运行中的启动任务、已停止的停止任务会跳过；取消队列只跳过尚未发出的任务，已发出的请求仍按实际结果记录，不伪装为取消。
- 任务依赖关系图只读取并解析任务的真实 `childJobId` 字段（有界扫描最多 20 页 × 100 条），不按任务名称猜测关系；缺失被引用任务、悬空引用与循环依赖会明确告警，不提供 XXL-JOB 不存在的工作流编排能力。
- `log.status` 在指定 `jobGroup + jobId` 的日志列表中最多扫描 20 页 × 100 条来定位 `log_id`；找不到返回 `NOT_FOUND`。官方没有独立的日志状态 JSON 接口。
- 官方源码（2.3.1–3.5.0 全部核对）没有 GLUE 历史 JSON 接口和 GLUE 版本回滚接口：历史仅作为 `GET /jobcode?jobId=` 的 HTML 页面渲染（`XxlJobLogGlue` 只由服务端模板使用）；因此这两个能力返回明确的 `FEATURE_NOT_SUPPORTED`，不解析 HTML、不伪造成功。
- 3.5.0 起 `jobDesc` 更名 `name`，`JobApi::insert/update` 会自动把请求体中的 `name`/`jobDesc` 映射为当前 Profile 要求字段。

### 8.4 HTTP 实现行为

- **统一 HTTP Client**：基于 `reqwest`（rustls-tls），实例独立 Cookie Jar；不跟随重定向（跨站 `Set-Cookie` / 302 不会外带凭据）。
- **表单 / JSON**：写接口统一 `application/x-www-form-urlencoded`，使用 `url::form_urlencoded` 编码；列表 / 查询使用 GET 查询串；响应统一以 JSON 解析。
- **Cookie**：只在 `reqwest::cookie::Jar`（内存）中，按实例独立会话，不持久化、不返回前端、不写日志。
- **分页**：统一 `PageResult { items, total, offset, limit }`，兼容 `Map{recordsTotal,recordsFiltered,data}` 与 `Response<PageModel{data,total}>`。
- **超时**：实例超时（1000–15000 ms）作为请求超时；连接超时最多 5s；Sidecar 操作级超时 25s（Supervisor 30s 通道内）。
- **取消**：宿主 `plugin_sidecar_request` 的前端取消帧语义是「放弃等待」；Sidecar 侧以操作超时 / Future drop 结束等待，不阻塞后续请求。
- **大日志流式读取**：日志详情通过 `Response::chunk()` 分块读取并限制最大 8 MiB（普通接口 2 MiB），超限返回 `API_INCOMPATIBLE`，不会无限占内存。
- **错误分类**：
  - `ADMIN_UNREACHABLE`：DNS / 连接拒绝 / TLS 握手失败；
  - `ADMIN_TIMEOUT`：连接或读取超时；
  - `SESSION_EXPIRED`：302/401、HTML 登录页、业务层登录失败提示；
  - `PERMISSION_DENIED`：403 或业务层权限提示；
  - `ADMIN_HTTP_ERROR`：其他非 2xx；
  - `ADMIN_BUSINESS_ERROR`：HTTP 200 但 JSON `code != 200`；
  - `API_INCOMPATIBLE`：接口不存在、响应非 JSON / 字段形态不符；
  - `FEATURE_NOT_SUPPORTED`：官方接口不存在的能力（GLUE 历史 / 回滚）。
- **错误脱敏**：业务错误 `msg` 截断到 240 字符；不包含 Cookie、密码、Authorization 等敏感值。

### 8.5 测试覆盖

- `tests/api_adapter.rs`（Mock Server，4 组端到端）：
  - legacy / V33 / V35 三类 Profile 探测；
  - 登录成功 / 失败、Session 过期（302 登录页）；
  - 分页与空数据（`recordsTotal=0` / `PageModel.total=0`）；
  - 业务错误（3.3/3.4 `log/pageList` 缺 `jobId` 返回业务失败）；
  - 版本参数差异（`start/length` vs `offset/pagesize`、`jobDesc` vs `name`）；
  - 路径差异（`add/insert`、`remove/delete`、`ids[]`）；
  - 网络超时（服务端慢于实例超时 → `ADMIN_TIMEOUT`）；
  - 服务不可用（空闲端口 → `ADMIN_UNREACHABLE`）；
  - 大日志（> 2 MiB）：Sidecar 单段最多 512 KiB，返回 `truncated` 与下一行游标；
  - GLUE 历史 / 回滚 → `FEATURE_NOT_SUPPORTED`。
- `tests/real_admin_optional.rs`（真实 Docker Admin）：
  - `2.4.2`（legacy，`/xxl-job-admin` 上下文）：登录、Profile 探测、任务 / 执行器分页、`nextTriggerTime`、GLUE 历史不支持；
  - `3.3.0`（xxl-sso，自定义 Context Path `/custom/xxl-job`）：同上。
- `tests/real_executor_management.rs`（真实 Docker Admin，2.4.2 / 3.3.0 / 3.5.0 均通过）：执行器新增、更新、删除、手动录入、自动注册节点上报 / 多节点 / 下线、关联任务删除限制。

---

## 9. 调度总览聚合（插件 0.4.0）

### 9.1 操作

新增 Sidecar 操作 `dashboard.overview`（参数 `instance_id`、可选 `days`，默认 7，范围 1–14），由 Sidecar 统一聚合，前端只发一个请求，避免多个卡片重复请求同一统计。

### 9.2 指标来源与有界查询

| 指标 | Admin API | 查询方式 | 说明 |
|---|---|---|---|
| 任务总数 | `jobinfo/pageList` | 分页 `total` | 首次扫描收集任务名称，后续页大小 500，最多 20 页 |
| 运行中 / 已停止任务 | `jobinfo/pageList` | 有界扫描 `triggerStatus` 计数；超过上限时改用 `triggerStatus=1/0` 的 `total` | 不逐条拉取历史任务 |
| 执行器总数 | `jobgroup/pageList` | 分页 `total` | — |
| 在线执行器 | `jobgroup/loadById` | 最多前 50 个执行器分组的 `registryList` | 在线执行器数 = 至少一个注册节点在线；同时返回在线节点数；超过上限返回 `null` |
| 今日执行 / 成功 / 失败 | `joblog/pageList` | `filterTime=<今天 00:00:00 - 今天 23:59:59>`，`logStatus=-1/1/2`，`limit=1` 只读 `total` | 不拉取日志明细 |
| 近 N 天趋势 / 成功率 | `joblog/pageList` | 每天按 `filterTime` 日期范围 + 三种 `logStatus` 查询 `total` | 未全量读取历史日志 |
| 失败任务排行 | `joblog/pageList` | 最近 7 天、`logStatus=2`、`limit=100` | 基于最近 100 条失败日志分组计数，不是全量历史统计 |
| 最近调度 / 失败 / 执行记录 | `joblog/pageList` | 最近记录 `limit=15`，失败记录复用最近 100 条失败样本前 8 条 | 点击记录按需调用 `logDetailCat` |

所有日志查询均限制 `pagesize <= 100`；趋势图最多 14 天；任务扫描最多 10,000 条；执行器在线扫描最多 50 个分组。

### 9.3 版本差异与显式降级

- 3.3.x 的 `joblog/pageList` 要求 `jobId >= 1`，无法跨任务查询日志。Sidecar 在首次日志计数返回业务错误时不再请求其他日志指标，返回：
  - `logs_supported = false`
  - `logs_unsupported_reason = <Admin 业务提示>`
  - `today_trigger / today_success / today_failure = null`
  - `trends = []`、`failure_ranking = []`、最近日志列表为空
- 界面把 `null` 显示为「暂不支持」，不会默认显示 0。
- 执行器在线总数超过扫描上限或部分 registry 查询失败时同样返回 `null` 并附带 warning code。
- warning code：`JOB_SCAN_LIMIT`、`EXECUTOR_SCAN_LIMIT`、`LOGS_SCOPE_UNSUPPORTED`、`REGISTRY_PARTIAL`。

### 9.4 真实与 Mock 验收

- Mock（`tests/dashboard.rs`）：
  - 聚合指标、失败排行、最近记录与 7 天趋势；
  - 断言所有 `joblog/pageList` 请求 `limit <= 100`；
  - V33 `jobId=0` 被拒绝时日志指标为 `null` 且 `logs_supported=false`；
  - 空 Admin 返回 0 和空列表，不伪造成有数据。
- 真实 Admin（`tests/real_admin_optional.rs`）：
  - 2.4.2：任务 1 / 执行器 1 / 日志支持 true / 今日 0 / 趋势 7 天；
  - 3.3.0（sso + `/custom/xxl-job`）：任务 3 / 执行器 2 / 日志支持 false / 今日 null / 趋势 0。

---

## 10. 任务管理模块（插件 0.5.0）

### 10.1 版本模型与字段映射

- 2.4.x / 3.3.x：任务描述字段为 `jobDesc`；新增路径 `/jobinfo/add`，删除 `/jobinfo/remove`，启停 / 删除使用 `id`。
- 3.5.x：任务描述字段为 `name`；新增路径 `/jobinfo/insert`，删除 `/jobinfo/delete`，启停 / 删除使用 `ids[]`。
- Sidecar `JobApi` 统一输出 `name`，并在写入时按 Profile 映射回 `jobDesc` 或 `name`。
- 其余任务字段在所有已核对版本中一致：`jobGroup`、`author`、`alarmEmail`、`scheduleType`、`scheduleConf`、`misfireStrategy`、`executorRouteStrategy`、`executorHandler`、`executorParam`、`executorBlockStrategy`、`executorTimeout`、`executorFailRetryCount`、`glueType`、`glueSource`、`glueRemark`、`childJobId`、`triggerStatus`、`addTime`、`updateTime`。
- 枚举值：调度类型 `NONE / CRON / FIX_RATE`；过期策略 `DO_NOTHING / FIRE_ONCE_NOW`；路由策略 `FIRST / LAST / ROUND / RANDOM / CONSISTENT_HASH / LEAST_FREQUENTLY_USED / LEAST_RECENTLY_USED / FAILOVER / BUSYOVER / SHARDING_BROADCAST`；阻塞策略 `SERIAL_EXECUTION / DISCARD_LATER / COVER_EARLY`；GLUE 类型 `BEAN / GLUE_GROOVY / GLUE_SHELL / GLUE_PYTHON / GLUE_PYTHON2 / GLUE_PHP / GLUE_NODEJS / GLUE_POWERSHELL`。

### 10.2 关键真实 Admin 行为

- 任务更新接口**不更新** `glueType`（Admin 页面同样禁用该字段）；Sidecar / UI 编辑时 GLUE 类型只读，GLUE 源码和备注通过 `/jobcode/save` 保存。
- Bean 模式必须填写 `executorHandler`；GLUE 模式 `executorHandler` 置空，源码通过 `glueSource` 保存。
- 新建任务时 `scheduleType=NONE` 可留空 `scheduleConf`；`CRON` 需要合法 6/7 段表达式；`FIX_RATE` 需要大于 0 的整数秒。
- 触发 `/jobinfo/trigger` 成功仅表示 Admin 已接受触发请求，不代表 Executor 执行成功；UI 明确提示并引导查看执行日志。

### 10.3 Cron 编辑与校验

- 本地解析实现 Quartz 风格 6/7 段 Cron（秒 分 时 日 月 周 [年]），支持 `*`、`?`、列表、范围、步长、月份与星期英文缩写。
- 本地解析与 Admin `nextTriggerTime` 交叉验证：展示 Admin 返回的 5 个下次执行时间；两者不一致时以 Admin 为准并提示。
- 非法 Cron 同时给出本地字段 / token 错误定位与 Admin 业务错误；含 `L/W/#` 的复杂语法标注为本地暂不支持，不阻断 Admin 校验。
- 常用快捷表达式：每分钟、每 5 分钟、每小时、每天 02:00、工作日 09:00、每月 1 日 00:00。

### 10.4 验收

- Mock UI / RPC：任务分页、分页大小、筛选、新建、编辑、GLUE 类型只读、停止确认、手动触发、触发结果提示、跳转日志、删除确认、脏数据确认、保存失败保留输入、非法 Cron 定位。
- 真实 Admin（2.4.2 与 3.3.0 均通过）：新增 CRON 任务、按名称查询、更新任务字段、启动 / 停止、触发并产生调度日志、删除；新增 GLUE_SHELL 任务、通过 `/jobcode/save` 更新源码与备注；非法 Cron 由 Admin 返回业务错误。

---

## 11. 执行器管理模块（插件 0.6.0）

### 11.1 数据来源与操作

- 新增 Sidecar 操作：`executor.meta`、`executor.load`；`executor.list` 默认分页调整为 20，并支持按 AppName 与执行器名称过滤。
- 所有数据只走 Admin HTTP API：执行器分页 / 详情、关联任务通过 `jobinfo/pageList`（`jobGroup=<id>&limit=1`）读取；实现不直接查询 XXL-JOB 数据库，也不请求执行器节点地址来推断在线状态。
- `executor.meta` 返回当前 Profile 能力：`executor_title_field`、`executor_appname_editable`、`executor_access_token_supported`，前端据此决定编辑表单字段。

### 11.2 版本差异（已核对 2.4.2 / 3.3.0 / 3.5.0 源码）

| 行为 | Legacy（2.4.x–3.2.x） | V33（3.3 / 3.4） | V35（3.5+） |
|---|---|---|---|
| 执行器名称字段 | `title` | `title` | `name` |
| AppName 编辑 | 可修改 | 可修改 | 更新接口不修改 `app_name`，Sidecar 保留原值 |
| `accessToken` | 无 | 无 | 新增字段；更新时 Sidecar 读取并保留原值，避免清空 |
| 新增 / 更新路径 | `/jobgroup/save`、`/jobgroup/update` | `/jobgroup/insert`、`/jobgroup/update` | 同 V33 |
| 删除路径 | `/jobgroup/remove?id=` | `/jobgroup/delete?ids[]=` | 同 V33 |
| 删除限制 | 服务端检查关联任务 + 仅剩一个分组；有任务返回业务失败「拒绝删除，该执行器使用中」 | 同左 | 同左；删除后还会清理执行器注册数据 |
| 名称长度 | 数据表 `title varchar(12)`，UI 同步限制最多 12 字符 | 同左 | 同左 |

补充：

- Sidecar 将列表 / 详情统一规范化为同时带 `title` / `name` 的形态，UI 始终展示 `title || name`。
- 2.4.2 的 `XxlJobGroup.getRegistryList()` 在 `addressList` 非空时会本地切分 `addressList` 作为 `registryList`。因此**手动录入模式**下来自 Admin 的 `registryList` 不能证明节点在线；Sidecar 对 `address_type=1` 会固定返回空 `registry_nodes`，UI 只把 `configured_addresses` 作为执行器配置展示，不计算在线数量、不显示在线徽标，并明确提示「手动模式不探测在线状态」。
- 自动注册模式下，节点由 Admin 注册信息提供；UI 将 `registry_nodes` 作为「在线机器列表」展示，删除 / 下线只能由 Admin 侧注册数据变化反映。
- 2.4.2 的 `/jobgroup/pageList` 带 `@PermissionLimit(adminuser = true)`；非 admin 用户是否 403 未在真实环境验证。

### 11.3 工作台与交互

- 布局：左侧执行器列表（服务端分页、AppName / 名称搜索、每页 10 / 20 / 50 / 100），右侧执行器详情；窄窗口（≤960px）自动切换为右侧抽屉，带遮罩与关闭按钮。
- 列表展示：执行器名称、AppName、状态、地址类型、注册地址数量、在线节点数量、更新时间；手动模式在线节点数显示 `—` 并注明不探测在线状态。
- 详情展示：基础配置、AppName、注册方式、配置地址、在线机器列表 / 节点地址、最后更新时间、关联任务列表。
- 新建 / 编辑 / 复制配置：表单按版本锁定 AppName（3.5+ 编辑时不可改），支持自动注册 / 手动录入切换；手动地址逐项校验空值与 `http://` / `https://` 协议；标题最多 12 字符；复制时自动生成唯一后缀并保留原配置；保存失败保留输入，脏数据关闭需二次确认。
- 删除：先通过 `jobinfo/pageList` 检查关联任务；有任务时展示阻断对话框并提供「查看全部关联任务」（跳转任务列表并自动按该执行器过滤）；无任务时再二次确认后删除。即使并发新增了任务，Admin 服务端仍会拒绝并返回业务错误，UI 原样提示。
- 性能：列表只为当前页请求分页数据，不逐条调用 `executor.registry`；只有选中某一项才并行读取详情与关联任务；切换实例 / 搜索 / 分页会取消过期请求。

### 11.4 验收记录

- 真实 Admin 执行器验收（`tests/real_executor_management.rs`，2.4.2 / 3.3.0 / 3.5.0 全部通过）：
  - 新增自动注册执行器、分页查找、更新名称；
  - 手动录入两条配置地址并读回；
  - 自动注册模式登记两个节点、过期一个节点后重新刷新地址，验证多节点与下线；
  - 创建关联任务后删除被拒绝（`ADMIN_BUSINESS_ERROR`），清理任务后删除成功；
  - 清理注册表模拟数据。
- UI 宿主模拟验收：执行器列表与详情、手动模式区分、搜索 / 清空、新建、复制、编辑、有关联任务的删除阻断、跳转任务列表过滤、删除确认、窄窗口抽屉；
- 额外断言刷新列表不会对每个执行器发起 `executor.registry`（最多当前选中项 1–2 次请求）。


---

## 12. 调度日志与执行日志工作台（插件 0.7.0）

### 12.1 接口事实与版本差异

- joblog/pageList 同时返回调度信息（triggerTime / triggerCode / triggerMsg）与执行信息（handleTime / handleCode / handleMsg / executorAddress / executorHandler / executorParam），没有独立的执行日志分页接口。
- 2.4.2 与 3.5.0 允许 jobId=0 跨任务查询；3.3 / 3.4 的 pageList 强制 jobId >= 1，否则返回业务失败。Sidecar log.meta 暴露 logs_require_job_id，UI 会提示并自动选择首个任务。
- Admin 的 logStatus 取值：1 执行成功（handleCode=200）、2 综合失败（触发失败或执行失败）、3 运行中（triggerCode=200 AND handleCode=0）。没有单独的 triggerCode 过滤参数；log.list 的 trigger_result 由 Sidecar 在最近最多 1000 条日志中按 triggerCode 做有界筛选，UI 会明确显示该扫描上限。
- joblog/logDetailCat(logId, fromLineNum) 从指定行号一直读到当前日志文件末尾；fromLineNum 可以作为增量游标，但服务端不提供单次最大行数。Admin 仅在 fromLineNum > toLineNum 且 handleCode > 0 时设置 isEnd=true。
  - Sidecar 仍使用 fromLineNum 作为增量游标，但对单次返回内容按行截断到 512 KiB，并返回 truncated 与 next_from_line_num；HTTP 响应保护上限提升到 32 MiB。UI 用「加载更多日志」或跟踪继续读取，不重复读取已完成前缀。
  - 运行中任务不会返回 isEnd=true，UI 不自动轮询；由用户手动开启「开始跟踪」后按 2 秒间隔以当前行号增量读取，可随时停止或取消在途请求。
- Admin 没有日志单条 JSON 接口：log.get 通过分页扫描（最多 20 页 × 100 条）定位日志记录；log.status 同样基于该有界扫描。
- 终止正在执行的任务使用 joblog/logKill(id)；它不是停止调度，也不会修改任务的下次调度状态。Admin 没有专门的失败重试接口，UI 的「重新触发」调用 jobinfo/trigger，明确提示这会产生一次新执行，而不是恢复原执行现场。
- 3.3 / 3.5 的执行器 log 响应结构与 2.4.2 不同（LogResult vs LogData），Sidecar 统一规范化为 { log_content, from_line_num, to_line_num, is_end, truncated, next_from_line_num }。

### 12.2 界面与交互

- 顶部双页签：调度日志 / 执行日志。
- 筛选：执行器、任务、开始 / 结束时间、调度结果（调度日志）或执行状态（执行日志）；执行日志提供「失败日志快速筛选」。请求服务端分页，不一次性拉取全部日志。
- 调度日志展示：调度时间、任务 ID、任务名称、执行器、调度结果、调度备注、执行地址、执行状态、查看调度详情。
- 执行日志展示：执行时间、任务名称、JobHandler、执行器地址、执行耗时、执行状态、返回码、失败原因、查看日志、查看异常堆栈。
- 独立日志详情工作区：返回列表；顶部任务名称 / 状态 / 时间 / 耗时；操作（终止任务、重新触发、跳转原任务、刷新日志）；主体日志内容与错误堆栈；侧栏执行参数、执行器地址、返回码、触发码、调度备注、执行信息。
- 日志查看器：加载更多、开始 / 停止跟踪、自动滚动 / 暂停滚动、取消请求、超时提示、截断提示、关键词搜索与匹配数量、错误行高亮、复制日志、下载日志。超大内容最多渲染最近 1.5 MB 文本，复制与下载仍使用已加载的完整内容。
- 终止任务、重新触发均需要确认；确认文案明确区分「终止本次执行」与「停止调度」，以及「新触发」与「恢复原执行现场」。
- 从日志详情跳转原任务时携带 jobGroup 与 jobId，任务列表会定位到该任务。

### 12.3 验收记录

- Sidecar 单元 / Mock 验收：
  - log.meta / log.get / log.kill、log.list 触发结果筛选、按行号分段与 512 KiB 截断游标；
  - V33 要求 jobId 的行为、V35 日志接口兼容。
- 真实 Admin 日志查询验收（tests/real_log_workbench.rs，2.4.2 / 3.3.0 / 3.5.0 全部通过）：
  - 写入成功、执行失败、运行中、调度失败四类日志，验证分页、单条获取、失败筛选、运行中筛选、triggerCode 调度结果筛选与 logs_require_job_id 能力；
  - 清理测试日志。
- UI 宿主模拟验收：
  - 成功 / 失败 / 跟踪中 / 大日志 / 多执行器 / 终止 / 慢日志取消等场景；
  - 验证调度日志和执行日志分页、时间与执行器筛选、失败快速筛选、错误堆栈、搜索高亮、重新触发确认、跳转任务、终止任务确认、日志分段加载、运行中增量跟踪、暂停滚动、取消请求；
  - 构造模拟执行器地址与日志内容，所有操作通过 mock RPC 响应，无控制台错误。

---

## 13. GLUE 开发工作台（插件 0.0.1）

### 13.1 官方 GLUE 接口事实（2.4.2 / 3.3.0 / 3.5.0 源码核对）

- 控制器位于 `controller/JobCodeController.java`（2.4.2）、`controller/biz/JobCodeController.java`（3.3.0）、`business/controller/JobCodeController.java`（3.5.0），统一映射 `/jobcode`。
- 只有两个端点：
  - `GET /jobcode?jobId=<id>`：HTML 页面，内嵌当前源码 `#version_now` 与历史源码 `textarea#version_<logId>`；
  - `POST /jobcode/save`：保存源码与备注。
- 官方**没有 GLUE 历史版本 JSON 接口，也没有独立回滚接口**。历史版本表 `xxl_job_logglue` 只通过 HTML 页面暴露；3.3+ 在保存时把 `operator` 写入服务端日志，但页面与 JSON 接口均不返回操作人。
- 保存语义（三版本一致）：校验备注长度 4–100；更新任务 `glueSource / glueRemark / glueUpdatetime / updateTime`；向 `xxl_job_logglue` 插入**本次保存的新源码**，并仅保留最近 30 条。3.3+ 额外校验源码非空；3.5+ 对备注做 XSS 检查。`glueType` 不经 `/jobcode/save` 修改。
- HTML 页面结构差异：2.4.2 历史标签只有「GLUE 类型：备注」，没有保存时间；3.3 / 3.5 标签包含 `yyyy-MM-dd HH:mm:ss：备注`。两者都不包含操作人。

### 13.2 Sidecar 实现

- `glue.history`：
  - 先通过任务接口确认目标是 GLUE 任务（排除 `BEAN` 等非 GLUE 类型）；
  - 请求 `GET /jobcode?jobId=`（响应体上限 16 MiB），解析 `textarea#version_<id>` 与 `source_version` 标签，做 HTML 实体解码并按版本 ID 倒序输出；
  - 返回 `current`（来自任务详情）与 `versions`：`id`、`glue_type`、`glue_source`、`glue_remark`、`add_time`（3.3+ 有值，2.4.2 为 `null`）、`operator`（恒为 `null`）；
  - 附带 `history_limit=30`、`operator_supported=false`、`rollback_supported=true`，前端据此明确披露能力边界。
  - 不访问数据库；不复用页面中可能包含脚本的源码到前端执行，源码只作为文本提交到 CodeMirror。
  - 已知边界：官方页面本身用 `<textarea>` 内嵌源码，若源码包含 `</textarea>` 官方页面与解析都会截断；本实现与官方行为一致。
- `glue.rollback`：
  - 重新解析页面并找到目标历史版本，再从页面取源码，避免前端伪造源码；
  - 调用 `/jobcode/save`，备注固定生成「回滚至历史版本 #id」（满足 4–100 字符且不含 HTML 标签）；
  - 成功会在 Admin 新增一条历史记录，不删除后续版本；目标版本不存在或与当前源码相同会返回 `INVALID_REQUEST`。
- `glue.get` 仍从任务对象读取当前源码；`glue.save` 保留空源码与备注长度校验。

### 13.3 UI 工作台

- 独立导航入口「GLUE 工作台」：左侧查询 GLUE 任务（名称 / Handler 搜索、GLUE 类型筛选，列表按有界扫描最多 5 页 × 100 条并显示截断提示），右侧源码工作台。
- 可复用 `CodeEditor` 组件（CodeMirror 6，复用 Miyo 的 CodeMirror 依赖与主题变量）：
  - Java（GLUE_GROOVY）、JavaScript（GLUE_NODEJS）、Python（GLUE_PYTHON / GLUE_PYTHON2）语法高亮；
  - 行号、自动缩进、括号匹配、折叠、Cmd/Ctrl+F 搜索；
  - GLUE_SHELL / GLUE_PHP / GLUE_POWERSHELL 以纯文本模式编辑；
  - 不提供自动格式化，界面明确提示，避免破坏 GLUE 代码语义；
  - 历史版本以只读模式复用同一编辑器。
- 源码编辑与保存：
  - 修改后显示「有未保存修改」，切换任务、离开当前视图、关闭页面都会提醒 / 拦截；
  - 点击保存先弹出「保存前预览差异」：使用行级 LCS diff 展示当前基线 vs 待保存源码，并要求输入 4–100 字符备注；
  - 保存成功后重新读取任务与历史，不覆盖未保存内容（仅在无未保存修改时刷新基线）。
- 历史版本：
  - 展示当前版本与每条历史版本的版本号（Admin 历史记录 ID）、备注、保存时间和明确的「操作人未提供」/「Admin 未提供时间」；
  - 可查看任一历史版本源码、与当前版本对比、回滚；
  - 回滚前展示当前源码与目标版本的差异，并在确认弹窗中说明会新增保存记录；源码相同则禁止回滚。
  - 2.4.2 历史条目的时间为空、所有版本操作人为空，均由 Admin 页面事实决定，不伪造。
- 手动触发复用 `ManualTriggerDrawer`，成功后保持「触发请求成功 ≠ 业务执行成功」提示；「执行日志」与触发成功后的跳转都携带 jobGroup/jobId 打开日志工作台。

### 13.4 验收记录

- 单元 / Mock：`glue.rs` HTML 解析单测覆盖 3.3+ 时间标签、2.4.2 无时间标签、HTML 实体解码、异常页面拒绝；`api_adapter` 覆盖历史解析、回滚调用 `/jobcode/save`、缺失版本报错。
- 真实 Admin GLUE 验收（`tests/real_glue_workbench.rs`，2.4.2 / 3.3.0 / 3.5.0 全部通过）：
  - 创建真实 GLUE_SHELL 任务，读取源码；
  - 保存两版源码并验证当前源码与历史版本解析；
  - 回滚至第一版并验证任务源码及新增的回滚历史记录；
  - 缺失版本回滚返回 `INVALID_REQUEST`；
  - 手动触发创建调度日志，并通过日志接口查询到新记录。
- UI 宿主模拟验收（无控制台错误）：
  - 列表 / 类型筛选、加载 Java 源码、编辑并出现未保存标记、保存前 diff 与备注校验、保存后刷新；
  - 历史版本列表与只读源码预览、历史与当前 diff、回滚确认及回滚结果；
  - 手动触发、日志跳转、未保存离开拦截。

---

## 14. Cron 调试页面（插件 0.0.1）

### 14.1 服务端与本地规则

- Admin `/jobinfo/nextTriggerTime` 返回 5 个下次执行时间，由服务器时区计算，接口不接受时区参数，也不返回服务器时区名称。
- 独立导航入口「Cron 调试」：
  - 输入 Quartz 风格 6/7 段表达式（秒 分 时 日 月 周 [年]）；
  - 提供常用模板：每分钟、每 5 分钟、每 30 分钟、每小时、每天 02:00、工作日 09:00、每月 1 日、月末；
  - 支持选择 IANA 时区（含浏览器本地时区提示），本地可计算 5 / 10 / 20 条连续执行时间；
  - Admin 结果作为权威结果置顶展示，标记 Admin 服务器时区未知；
  - 展示「Admin 校验通过 / 失败」「本地校验错误（字段 + token）」「本地暂不支持 L/W/#」「两侧时间不一致（Admin 为准 / 指定时区不同）」等明确提示，不把本地结果伪装成 Admin 结果。

### 14.2 本地 Cron 引擎

- 6/7 段解析、字段范围、`?` 只能用于日/周且二者必须恰有一个、月份 / 星期英文缩写、列表、范围、步长；`L/W/#` 返回「本地不支持」而非非法。
- 时区计算通过 `Intl.DateTimeFormat` 获取墙上时间并换算 UTC：
  - 夏令时空洞（不存在的墙上时间）自动跳过；
  - 夏令时重复时间取较早一次；
  - 返回值仍以所选时区的 `yyyy-MM-dd HH:mm:ss` 展示。
- 已知边界：本地引擎不支持 Quartz 的 `L/W/#` 等扩展语法，页面会提示改以 Admin 结果为准；Admin 只返回 5 条，所以本地连续条数可多于 Admin。

### 14.3 验收记录

- 前端单元测试（`src/services/cron.test.ts`）：
  - 日常 Cron、字段错误、`?` 关系、`L/W/#` 标记；
  - 闰年（2028 / 2032-02-29）、月末（6 月无 31 日）、跨时区（Asia/Shanghai vs UTC）、DST 空洞跳过、非法时区。
- 真实 Admin Cron 验收（`tests/real_cron_debug.rs`，2.4.2 / 3.3.0 / 3.5.0 全部通过）：
  - 常见表达式、工作日、`L` 月末、闰年表达式均返回 5 个时间；
  - 实测 3.3.0 对 `0 0 2 L * ?` 的结果与 2.4.2 / 3.5.0 不同（会跳过部分月份），说明 `L/W/#` 必须使用当前 Admin 的实际结果，不能在前端硬编码版本规则；
  - 非法分钟表达式由 Admin 返回错误。
- UI 宿主模拟验收：
  - Admin 与本地时间并列展示、交叉校验一致提示、非法表达式错误提示与模板切换；
  - 无控制台错误。

---

## 15. 执行故障诊断中心（本地规则）

- 入口：Dashboard 失败排行、调度日志 / 执行日志列表、日志详情、任务编辑（任务详情）均可进入「故障诊断」。
- 诊断只使用 Admin 已返回的调度日志、执行日志片段、任务配置与执行器注册信息；缺失字段显示「Admin 未提供」，不生成虚假数据。
- 第一版为本地规则引擎，优先依据结构化返回码（`trigger_code` / `handle_code`）、任务超时配置、执行器注册节点与真实日志堆栈判断，不仅凭关键词归类；证据不足时明确标记为「待排查」。
- 可识别：执行器不可用、JobHandler 不存在、调度失败、执行超时、业务执行失败、执行被终止、Admin 登录失效、Admin 请求异常。
- 报告包含基础信息、执行结果、错误信息、关联配置与排查建议，支持复制与下载；堆栈内容来自 Admin 日志，报告会提示可能包含业务敏感信息。
- 已知边界：日志堆栈只读取当前 `log.exec_detail` 返回的首个片段；任务/执行器/日志加载失败会记录为上下文加载异常，不会阻断已加载日志的诊断展示。
