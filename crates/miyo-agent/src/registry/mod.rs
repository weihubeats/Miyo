//! MCP 工具统一注册表（单源）。
//!
//! 全部 MCP 工具在这里**一次性**定义：名称 / 标题 / 描述 / Input Schema /
//! 业务模块 / 权限等级 / 只读 / 副作用 / 破坏性 / 幂等 / 联网 / 超时 /
//! 并发。消费方：
//!
//! - `miyo-agent/server.rs`：`ensure_tool_allowed` 按 [`TOOL_META`] 做服务端
//!   权限校验（工具停用 + 权限等级），`list_tools` 回显启停状态；
//! - `miyo-mcp/tools.rs`：`tools/list` 用 [`tool_definitions_json`] 生成
//!   （含 MCP 标准注解 annotations + `x-miyo` 扩展元数据）；
//! - `miyo-tauri/commands/agent.rs`：设置页工具清单与权限矩阵的数据源。
//!
//! **新增工具的统一入口**：① [`TOOL_META`] 加一行元数据；② [`TOOL_SCHEMA`]
//! 加一条描述 + Schema；③ miyo-agent 控制面加路由；④ miyo-mcp 的
//! `call_tool` / `validate_tool_call` 加分发分支。注册完整性测试
//! （registry 与 tools/list、与 miyo-mcp 分发的 1:1 一致）会拦截漏项。

use serde_json::{json, Value};

mod catalog;
mod schema;

pub use catalog::TOOL_META;
use schema::GENERATED_TOOL_DESCRIPTIONS;
pub use schema::TOOL_SCHEMA;

/// 工具权限等级（从低到高；等级独立开关，不做隐含包含）。
///
/// - `Read`：读取项目 / 接口 / 环境 / 场景 / 历史等数据；
/// - `Write`：创建 / 修改项目数据（落库副作用）；
/// - `Execute`：执行测试用例与集成测试场景（引擎编排的受控执行）；
/// - `NetworkExecute`：直接向外部发起真实网络请求（send_endpoint 的
///   URL 可任意覆盖——不受项目接口约束的自由网络能力，独立高风险控制）；
/// - `Destructive`：删除项目数据等不可恢复操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionLevel {
    Read,
    Write,
    Execute,
    NetworkExecute,
    Destructive,
}

impl PermissionLevel {
    /// settings 表存储 / 前端展示用的小写标识。
    pub fn as_str(&self) -> &'static str {
        match self {
            PermissionLevel::Read => "read",
            PermissionLevel::Write => "write",
            PermissionLevel::Execute => "execute",
            PermissionLevel::NetworkExecute => "network_execute",
            PermissionLevel::Destructive => "destructive",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "read" => PermissionLevel::Read,
            "write" => PermissionLevel::Write,
            "execute" => PermissionLevel::Execute,
            "network_execute" => PermissionLevel::NetworkExecute,
            "destructive" => PermissionLevel::Destructive,
            _ => return None,
        })
    }

    /// 中文标签（设置页 / 拒绝消息用）。
    pub fn label(&self) -> &'static str {
        match self {
            PermissionLevel::Read => "读取数据",
            PermissionLevel::Write => "创建与修改数据",
            PermissionLevel::Execute => "执行测试用例与场景",
            PermissionLevel::NetworkExecute => "发起真实网络请求",
            PermissionLevel::Destructive => "删除与清理（不可恢复）",
        }
    }

    /// 高风险等级：默认关闭，必须用户明确确认后才能启用。
    pub fn is_high_risk(&self) -> bool {
        matches!(
            self,
            PermissionLevel::NetworkExecute | PermissionLevel::Destructive
        )
    }

    /// 全部等级（固定顺序，UI 与校验共用）。
    pub const ALL: [PermissionLevel; 5] = [
        PermissionLevel::Read,
        PermissionLevel::Write,
        PermissionLevel::Execute,
        PermissionLevel::NetworkExecute,
        PermissionLevel::Destructive,
    ];
}

/// 工具所属业务模块（设置页分组展示 + 审计归类）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Project,
    Endpoint,
    Environment,
    Scenario,
    TestCase,
    Run,
    System,
    /// Java 方法实时调试（miyo-java 协议；执行走 NetworkExecute 高风险门）。
    JavaDebug,
}

impl Module {
    pub fn as_str(&self) -> &'static str {
        match self {
            Module::Project => "project",
            Module::Endpoint => "endpoint",
            Module::Environment => "environment",
            Module::Scenario => "scenario",
            Module::TestCase => "test_case",
            Module::Run => "run",
            Module::System => "system",
            Module::JavaDebug => "java_debug",
        }
    }
}

