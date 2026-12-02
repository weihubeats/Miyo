//! AI 客户端全局接入：一键配置 Cursor / Claude Code / OpenCode 全局 MCP 与跨工具 `miyo` Skill。
//!
//! 解决任意业务目录中 AI Agent 无法识别「Miyo」的问题：
//! - 向 `~/.cursor/mcp.json`、`~/.claude.json`、`~/.config/opencode/opencode.json` 写入指向当前安装 `miyo-mcp` 的 `"miyo"` 配置；
//! - 检测并自动迁移旧版 `"rustfox"` MCP 配置（保留用户其余 MCP 服务器不动）；
//! - 向 `~/.agents/skills/miyo/SKILL.md` 安装全局 Skill，并在 `~/.claude/skills/miyo` 建软链（兼容 Claude Code / OpenCode，Windows 降级复制）。

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::error::{CommandError, CommandErrorCode, CommandResult};

/// 随应用内置的全局 `miyo` Skill 模板。
const MIYO_SKILL_MD: &str = include_str!("../../assets/miyo-SKILL.md");

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentMcpClientStatus {
    /// 客户端标识：`cursor` | `claude_code` | `opencode`。
    pub id: &'static str,
    /// 展示名：`Cursor` | `Claude Code` | `OpenCode`。
    pub name: &'static str,
    /// 配置文件路径。
    pub config_path: String,
    /// 宿主机上是否检测到该客户端目录/配置文件。
    pub detected: bool,
    /// 配置文件是否存在。
    pub config_exists: bool,
    /// 是否已配置 `"miyo"` MCP server。
    pub miyo_configured: bool,
    /// 已配置的 command 是否与当前解析到的 `miyo-mcp` 路径一致。
    pub command_matches: bool,
    /// 当前配置的 command（缺失时为 null）。
    pub current_command: Option<String>,
    /// 是否仍存在旧版 `"rustfox"` 配置项。
    pub has_legacy_rustfox: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSkillStatus {
    pub agents_skill_path: String,
    pub agents_skill_installed: bool,
    pub claude_skill_path: String,
    pub claude_skill_installed: bool,
    /// 已安装的 SKILL.md 内容是否与当前应用内置版本一致。
    pub up_to_date: bool,
    pub has_legacy_rustfox: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentIntegrationStatus {
    /// 当前应用解析到的 `miyo-mcp` 可执行文件路径。
    pub mcp_bin_path: String,
    /// 该路径当前是否存在于磁盘。
    pub mcp_bin_exists: bool,
    pub clients: Vec<AgentMcpClientStatus>,
    pub skill: AgentSkillStatus,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ConfigFormat {
    /// Cursor / Claude Code：`{ "mcpServers": { "miyo": { "command": "..." } } }`
    McpServersMap,
    /// OpenCode：`{ "mcp": { "miyo": { "type": "local", "command": ["..."], "enabled": true } } }`
    OpenCodeMcp,
}

#[derive(Clone, Copy)]
struct ClientSpec {
    id: &'static str,
    name: &'static str,
    marker_rel: &'static str,
    config_rel: &'static str,
    format: ConfigFormat,
}

const CLIENT_SPECS: &[ClientSpec] = &[
    ClientSpec {
        id: "cursor",
        name: "Cursor",
        marker_rel: ".cursor",
        config_rel: ".cursor/mcp.json",
        format: ConfigFormat::McpServersMap,
    },
    ClientSpec {
        id: "claude_code",
        name: "Claude Code",
        marker_rel: ".claude",
        config_rel: ".claude.json",
        format: ConfigFormat::McpServersMap,
    },
    ClientSpec {
        id: "opencode",
        name: "OpenCode",
        marker_rel: ".config/opencode",
        config_rel: ".config/opencode/opencode.json",
        format: ConfigFormat::OpenCodeMcp,
    },
];

fn mcp_bin_filename() -> &'static str {
    if cfg!(windows) {
        "miyo-mcp.exe"
    } else {
        "miyo-mcp"
    }
}

/// 解析当前 `miyo-mcp` 二进制路径（打包应用内同目录优先，开发态回退 target/release 与 binaries/）。
pub(crate) fn resolve_mcp_binary() -> (PathBuf, bool) {
    let bin_name = mcp_bin_filename();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(bin_name);
            if sibling.is_file() {
                return (sibling, true);
            }
            // 开发态（tauri dev）：exe 在 target/debug/，侧载二进制常在 target/release/ 或 binaries/。
            if let Some(target_dir) = find_ancestor_named(dir, "target") {
                let release_bin = target_dir.join("release").join(bin_name);
                if release_bin.is_file() {
                    return (release_bin, true);
                }
                if let Some(repo_root) = target_dir.parent() {
                    let binaries_dir = repo_root.join("frontend/src-tauri/binaries");
                    if let Some(sidecar) = find_prefixed_binary(&binaries_dir, "miyo-mcp-") {
                        return (sidecar, true);
                    }
                }
            }
            // 已打包但用户未构建 sidecar 时，回退报告同目录期望路径（exists=false）。
            if !is_inside_target(dir) {
                return (sibling, false);
            }
        }
    }

    if let Some(in_path) = find_in_path(bin_name) {
        return (in_path, true);
    }

    let fallback = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(bin_name)))
        .unwrap_or_else(|| PathBuf::from(bin_name));
    let exists = fallback.is_file();
    (fallback, exists)
}

