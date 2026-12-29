//! GLUE 代码接口：`/jobcode/*`。
//!
//! 官方源码（2.3.1–3.5.0）只有 `GET /jobcode?jobId=`（HTML 页面，内嵌当前源码与
//! 历史版本列表）与 `POST /jobcode/save`；没有 GLUE 历史版本 JSON 接口，也没有
//! 独立回滚接口。本模块从 Admin 页面解析版本历史（仍只走 Admin HTTP API，不访问
//! 数据库），回滚通过 `/jobcode/save` 重新保存历史源码实现，会在 Admin 中生成一条
//! 新的版本记录。页面不提供操作人字段时会返回 `null`，由前端明确标注。

use std::collections::HashMap;

use serde_json::Value;

use crate::api::XxlJobAdminClient;
use crate::error::{ErrorCode, OperationError};

const GLUE_PAGE_MAX_BYTES: usize = 16 * 1024 * 1024;
const GLUE_HISTORY_LIMIT: u32 = 30;

pub struct GlueApi<'a> {
    client: &'a XxlJobAdminClient,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GlueVersion {
    id: i64,
    glue_type: String,
    glue_source: String,
    glue_remark: String,
    add_time: Option<String>,
}

#[derive(Debug)]
struct ParsedHistoryPage {
    versions: Vec<GlueVersion>,
}

impl<'a> GlueApi<'a> {
    pub(crate) fn new(client: &'a XxlJobAdminClient) -> Self {
        Self { client }
    }

    /// 获取 GLUE 源码：官方没有独立 JSON 读取接口，从任务对象中读取。
    pub async fn get(&self, job_id: i64) -> Result<Value, OperationError> {
        let job = self.client.jobs().get(job_id).await?;
        let obj = job.as_object();
        let get = |key: &str| obj.and_then(|o| o.get(key)).cloned().unwrap_or(Value::Null);
        Ok(serde_json::json!({
            "job_id": job_id,
            "glue_type": get("glueType"),
            "glue_source": get("glueSource"),
            "glue_remark": get("glueRemark"),
            "glue_updatetime": get("glueUpdatetime"),
            "job": job,
        }))
    }

    pub async fn save(
        &self,
        id: i64,
        glue_source: &str,
        glue_remark: &str,
    ) -> Result<Value, OperationError> {
        if glue_source.trim().is_empty() {
            return Err(OperationError::invalid("GLUE 源码不能为空"));
        }
        let remark = glue_remark.trim();
        if remark.chars().count() < 4 || remark.chars().count() > 100 {
            return Err(OperationError::invalid(
                "GLUE 备注长度必须在 4-100 字符之间",
            ));
        }
        let fields = vec![
            ("id".to_string(), id.to_string()),
            ("glueSource".to_string(), glue_source.to_string()),
            ("glueRemark".to_string(), remark.to_string()),
        ];
        self.client.post_form_json("jobcode/save", &fields).await
    }

    /// 读取当前源码与历史版本。
    ///
    /// 历史版本由 Admin `/jobcode` 页面解析而来；页面不包含操作人，
    /// 2.4.x 页面也不包含历史条目的保存时间，这些字段保持 `null`。
    pub async fn history(&self, job_id: i64) -> Result<Value, OperationError> {
        let job = self.client.jobs().get(job_id).await?;
        ensure_glue_job(&job)?;
        let page = self.fetch_history_page(job_id).await?;
        Ok(serde_json::json!({
            "job_id": job_id,
            "current": current_snapshot(&job),
            "versions": page.versions.into_iter().map(version_json).collect::<Vec<_>>(),
            "history_limit": GLUE_HISTORY_LIMIT,
            "operator_supported": false,
            "rollback_supported": true,
        }))
    }

    /// 回滚：通过 `/jobcode/save` 重新保存目标历史版本的源码。
    ///
    /// Admin 没有独立回滚接口；保存会生成一条新的历史记录，不会删除后续版本。
    pub async fn rollback(&self, job_id: i64, log_id: i64) -> Result<Value, OperationError> {
        let job = self.client.jobs().get(job_id).await?;
        ensure_glue_job(&job)?;
        let page = self.fetch_history_page(job_id).await?;
        let target = page
            .versions
            .iter()
            .find(|version| version.id == log_id)
            .ok_or_else(|| {
                OperationError::invalid(format!("历史版本 #{log_id} 不存在，可能已被 Admin 清理"))
            })?;
        let current_source = job
            .get("glueSource")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if current_source == target.glue_source {
            return Err(OperationError::invalid("目标版本与当前 GLUE 源码相同"));
        }
        let remark = format!("回滚至历史版本 #{log_id}");
        let result = self.save(job_id, &target.glue_source, &remark).await?;
        Ok(serde_json::json!({
            "job_id": job_id,
            "restored_from": log_id,
            "glue_type": target.glue_type,
            "glue_source": target.glue_source,
            "glue_remark": remark,
            "save_result": result,
        }))
    }