/// 工具元数据（Schema 与描述见 [`TOOL_SCHEMA`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolMeta {
    pub name: &'static str,
    /// 短标题（MCP `annotations.title` / 设置页）。
    pub title: &'static str,
    pub module: Module,
    pub permission: PermissionLevel,
    /// 只读（MCP `readOnlyHint`）。
    pub read_only: bool,
    /// 有副作用：落库或对外部系统产生状态变化。
    pub side_effects: bool,
    /// 破坏性：删除 / 不可恢复（MCP `destructiveHint`）。
    pub destructive: bool,
    /// 幂等（MCP `idempotentHint`）。
    pub idempotent: bool,
    /// 会访问应用之外的世界（MCP `openWorldHint`：真实网络请求）。
    pub open_world: bool,
    /// 建议超时毫秒（客户端可据此设置等待上限；服务端有独立兜底）。
    pub timeout_ms: u64,
    /// 是否允许并发调用（false = miyo-mcp 层按工具名串行执行，
    /// 防 read-modify-write 交错互相覆盖）。
    pub concurrent: bool,
}

/// 默认启用的权限等级（未配置 settings 时）：read + write + execute；
/// network_execute / destructive 为高风险，必须用户明确确认后才启用。
pub const DEFAULT_ENABLED_LEVELS: [PermissionLevel; 3] = [
    PermissionLevel::Read,
    PermissionLevel::Write,
    PermissionLevel::Execute,
];

/// 解析 settings 表中的启用等级 JSON（None / 解析失败 → 默认集；
/// 未知等级忽略——旧版本键内容前向兼容）。
pub fn parse_enabled_levels(raw: Option<&str>) -> Vec<PermissionLevel> {
    match raw {
        None => DEFAULT_ENABLED_LEVELS.to_vec(),
        Some(json) => {
            let levels: Vec<PermissionLevel> = serde_json::from_str::<Vec<String>>(json)
                .unwrap_or_default()
                .iter()
                .filter_map(|s| PermissionLevel::parse(s))
                .collect();
            if levels.is_empty() {
                // 显式空数组 = 用户全关（含 read）——合法配置，不回退默认集。
                // 但解析失败（非数组）时 from_str 也给空——区分：原文非空但
                // 解析失败视为损坏，回退默认集。
                if json.trim() == "[]" {
                    Vec::new()
                } else {
                    DEFAULT_ENABLED_LEVELS.to_vec()
                }
            } else {
                levels
            }
        }
    }
}

/// 按名查工具元数据。
pub fn tool_meta(name: &str) -> Option<&'static ToolMeta> {
    TOOL_META.iter().find(|t| t.name == name)
}

/// 按名查描述 + Schema（未注册返回 None）。
pub fn tool_schema(name: &str) -> Option<(&'static str, Value)> {
    // 单源试点：args.rs 结构体生成的 schema 优先（与 dispatch 反序列化同源），
    // 其余工具沿用 TOOL_SCHEMA 手写表（渐进迁移）。
    if let Some(schema) = crate::args::generated_tool_schemas().get(name) {
        let desc = GENERATED_TOOL_DESCRIPTIONS
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, d)| *d)
            .unwrap_or("");
        return Some((desc, schema.clone()));
    }
    TOOL_SCHEMA
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, desc, schema)| {
            let parsed: Value =
                serde_json::from_str(schema).unwrap_or_else(|_| json!({ "type": "object" }));
            (*desc, parsed)
        })
}

/// 全部工具元数据（tools/list / 设置页 / 完整性测试共用）。
pub fn all_tool_meta() -> &'static [ToolMeta] {
    TOOL_META
}

/// `tools/list` 的完整定义：MCP 标准字段（name / description / inputSchema /
/// annotations）+ `x-miyo` 扩展（module / permission / timeoutMs / concurrent /
/// sideEffects），单一来源即本注册表。
pub fn tool_definitions_json() -> Vec<Value> {
    TOOL_META
        .iter()
        .filter_map(|meta| {
            let (description, input_schema) = tool_schema(meta.name)?;
            Some(json!({
                "name": meta.name,
                "description": description,
                "inputSchema": input_schema,
                "annotations": {
                    "title": meta.title,
                    "readOnlyHint": meta.read_only,
                    "destructiveHint": meta.destructive,
                    "idempotentHint": meta.idempotent,
                    "openWorldHint": meta.open_world,
                },
                "x-miyo": {
                    "module": meta.module.as_str(),
                    "permission": meta.permission.as_str(),
                    "timeoutMs": meta.timeout_ms,
                    "concurrent": meta.concurrent,
                    "sideEffects": meta.side_effects,
                },
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests;