fn find_ancestor_named<'a>(start: &'a Path, name: &str) -> Option<&'a Path> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.file_name().and_then(|n| n.to_str()) == Some(name) {
            return Some(dir);
        }
        cur = dir.parent();
    }
    None
}

fn is_inside_target(dir: &Path) -> bool {
    find_ancestor_named(dir, "target").is_some()
}

fn find_prefixed_binary(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with(prefix) {
            if cfg!(windows) && !name.ends_with(".exe") {
                continue;
            }
            return Some(path);
        }
    }
    None
}

fn find_in_path(bin_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn user_home_dir() -> CommandResult<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(p) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(p));
        }
        if let (Some(drive), Some(path)) =
            (std::env::var_os("HOMEDRIVE"), std::env::var_os("HOMEPATH"))
        {
            let mut combined = std::ffi::OsString::from(drive);
            combined.push(path);
            return Ok(PathBuf::from(combined));
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(p) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(p));
        }
    }
    Err(CommandError::with_code(
        CommandErrorCode::Io,
        "无法定位用户主目录（HOME / USERPROFILE 未设置）",
    ))
}

/// 读取现有 JSON 配置文件（不存在或全空白时视为空对象；格式损坏拒绝覆盖）。
fn read_json_object_or_empty(path: &Path) -> CommandResult<Map<String, Value>> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| {
        CommandError::with_code(
            CommandErrorCode::Io,
            format!("读取配置失败（{}）：{e}", path.display()),
        )
    })?;
    if raw.trim().is_empty() {
        return Ok(Map::new());
    }
    let parsed: Value = serde_json::from_str(&raw).map_err(|e| {
        CommandError::validation(format!(
            "配置文件 {} 不是合法 JSON（请先手动修复后再写入，避免覆盖现有配置）：{e}",
            path.display()
        ))
    })?;
    match parsed {
        Value::Object(map) => Ok(map),
        _ => Err(CommandError::validation(format!(
            "配置文件 {} 顶层必须是 JSON 对象",
            path.display()
        ))),
    }
}

