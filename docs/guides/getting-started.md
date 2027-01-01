# 快速开始

> 本指南帮助你完成安装、首次启动并发送第一个 API 请求。

## 创建项目

- 首页「创建项目」，填写名称与基础地址（`base_url`，可在请求中使用 `{{base_url}}`）；项目管理细节见[项目管理](project-management.md)。

## 安装

| 平台 | 安装包 | 说明 |
| --- | --- | --- |
| Windows | `Miyo_<版本>_x64-setup.exe`（NSIS） | SmartScreen 提示时点「更多信息 → 仍要运行」 |
| macOS | `Miyo_<版本>_aarch64.dmg` / `x64.dmg` | 未公证，首次右键应用 →「打开」；若提示「已损坏」执行 `xattr -cr /Applications/Miyo.app` |
| Linux | `.deb` / `.rpm` / `.AppImage` | 依赖系统 WebKit/GTK 库（webkit2gtk-4.1、gtk-3） |

安装包从 [GitHub Releases](https://github.com/weihubeats/Miyo/releases) 获取；应用内「关于 → Check for Updates」支持自动更新。

## 首次启动

首次启动会自动初始化本地 SQLite 数据库（无需联网、无需注册），默认使用系统数据目录中的 `Miyo` 目录（开发构建使用 `Miyo-dev` 隔离）。首页展示统计卡片、项目列表与创建工作区入口：

顶部栏包含：品牌、**工作台切换器**、项目标签、环境选择器、文档 / Mock / 工具入口、设置与反馈。`Ctrl/⌘+K` 可打开全局命令面板。

---

## 第一个 API 请求

- 地址栏支持方法（HTTP 方法 + `GRPC`）、路径、Base URL 解析与发送；支持 `Ctrl/⌘+Enter` 发送、`Ctrl/⌘+S` 保存。
- 请求地址栏可直接粘贴 cURL：自动识别方法 / URL / Header / Body / Basic Auth 并回填当前接口。
- 配置页签：**Params / Headers / Body / Auth / Path（路径变量）/ 脚本 / Examples / Code**。
- Body 支持 none / form-data / x-www-form-urlencoded / raw（JSON、Text 等）/ binary / GraphQL，各模式独立保存内容；JSON 支持格式化 / 压缩 / 复制。
- Auth 支持 None / Basic / Bearer / API Key / OAuth2（授权码、客户端凭证、密码、隐式）；令牌自动附加。
- 接口编辑器的二级视图：**调试 / 设计 / 文档预览 / 测试用例 / Mock**（旧版的「Tests」页签已下线，断言在「测试用例」中维护；前置 / 后置脚本在配置页「脚本」中编辑）。

## 查看响应

- 响应区展示状态码、耗时、大小、响应头与正文；JSON 自动美化，支持树形 / 原始视图。
- 响应区左侧「请求」页签展示本次实际发出的请求（渲染后的 URL、Query、请求头、Cookie、Body），仅临时展示。
- 支持响应查找、全屏 / 最大化、下载响应体到本地；请求历史支持关键字与状态筛选、重发、删除。

## 相关功能和下一步

[项目管理](project-management.md) · [API 调试](api-debugging.md) · [环境与认证](environments-auth.md)
