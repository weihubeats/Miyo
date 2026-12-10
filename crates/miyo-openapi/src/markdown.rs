//! Markdown 文档导出（M10）。

use std::collections::HashMap;

use chrono::Utc;
use miyo_core::model::{AuthSpec, BodySpec, Endpoint, Folder, KeyValue, ResponseExample};
use uuid::Uuid;

/// 将一组接口导出为 Markdown 文档（不按文件夹分组）。
pub fn export_markdown(
    project_name: &str,
    endpoints: &[Endpoint],
    examples_by_endpoint: &HashMap<Uuid, Vec<ResponseExample>>,
) -> String {
    export_markdown_with_folders(project_name, endpoints, examples_by_endpoint, &[])
}

/// 整个项目导出：有文件夹时按目录分组，并在文首给目录。
pub fn export_markdown_with_folders(
    project_name: &str,
    endpoints: &[Endpoint],
    examples_by_endpoint: &HashMap<Uuid, Vec<ResponseExample>>,
    folders: &[Folder],
) -> String {
    let included: Vec<&Endpoint> = endpoints.iter().filter(|ep| !ep.method.is_java()).collect();
    let mut out = String::with_capacity(4096);
    out.push_str(&format!("# {project_name}\n"));
    out.push_str(&format!(
        "- 导出时间：{}\n",
        Utc::now().format("%Y-%m-%d %H:%M:%S")
    ));
    out.push_str(&format!("- 共 {} 个接口\n\n", included.len()));

    if !grouped(&included, folders) {
        for (idx, ep) in included.iter().enumerate() {
            write_endpoint(&mut out, idx + 1, ep, examples_by_endpoint, 2);
        }
        return out;
    }

    let sections = folder_sections(&included, folders);
    out.push_str("## 目录\n\n");
    for section in &sections {
        out.push_str(&format!("- {}\n", section.title));
        for ep in &section.endpoints {
            out.push_str(&format!(
                "  - {} {} {}\n",
                ep.method.as_str(),
                ep.path,
                display_name(ep)
            ));
        }
    }
    out.push('\n');

    let mut idx = 1usize;
    for section in &sections {
        out.push_str(&format!("## {}\n\n", section.title));
        for ep in &section.endpoints {
            write_endpoint(&mut out, idx, ep, examples_by_endpoint, 3);
            idx += 1;
        }
    }
    out
}

fn grouped(endpoints: &[&Endpoint], folders: &[Folder]) -> bool {
    !folders.is_empty() || endpoints.iter().any(|ep| ep.folder_id.is_some())
}

struct Section<'a> {
    title: String,
    endpoints: Vec<&'a Endpoint>,
}

fn folder_sections<'a>(endpoints: &[&'a Endpoint], folders: &[Folder]) -> Vec<Section<'a>> {
    let by_id: HashMap<Uuid, &Folder> = folders.iter().map(|f| (f.id, f)).collect();
    let mut by_folder: HashMap<Option<Uuid>, Vec<&Endpoint>> = HashMap::new();
    for ep in endpoints {
        let key = ep.folder_id.filter(|id| by_id.contains_key(id));
        by_folder.entry(key).or_default().push(*ep);
    }
    for list in by_folder.values_mut() {
        list.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(a.name.cmp(&b.name)));
    }

    let mut sections = Vec::new();
    if let Some(root) = by_folder.get(&None).filter(|eps| !eps.is_empty()) {
        sections.push(Section {
            title: "项目根".to_string(),
            endpoints: root.clone(),
        });
    }
    let mut children: HashMap<Option<Uuid>, Vec<&Folder>> = HashMap::new();
    for folder in folders {
        children.entry(folder.parent_id).or_default().push(folder);
    }
    for list in children.values_mut() {
        list.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(a.name.cmp(&b.name)));
    }
    fn walk<'a>(
        parent: Option<Uuid>,
        by_id: &HashMap<Uuid, &Folder>,
        by_folder: &HashMap<Option<Uuid>, Vec<&'a Endpoint>>,
        children: &HashMap<Option<Uuid>, Vec<&Folder>>,
        guard: &mut Vec<Uuid>,
        out: &mut Vec<Section<'a>>,
    ) {
        for folder in children.get(&parent).into_iter().flatten() {
            if guard.contains(&folder.id) {
                continue;
            }
            guard.push(folder.id);
            if let Some(eps) = by_folder
                .get(&Some(folder.id))
                .filter(|eps| !eps.is_empty())
            {
                out.push(Section {
                    title: folder_title(folder.id, by_id),
                    endpoints: eps.clone(),
                });
            }
            walk(Some(folder.id), by_id, by_folder, children, guard, out);
            guard.pop();
        }
    }
    let mut guard = Vec::new();
    walk(
        None,
        &by_id,
        &by_folder,
        &children,
        &mut guard,
        &mut sections,
    );
    sections
}