fn inspect_client(home: &Path, spec: &ClientSpec, mcp_bin: &Path) -> AgentMcpClientStatus {
    let config_path = home.join(spec.config_rel);
    let marker_path = home.join(spec.marker_rel);
    let config_exists = config_path.is_file();
    let detected = config_exists || marker_path.exists();
    let expected_cmd = mcp_bin.display().to_string();

    let (miyo_configured, current_command, enabled_ok, has_legacy_rustfox) = if config_exists {
        match std::fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        {
            Some(val) => match spec.format {
                ConfigFormat::McpServersMap => {
                    let servers = val.get("mcpServers").and_then(|v| v.as_object());
                    let cmd = servers
                        .and_then(|m| m.get("miyo"))
                        .and_then(|s| s.get("command"))
                        .and_then(|c| c.as_str())
                        .map(|s| s.to_string());
                    let configured = servers.map(|m| m.contains_key("miyo")).unwrap_or(false);
                    let legacy = servers.map(|m| m.contains_key("rustfox")).unwrap_or(false);
                    (configured, cmd, true, legacy)
                }
                ConfigFormat::OpenCodeMcp => {
                    let servers = val.get("mcp").and_then(|v| v.as_object());
                    let miyo_obj = servers
                        .and_then(|m| m.get("miyo"))
                        .and_then(|v| v.as_object());
                    let cmd = miyo_obj
                        .and_then(|s| s.get("command"))
                        .and_then(|c| {
                            c.as_array()
                                .and_then(|arr| arr.first())
                                .and_then(|first| first.as_str())
                                .or_else(|| c.as_str())
                        })
                        .map(|s| s.to_string());
                    let enabled = miyo_obj
                        .and_then(|s| s.get("enabled"))
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let is_local = miyo_obj
                        .and_then(|s| s.get("type"))
                        .and_then(|v| v.as_str())
                        == Some("local");
                    let configured = miyo_obj.is_some();
                    let legacy = servers.map(|m| m.contains_key("rustfox")).unwrap_or(false);
                    (configured, cmd, enabled && is_local, legacy)
                }
            },
            None => (false, None, false, false),
        }
    } else {
        (false, None, false, false)
    };

    let command_matches = enabled_ok && current_command.as_deref() == Some(expected_cmd.as_str());

    AgentMcpClientStatus {
        id: spec.id,
        name: spec.name,
        config_path: config_path.display().to_string(),
        detected,
        config_exists,
        miyo_configured,
        command_matches,
        current_command,
        has_legacy_rustfox,
    }
}

fn inspect_skill(home: &Path) -> AgentSkillStatus {
    let agents_dir = home.join(".agents/skills/miyo");
    let agents_skill = agents_dir.join("SKILL.md");
    let claude_dir = home.join(".claude/skills/miyo");
    let claude_skill = claude_dir.join("SKILL.md");

    let agents_content = std::fs::read_to_string(&agents_skill).ok();
    let agents_skill_installed = agents_content.is_some();
    let claude_skill_installed = claude_skill.is_file();
    let up_to_date = agents_content.as_deref() == Some(MIYO_SKILL_MD) && claude_skill_installed;

    let has_legacy_rustfox = home.join(".agents/skills/rustfox").exists()
        || home.join(".claude/skills/rustfox").exists();

    AgentSkillStatus {
        agents_skill_path: agents_skill.display().to_string(),
        agents_skill_installed,
        claude_skill_path: claude_skill.display().to_string(),
        claude_skill_installed,
        up_to_date,
        has_legacy_rustfox,
    }
}

pub(crate) fn inspect_integration_in(
    home: &Path,
    mcp_bin: &Path,
    mcp_bin_exists: bool,
) -> AgentIntegrationStatus {
    let clients = CLIENT_SPECS
        .iter()
        .map(|spec| inspect_client(home, spec, mcp_bin))
        .collect();
    let skill = inspect_skill(home);
    AgentIntegrationStatus {
        mcp_bin_path: mcp_bin.display().to_string(),
        mcp_bin_exists,
        clients,
        skill,
    }
}

