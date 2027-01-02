use super::*;

/// 名称唯一、Schema 可解析且为 object、元数据自洽（只读 ↔ 无副作用等）。
#[test]
fn registry_is_well_formed() {
    let mut seen = std::collections::HashSet::new();
    for meta in TOOL_META {
        assert!(seen.insert(meta.name), "工具名重复：{}", meta.name);
        let (_, schema) =
            tool_schema(meta.name).unwrap_or_else(|| panic!("{} 缺 Schema", meta.name));
        assert_eq!(
            schema["type"], "object",
            "{} Schema 顶层必须是 object",
            meta.name
        );
        // 元数据自洽
        assert_eq!(
            meta.destructive,
            meta.permission == PermissionLevel::Destructive,
            "{} 的 destructive 标记须与权限等级一致",
            meta.name
        );
        if meta.read_only {
            assert!(!meta.side_effects, "{} 只读不应有副作用", meta.name);
        }
        if meta.open_world {
            assert!(
                meta.permission == PermissionLevel::NetworkExecute
                    || meta.permission == PermissionLevel::Execute,
                "{} 联网工具权限应为 network_execute / execute",
                meta.name
            );
        }
    }
    // 描述 / Schema 表不得多出未注册项
    for (name, _, _) in TOOL_SCHEMA {
        assert!(tool_meta(name).is_some(), "Schema 表多出未注册工具：{name}");
    }
    // Schema 来源两份：手写表 + args.rs 生成表（单源试点），合计须覆盖全部工具
    assert_eq!(
        TOOL_META.len(),
        TOOL_SCHEMA.len() + crate::args::generated_tool_schemas().len(),
        "工具数应等于手写 Schema 数 + 生成 Schema 数"
    );
}

/// 权限矩阵：高风险等级默认关闭的含义 —— 删除类必须是 Destructive、
/// 自由网络请求必须是 NetworkExecute；Execute 与 NetworkExecute 分离。
#[test]
fn permission_matrix_is_risk_separated() {
    let level = |n: &str| tool_meta(n).unwrap().permission;
    assert_eq!(level("send_endpoint"), PermissionLevel::NetworkExecute);
    assert_eq!(level("run_scenario"), PermissionLevel::Execute);
    assert_eq!(level("run_test_case"), PermissionLevel::Execute);
    assert_eq!(level("delete_scenario"), PermissionLevel::Destructive);
    assert_eq!(level("delete_test_case"), PermissionLevel::Destructive);
    assert_eq!(level("list_projects"), PermissionLevel::Read);
    assert_eq!(level("save_curl"), PermissionLevel::Write);
    // 只读清单不得包含执行 / 网络 / 破坏权限
    for meta in TOOL_META.iter().filter(|m| m.read_only) {
        assert_eq!(meta.permission, PermissionLevel::Read, "{}", meta.name);
    }
}

/// tools/list 生成：字段齐全、注解与元数据一致。
#[test]
fn tool_definitions_json_matches_meta() {
    let defs = tool_definitions_json();
    assert_eq!(defs.len(), TOOL_META.len());
    for d in &defs {
        let name = d["name"].as_str().unwrap();
        let meta = tool_meta(name).unwrap();
        assert!(
            d["description"].as_str().unwrap().len() > 10,
            "{name} 描述过短"
        );
        assert_eq!(d["annotations"]["readOnlyHint"], meta.read_only);
        assert_eq!(d["annotations"]["destructiveHint"], meta.destructive);
        assert_eq!(d["x-miyo"]["permission"], meta.permission.as_str());
        assert_eq!(d["x-miyo"]["timeoutMs"], meta.timeout_ms);
        assert_eq!(d["x-miyo"]["concurrent"], meta.concurrent);
    }
}