    async fn fetch_history_page(&self, job_id: i64) -> Result<ParsedHistoryPage, OperationError> {
        let relative = format!("jobcode?jobId={job_id}");
        let reply = self
            .client
            .session
            .get_with_limit(&relative, GLUE_PAGE_MAX_BYTES)
            .await?;
        if !(200..300).contains(&reply.status) {
            return Err(super::parse::http_failure(&reply));
        }
        if reply.content_type.contains("application/json") {
            return Err(OperationError::with_code(
                ErrorCode::ApiIncompatible,
                "GLUE 历史页面返回了 JSON，当前 Admin 版本形态与预期不符",
            ));
        }
        let html = String::from_utf8_lossy(&reply.body);
        parse_jobcode_page(&html)
    }
}

fn ensure_glue_job(job: &Value) -> Result<(), OperationError> {
    let glue_type = job
        .get("glueType")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if glue_type.is_empty() || glue_type == "BEAN" || !glue_type.starts_with("GLUE_") {
        return Err(OperationError::invalid(
            "只有 GLUE 类型任务支持源码工作台与版本历史",
        ));
    }
    Ok(())
}

fn current_snapshot(job: &Value) -> Value {
    let get = |key: &str| job.get(key).cloned().unwrap_or(Value::Null);
    serde_json::json!({
        "glue_type": get("glueType"),
        "glue_source": get("glueSource"),
        "glue_remark": get("glueRemark"),
        "glue_updatetime": get("glueUpdatetime"),
    })
}

fn version_json(version: GlueVersion) -> Value {
    serde_json::json!({
        "id": version.id,
        "glue_type": version.glue_type,
        "glue_source": version.glue_source,
        "glue_remark": version.glue_remark,
        "add_time": version.add_time,
        "update_time": Value::Null,
        "operator": Value::Null,
    })
}

fn labels_from_html(html: &str, lower: &str) -> HashMap<i64, (String, String, Option<String>)> {
    let mut labels = HashMap::new();
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find("<a") {
        let start = cursor + rel;
        let Some(tag_end_rel) = lower[start..].find('>') else {
            break;
        };
        let tag_end = start + tag_end_rel;
        let tag = &html[start..=tag_end];
        let version_attr = extract_attr(tag, "version");
        let class_attr = extract_attr(tag, "class").unwrap_or_default();
        let glue_type_attr = extract_attr(tag, "gluetype").unwrap_or_default();
        cursor = tag_end + 1;
        if !class_attr.split_whitespace().any(|c| c == "source_version") {
            continue;
        }
        let Some(version_id) = version_attr
            .as_deref()
            .and_then(|v| v.strip_prefix("version_"))
            .and_then(|id| id.parse::<i64>().ok())
        else {
            continue;
        };
        let Some(close_rel) = lower[cursor..].find("</a>") else {
            break;
        };
        let label_html = &html[tag_end + 1..cursor + close_rel];
        cursor += close_rel + 4;
        let text = collapse_whitespace(&decode_html_entities(&strip_tags(label_html)));
        let (label_time, remark) = split_label(&text);
        labels.insert(version_id, (glue_type_attr, remark, label_time));
    }
    labels
}

fn parse_jobcode_page(html: &str) -> Result<ParsedHistoryPage, OperationError> {
    let lower = html.to_ascii_lowercase();
    let mut textareas: HashMap<String, String> = HashMap::new();
    let mut cursor = 0usize;
    while let Some(rel) = lower[cursor..].find("<textarea") {
        let start = cursor + rel;
        let Some(tag_end_rel) = lower[start..].find('>') else {
            break;
        };
        let tag_end = start + tag_end_rel;
        let tag = &html[start..=tag_end];
        let id = extract_attr(tag, "id").unwrap_or_default();
        cursor = tag_end + 1;
        if !id.starts_with("version_") {
            continue;
        }
        let Some(close_rel) = lower[cursor..].find("</textarea>") else {
            return Err(unparseable_page());
        };
        let body = &html[cursor..cursor + close_rel];
        textareas.insert(id, decode_html_entities(body));
        cursor += close_rel + "</textarea>".len();
    }
    if !textareas.contains_key("version_now") {
        return Err(unparseable_page());
    }
    let labels = labels_from_html(html, &lower);
    let mut versions: Vec<GlueVersion> = textareas
        .into_iter()
        .filter_map(|(id, source)| {
            let version_id = id.strip_prefix("version_")?.parse::<i64>().ok()?;
            let (glue_type, glue_remark, add_time) = labels
                .get(&version_id)
                .cloned()
                .unwrap_or_else(|| (String::new(), String::new(), None));
            Some(GlueVersion {
                id: version_id,
                glue_type,
                glue_source: source,
                glue_remark,
                add_time,
            })
        })
        .collect();
    versions.sort_by_key(|version| std::cmp::Reverse(version.id));
    Ok(ParsedHistoryPage { versions })
}