fn write_client_mcp_config(
    spec: &ClientSpec,
    config_path: &Path,
    mcp_bin: &Path,
) -> CommandResult<()> {
    if let Some(parent) = config_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            CommandError::with_code(
                CommandErrorCode::Io,
                format!("创建配置目录失败（{}）：{e}", parent.display()),
            )
        })?;
    }

    let mut root = read_json_object_or_empty(config_path)?;
    let cmd = mcp_bin.display().to_string();

    match spec.format {
        ConfigFormat::McpServersMap => {
            let servers_val = root
                .entry("mcpServers".to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            let servers = servers_val.as_object_mut().ok_or_else(|| {
                CommandError::validation(format!(
                    "配置文件 {} 中 mcpServers 不是对象，无法自动写入",
                    config_path.display()
                ))
            })?;
            // 迁移清理旧品牌残留配置。
            servers.remove("rustfox");
            match servers.get_mut("miyo") {
                Some(Value::Object(existing)) => {
                    existing.insert("command".to_string(), Value::String(cmd));
                    existing.remove("args");
                }
                _ => {
                    servers.insert("miyo".to_string(), json!({ "command": cmd }));
                }
            }
        }
        ConfigFormat::OpenCodeMcp => {
            let mcp_val = root
                .entry("mcp".to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            let mcp = mcp_val.as_object_mut().ok_or_else(|| {
                CommandError::validation(format!(
                    "配置文件 {} 中 mcp 不是对象，无法自动写入",
                    config_path.display()
                ))
            })?;
            mcp.remove("rustfox");
            match mcp.get_mut("miyo") {
                Some(Value::Object(existing)) => {
                    existing.insert("type".to_string(), Value::String("local".to_string()));
                    existing.insert("command".to_string(), json!([cmd]));
                    existing.insert("enabled".to_string(), Value::Bool(true));
                }
                _ => {
                    mcp.insert(
                        "miyo".to_string(),
                        json!({
                            "type": "local",
                            "command": [cmd],
                            "enabled": true,
                        }),
                    );
                }
            }
        }
    }

    let mut serialized = serde_json::to_string_pretty(&Value::Object(root)).map_err(|e| {
        CommandError::with_code(CommandErrorCode::Internal, format!("序列化配置失败：{e}"))
    })?;
    serialized.push('\n');

    write_atomic(config_path, serialized.as_bytes())
}

fn write_atomic(path: &Path, data: &[u8]) -> CommandResult<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!(
        ".{}.tmp-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("miyo"),
        std::process::id()
    ));
    std::fs::write(&tmp, data).map_err(|e| {
        CommandError::with_code(
            CommandErrorCode::Io,
            format!("写入配置失败（{}）：{e}", path.display()),
        )
    })?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(CommandError::with_code(
            CommandErrorCode::Io,
            format!("替换配置文件失败（{}）：{e}", path.display()),
        ));
    }
    Ok(())
}

fn remove_path_any(path: &Path) {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || meta.is_file() {
            let _ = std::fs::remove_file(path);
        } else if meta.is_dir() {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

fn install_global_skill(home: &Path) -> CommandResult<()> {
    let agents_miyo_dir = home.join(".agents/skills/miyo");
    std::fs::create_dir_all(&agents_miyo_dir).map_err(|e| {
        CommandError::with_code(
            CommandErrorCode::Io,
            format!("创建 Skill 目录失败（{}）：{e}", agents_miyo_dir.display()),
        )
    })?;
    let agents_skill_md = agents_miyo_dir.join("SKILL.md");
    write_atomic(&agents_skill_md, MIYO_SKILL_MD.as_bytes())?;

    // 清理旧版 rustfox 全局 Skill 残留。
    remove_path_any(&home.join(".agents/skills/rustfox"));
    remove_path_any(&home.join(".claude/skills/rustfox"));
    remove_path_any(&home.join(".config/opencode/skills/rustfox"));

    let claude_skills_dir = home.join(".claude/skills");
    std::fs::create_dir_all(&claude_skills_dir).map_err(|e| {
        CommandError::with_code(
            CommandErrorCode::Io,
            format!(
                "创建 Claude Skill 目录失败（{}）：{e}",
                claude_skills_dir.display()
            ),
        )
    })?;
    let claude_miyo_link = claude_skills_dir.join("miyo");
    remove_path_any(&claude_miyo_link);

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&agents_miyo_dir, &claude_miyo_link).map_err(|e| {
            CommandError::with_code(
                CommandErrorCode::Io,
                format!(
                    "创建 Skill 软链接失败（{} -> {}）：{e}",
                    claude_miyo_link.display(),
                    agents_miyo_dir.display()
                ),
            )
        })?;
    }
    #[cfg(windows)]
    {
        // Windows 非开发者模式可能无 symlink 权限：优先建目录软链，失败则退回复制一份。
        if std::os::windows::fs::symlink_dir(&agents_miyo_dir, &claude_miyo_link).is_err() {
            std::fs::create_dir_all(&claude_miyo_link).map_err(|e| {
                CommandError::with_code(
                    CommandErrorCode::Io,
                    format!(
                        "创建 Claude Skill 目录失败（{}）：{e}",
                        claude_miyo_link.display()
                    ),
                )
            })?;
            write_atomic(&claude_miyo_link.join("SKILL.md"), MIYO_SKILL_MD.as_bytes())?;
        }
    }
    Ok(())
}

