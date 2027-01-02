# Java 调试

> Attach 本机 JVM，使用 Runtime SDK 兼容模式并调用方法或集成到 Java 步骤。

## Attach、Runtime SDK 与方法调用

- 内置工作台 `com.miyo.java-debug`（Java 方法实时调试 Attach 2.0），默认使用「本地进程（Attach）」模式：
  - 自动发现本机 Java 进程（进程扫描 + Attach Listener 交叉校验），用户确认后注入调试 Agent；
  - 浏览已加载类 / Spring Bean / 方法，按风险分级受控反射调用，展示返回值、异常堆栈与耗时；
  - 保留 v1「Runtime SDK」兼容模式；
  - 方法可保存到项目或保存为测试用例，调试历史与集成测试 Java 步骤、MCP Java 工具共用执行链路。
- 详细架构、协议、兼容性与限制见 [JAVA-DEBUG.md](../JAVA-DEBUG.md)。

---

## 相关功能和下一步

[插件管理](plugin-management.md) · [Java 调试架构](https://github.com/weihubeats/Miyo/blob/main/docs/JAVA-DEBUG.md)