fn unparseable_page() -> OperationError {
    OperationError::with_code(
        ErrorCode::ApiIncompatible,
        "无法解析 Admin GLUE 页面（可能版本不兼容或权限不足）",
    )
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=\"");
    let start = lower.find(&needle)? + needle.len();
    let end_rel = lower[start..].find('"')?;
    Some(tag[start..start + end_rel].to_string())
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn split_label(label: &str) -> (Option<String>, String) {
    if label.len() >= 19 {
        let bytes = label.as_bytes();
        let digits =
            |range: std::ops::Range<usize>| bytes[range].iter().all(|b| b.is_ascii_digit());
        let looks_like_time = digits(0..4)
            && bytes[4] == b'-'
            && digits(5..7)
            && bytes[7] == b'-'
            && digits(8..10)
            && bytes[10] == b' '
            && digits(11..13)
            && bytes[13] == b':'
            && digits(14..16)
            && bytes[16] == b':'
            && digits(17..19);
        if looks_like_time {
            let time = label[..19].to_string();
            let rest = label[19..]
                .trim_start_matches(|c: char| c == ':' || c == '：' || c.is_whitespace())
                .trim();
            return (Some(time), rest.to_string());
        }
    }
    let remark = if let Some((_, rest)) = label.split_once('：') {
        rest
    } else if let Some((_, rest)) = label.split_once(':') {
        rest
    } else {
        label
    };
    (None, remark.trim().to_string())
}

fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch != '&' {
            out.push(ch);
            continue;
        }
        let rest = &input[idx + 1..];
        let Some(semi) = rest.find(';') else {
            out.push('&');
            continue;
        };
        if semi == 0 || semi > 12 {
            out.push('&');
            continue;
        }
        let entity = &rest[..semi];
        let decoded = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        if let Some(decoded) = decoded {
            out.push(decoded);
            for _ in 0..=semi {
                chars.next();
            }
        } else {
            out.push('&');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{decode_html_entities, parse_jobcode_page};

    const PAGE_V33: &str = r#"
        <ul>
          <li><a href="javascript:;" class="source_version" version="version_now" glueType="GLUE_GROOVY">GLUE 类型： 当前</a></li>
          <textarea id="version_now" style="display:none;" >public class Demo { String s = &quot;a &lt; b&quot;; }</textarea>
          <li>
            <a href="javascript:;" class="source_version" version="version_102" glueType="GLUE_GROOVY">
              2026-12-29 10:00:00： 第二版
            </a>
          </li>
          <textarea id="version_102" style="display:none;" >line1 &amp; line2</textarea>
          <li>
            <a href="javascript:;" class="source_version" version="version_101" glueType="GLUE_GROOVY">
              2026-12-28 09:00:00： 第一版
            </a>
          </li>
          <textarea id="version_101" style="display:none;" >echo first</textarea>
        </ul>
    "#;

    const PAGE_V24: &str = r#"
        <a class="source_version" version="version_now" glueType="GLUE_SHELL">GLUE_SHELL： 当前</a>
        <textarea id="version_now" style="display:none;" >echo now</textarea>
        <a class="source_version" version="version_7" glueType="GLUE_SHELL">GLUE_SHELL： 历史备注</a>
        <textarea id="version_7" style="display:none;" >echo old</textarea>
    "#;

    #[test]
    fn parses_v33_page_with_times_and_escaped_sources() {
        let parsed = parse_jobcode_page(PAGE_V33).expect("parse v33");
        assert_eq!(parsed.versions.len(), 2);
        assert_eq!(parsed.versions[0].id, 102);
        assert_eq!(parsed.versions[0].glue_type, "GLUE_GROOVY");
        assert_eq!(parsed.versions[0].glue_remark, "第二版");
        assert_eq!(
            parsed.versions[0].add_time.as_deref(),
            Some("2026-12-29 10:00:00")
        );
        assert_eq!(parsed.versions[0].glue_source, "line1 & line2");
        assert_eq!(parsed.versions[1].id, 101);
        assert_eq!(parsed.versions[1].glue_source, "echo first");
    }

    #[test]
    fn parses_v24_page_without_times() {
        let parsed = parse_jobcode_page(PAGE_V24).expect("parse v24");
        assert_eq!(parsed.versions.len(), 1);
        assert_eq!(parsed.versions[0].id, 7);
        assert_eq!(parsed.versions[0].glue_type, "GLUE_SHELL");
        assert_eq!(parsed.versions[0].glue_remark, "历史备注");
        assert_eq!(parsed.versions[0].add_time, None);
        assert_eq!(parsed.versions[0].glue_source, "echo old");
    }

    #[test]
    fn rejects_page_without_current_source_marker() {
        let err = parse_jobcode_page("<html>login</html>").expect_err("must fail");
        assert_eq!(err.code, crate::error::ErrorCode::ApiIncompatible);
    }

    #[test]
    fn decodes_named_and_numeric_entities() {
        assert_eq!(
            decode_html_entities("a &lt; b &amp;&amp; c &#39;x&#x27; &quot;q&quot;"),
            "a < b && c 'x' \"q\""
        );
        assert_eq!(
            decode_html_entities("unknown &foo; stays"),
            "unknown &foo; stays"
        );
    }
}