pub(crate) fn install_integration_in(
    home: &Path,
    mcp_bin: &Path,
    mcp_bin_exists: bool,
    targets: &[String],
) -> CommandResult<AgentIntegrationStatus> {
    if targets.is_empty() {
        return Err(CommandError::validation("至少选择一个要配置的接入项"));
    }
    for raw in targets {
        match raw.as_str() {
            "skill" => install_global_skill(home)?,
            id => {
                let spec = CLIENT_SPECS
                    .iter()
                    .find(|s| s.id == id)
                    .ok_or_else(|| CommandError::validation(format!("未知接入目标：{id}")))?;
                write_client_mcp_config(spec, &home.join(spec.config_rel), mcp_bin)?;
            }
        }
    }
    Ok(inspect_integration_in(home, mcp_bin, mcp_bin_exists))
}

/// 查询本机 AI 客户端（Cursor / Claude Code）与全局 `miyo` Skill 的接入状态。
#[tauri::command(rename_all = "camelCase")]
pub async fn get_agent_integration_status() -> CommandResult<AgentIntegrationStatus> {
    let home = user_home_dir()?;
    let (mcp_bin, mcp_bin_exists) = resolve_mcp_binary();
    Ok(inspect_integration_in(&home, &mcp_bin, mcp_bin_exists))
}