fn folder_title(id: Uuid, by_id: &HashMap<Uuid, &Folder>) -> String {
    let mut names = Vec::new();
    let mut cur = Some(id);
    let mut seen = Vec::new();
    while let Some(id) = cur {
        if seen.contains(&id) {
            break;
        }
        seen.push(id);
        let Some(folder) = by_id.get(&id) else { break };
        names.push(folder.name.replace(['\n', '\r'], " "));
        cur = folder.parent_id;
    }
    names.reverse();
    names.join(" / ")
}

fn display_name(ep: &Endpoint) -> String {
    if ep.name.trim().is_empty() {
        "未命名接口".to_string()
    } else {
        ep.name.clone()
    }
}

fn write_endpoint(
    out: &mut String,
    idx: usize,
    ep: &Endpoint,
    examples_by_endpoint: &HashMap<Uuid, Vec<ResponseExample>>,
    level: usize,
) {
    let hashes = "#".repeat(level);
    out.push_str(&format!(
        "{hashes} {idx}. {}（{} {}）\n\n",
        display_name(ep),
        ep.method.as_str(),
        ep.path
    ));
    if !ep.description.is_empty() {
        out.push_str(&format!("{} 描述\n\n", "#".repeat(level + 1)));
        out.push_str(&ep.description);
        out.push_str("\n\n");
    }
    write_kv_section(out, "路径参数", &ep.request.path_variables, level);
    write_kv_section(out, "参数", &ep.request.params, level);
    write_kv_section(out, "请求头", &ep.request.headers, level);

    match &ep.request.auth {
        AuthSpec::None => {}
        AuthSpec::Bearer { token } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!("- Bearer Token：`{token}`\n\n"));
        }
        AuthSpec::Basic { username, password } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!("- Basic Auth：`{username}` / `{password}`\n\n"));
        }
        AuthSpec::ApiKey {
            key,
            value,
            location,
        } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!(
                "- API Key：`{key}`（{}内）值 `{value}`\n\n",
                if *location == miyo_core::model::ApiKeyLocation::Header {
                    "Header"
                } else {
                    "Query"
                }
            ));
        }
        AuthSpec::OAuth2 { .. } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str("- OAuth 2.0：授权码流（Bearer Token）\n\n");
        }
        AuthSpec::Digest { username, .. } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!("- Digest 认证：`{username}`\n\n"));
        }
        AuthSpec::Hawk { key_id, .. } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!("- Hawk 认证：id `{key_id}`\n\n"));
        }
        AuthSpec::AwsV4 {
            access_key,
            region,
            service,
            ..
        } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!(
                "- AWS Signature V4：`{access_key}` / `{region}` / `{service}`\n\n"
            ));
        }
        AuthSpec::Hmac { access_key, .. } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!("- HMAC (AK-SK)：`{access_key}`\n\n"));
        }
        AuthSpec::DynamicSignature { config } => {
            out.push_str(&format!("{} 认证\n\n", "#".repeat(level + 1)));
            out.push_str(&format!(
                "- 动态签名：Key `{}`，算法 `{:?}` / 编码 `{:?}`，签名头 `{}`\n\n",
                config.app_key, config.algorithm, config.encoding, config.sig_header
            ));
        }
    }

    let body_text = match &ep.request.body {
        BodySpec::Json { raw } | BodySpec::Text { raw } => Some(raw.as_str()),
        BodySpec::UrlEncoded { fields } => {
            if fields.is_empty() {
                None
            } else {
                let lines: Vec<String> = fields
                    .iter()
                    .filter(|kv| kv.enabled)
                    .map(|kv| format!("{}={}", kv.key, kv.value))
                    .collect();
                let joined = format!(
                    "表单（application/x-www-form-urlencoded）：\n\n```\n{}\n```",
                    lines.join("\n")
                );
                out.push_str(&format!("{} 请求体\n\n", "#".repeat(level + 1)));
                out.push_str(&joined);
                out.push_str("\n\n");
                None
            }
        }
        BodySpec::None => None,
        BodySpec::Multipart { .. } => None,
        BodySpec::Binary { .. } => None,
        BodySpec::Grpc { spec } => {
            out.push_str(&format!("{} 请求体（gRPC）\n\n", "#".repeat(level + 1)));
            out.push_str(&format!(
                "- 服务：`{}`\n- 方法：`{}`\n- TLS：{}\n\n",
                spec.service,
                spec.method,
                if spec.use_tls { "是" } else { "否" }
            ));
            let message = spec.message.trim();
            if !message.is_empty() && message != "{}" {
                out.push_str(&format!("```json\n{message}\n```\n\n"));
            }
            None
        }
        BodySpec::GraphQL { spec } => {
            out.push_str(&format!("{} 请求体（GraphQL）\n\n", "#".repeat(level + 1)));
            out.push_str(&format!("```graphql\n{}\n```\n\n", spec.query));
            let trimmed = spec.variables.trim();
            if !trimmed.is_empty() && trimmed != "{}" {
                out.push_str(&format!("**变量：**\n\n```json\n{trimmed}\n```\n\n"));
            }
            None
        }
    };
    if let Some(raw) = body_text {
        out.push_str(&format!("{} 请求体\n\n```json\n", "#".repeat(level + 1)));
        out.push_str(raw);
        out.push_str("\n```\n\n");
    }

    out.push_str(&format!("{} 响应示例\n\n", "#".repeat(level + 1)));
    let examples = examples_by_endpoint.get(&ep.id);
    match examples {
        Some(list) if !list.is_empty() => {
            for ex in list {
                out.push_str(&format!(
                    "**{status} - {name}**\n\n",
                    status = ex.status,
                    name = ex.name
                ));
                if !ex.content_type.is_empty() {
                    out.push_str(&format!("- Content-Type：`{}`\n\n", ex.content_type));
                }
                out.push_str("```json\n");
                out.push_str(&ex.body);
                out.push_str("\n```\n\n");
            }
        }
        _ => {
            out.push_str("（无）\n\n");
        }
    }
}