/// 一键写入 AI 客户端全局 MCP 配置与全局 `miyo` Skill（同时清理旧 `rustfox` 残留）。
#[tauri::command(rename_all = "camelCase")]
pub async fn install_agent_integration(
    targets: Vec<String>,
) -> CommandResult<AgentIntegrationStatus> {
    let home = user_home_dir()?;
    let (mcp_bin, mcp_bin_exists) = resolve_mcp_binary();
    install_integration_in(&home, &mcp_bin, mcp_bin_exists, &targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn install_creates_configs_migrates_rustfox_and_preserves_siblings() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let mcp_bin = home.join("Miyo.app/Contents/MacOS/miyo-mcp");

        // 预置 Cursor（含旧 rustfox + 其它 server）与 Claude Code（含额外顶层字段）
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        std::fs::write(
            home.join(".cursor/mcp.json"),
            r#"{"mcpServers":{"idea":{"command":"idea-mcp"},"rustfox":{"command":"/Applications/RustFox.app/Contents/MacOS/rustfox-mcp"}}}"#,
        )
        .unwrap();
        std::fs::write(
            home.join(".claude.json"),
            r#"{"theme":"dark","mcpServers":{"other":{"command":"other-mcp"}}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".config/opencode")).unwrap();
        std::fs::write(
            home.join(".config/opencode/opencode.json"),
            r#"{"$schema":"https://opencode.ai/config.json","mcp":{"mysql":{"type":"local","command":["npx"],"enabled":true},"rustfox":{"type":"local","command":["/Applications/RustFox.app/Contents/MacOS/rustfox-mcp"],"enabled":true}}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".agents/skills/rustfox")).unwrap();
        std::fs::write(home.join(".agents/skills/rustfox/SKILL.md"), "legacy").unwrap();

        let before = inspect_integration_in(home, &mcp_bin, true);
        let cursor_before = before.clients.iter().find(|c| c.id == "cursor").unwrap();
        assert!(cursor_before.has_legacy_rustfox);
        assert!(!cursor_before.miyo_configured);
        let opencode_before = before.clients.iter().find(|c| c.id == "opencode").unwrap();
        assert!(opencode_before.has_legacy_rustfox);
        assert!(!opencode_before.miyo_configured);
        assert!(before.skill.has_legacy_rustfox);

        let after = install_integration_in(
            home,
            &mcp_bin,
            true,
            &[
                "cursor".to_string(),
                "claude_code".to_string(),
                "opencode".to_string(),
                "skill".to_string(),
            ],
        )
        .unwrap();

        for client in &after.clients {
            assert!(client.miyo_configured);
            assert!(client.command_matches);
            assert!(!client.has_legacy_rustfox);
        }
        assert!(after.skill.agents_skill_installed);
        assert!(after.skill.claude_skill_installed);
        assert!(after.skill.up_to_date);
        assert!(!after.skill.has_legacy_rustfox);

        // 确认未破坏既有其它 server 与 Claude Code 顶层字段
        let cursor_json: Value =
            serde_json::from_str(&std::fs::read_to_string(home.join(".cursor/mcp.json")).unwrap())
                .unwrap();
        assert_eq!(cursor_json["mcpServers"]["idea"]["command"], "idea-mcp");
        assert!(cursor_json["mcpServers"].get("rustfox").is_none());
        assert_eq!(
            cursor_json["mcpServers"]["miyo"]["command"],
            mcp_bin.display().to_string()
        );

        let claude_json: Value =
            serde_json::from_str(&std::fs::read_to_string(home.join(".claude.json")).unwrap())
                .unwrap();
        assert_eq!(claude_json["theme"], "dark");
        assert_eq!(claude_json["mcpServers"]["other"]["command"], "other-mcp");
        assert_eq!(
            claude_json["mcpServers"]["miyo"]["command"],
            mcp_bin.display().to_string()
        );

        let opencode_json: Value = serde_json::from_str(
            &std::fs::read_to_string(home.join(".config/opencode/opencode.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(opencode_json["mcp"]["mysql"]["type"], "local");
        assert!(opencode_json["mcp"].get("rustfox").is_none());
        assert_eq!(opencode_json["mcp"]["miyo"]["type"], "local");
        assert_eq!(opencode_json["mcp"]["miyo"]["enabled"], true);
        assert_eq!(
            opencode_json["mcp"]["miyo"]["command"][0],
            mcp_bin.display().to_string()
        );
    }

    #[test]
    fn refuses_to_overwrite_invalid_json() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        let broken = "{ not valid json // comment";
        std::fs::write(home.join(".cursor/mcp.json"), broken).unwrap();

        let err = install_integration_in(
            home,
            Path::new("/Applications/Miyo.app/Contents/MacOS/miyo-mcp"),
            true,
            &["cursor".to_string()],
        )
        .unwrap_err();
        assert_eq!(err.code, CommandErrorCode::Validation);
        assert_eq!(
            std::fs::read_to_string(home.join(".cursor/mcp.json")).unwrap(),
            broken
        );
    }

    #[test]
    fn status_serializes_camel_case() {
        let status = inspect_integration_in(
            Path::new("/tmp/nonexistent-miyo-home"),
            Path::new("/Applications/Miyo.app/Contents/MacOS/miyo-mcp"),
            false,
        );
        let val = serde_json::to_value(&status).unwrap();
        assert!(val.get("mcpBinPath").is_some());
        assert!(val.get("mcpBinExists").is_some());
        assert!(val["skill"].get("upToDate").is_some());
        assert!(val["clients"][0].get("hasLegacyRustfox").is_some());
    }
}