fn write_kv_section(out: &mut String, title: &str, rows: &[KeyValue], level: usize) {
    if rows.is_empty() {
        return;
    }
    out.push_str(&format!("{} {title}\n\n", "#".repeat(level + 1)));
    out.push_str("| 名称 | 值 | 描述 | 启用 |\n|---|---|---|---|\n");
    for kv in rows {
        out.push_str(&kv_line(kv));
    }
    out.push('\n');
}

fn kv_line(kv: &KeyValue) -> String {
    let desc = if kv.description.is_empty() {
        "-".to_string()
    } else {
        kv.description.clone()
    };
    format!(
        "| {} | {} | {} | {} |\n",
        kv.key.replace('|', "\\|"),
        kv.value.replace('|', "\\|"),
        desc.replace('|', "\\|"),
        if kv.enabled { "是" } else { "否" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use miyo_core::model::{EndpointStatus, HttpMethod, RequestSpec};
    use uuid::Uuid;

    fn ep(name: &str) -> Endpoint {
        let mut request = RequestSpec::default();
        request.params.push(KeyValue::new("id", "1"));
        request.headers.push(KeyValue::new("X-Token", "abc"));
        request.body = BodySpec::Json {
            raw: "{\"a\":1}".into(),
        };
        Endpoint {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            folder_id: None,
            name: name.to_string(),
            method: HttpMethod::GET,
            path: "/api/users/{id}".into(),
            description: "获取用户".into(),
            status: EndpointStatus::Developing,
            sort_order: 0,
            request,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn markdown_basic_structure() {
        let ep = ep("用户列表");
        let mut map = HashMap::new();
        let r = ResponseExample {
            id: Uuid::new_v4(),
            endpoint_id: ep.id,
            name: "成功".into(),
            status: 200,
            headers: HashMap::new(),
            body: r#"{"id":1}"#.into(),
            content_type: "application/json".into(),
            docs: HashMap::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        map.insert(ep.id, vec![r]);
        let md = export_markdown("测试项目", &[ep], &map);
        assert!(md.starts_with("# 测试项目\n"));
        assert!(md.contains("## 1. 用户列表（GET /api/users/{id}）"));
        assert!(md.contains("### 参数"));
        assert!(md.contains("| id | 1 | - | 是 |"));
        assert!(md.contains("X-Token"));
        assert!(md.contains("```json"));
        assert!(md.contains("200 - 成功"));
    }

    #[test]
    fn markdown_without_examples() {
        let ep = ep("空示例");
        let md = export_markdown("P", &[ep], &HashMap::new());
        assert!(md.contains("（无）"));
    }

    #[test]
    fn markdown_groups_whole_project_by_folder() {
        let project_id = Uuid::new_v4();
        let now = Utc::now();
        let pay = Folder {
            id: Uuid::new_v4(),
            project_id,
            parent_id: None,
            name: "支付".into(),
            sort_order: 0,
            created_at: now,
            updated_at: now,
        };
        let orders = Folder {
            id: Uuid::new_v4(),
            project_id,
            parent_id: Some(pay.id),
            name: "订单".into(),
            sort_order: 0,
            created_at: now,
            updated_at: now,
        };
        let mut root = ep("健康检查");
        root.project_id = project_id;
        root.sort_order = 0;
        root.path = "/health".into();
        let mut nested = ep("创建订单");
        nested.project_id = project_id;
        nested.folder_id = Some(orders.id);
        nested.method = HttpMethod::POST;
        nested.path = "/orders".into();
        nested.sort_order = 0;

        let md = export_markdown_with_folders(
            "商城",
            &[nested.clone(), root.clone()],
            &HashMap::new(),
            &[orders, pay],
        );
        assert!(md.contains("- 共 2 个接口"));
        assert!(md.contains("## 目录"));
        assert!(md.contains("- 项目根"));
        assert!(md.contains("GET /health 健康检查"));
        let root_at = md.find("## 项目根").expect("root section");
        let folder_at = md.find("## 支付 / 订单").expect("folder section");
        assert!(root_at < folder_at);
        assert!(md.contains("### 1. 健康检查（GET /health）"));
        assert!(md.contains("### 2. 创建订单（POST /orders）"));
    }
}
