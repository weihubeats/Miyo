//! Postman Collection v2.1 导入（M12）。
//!
//! 支持 item 目录递归（→ 文件夹）、url 对象 / 字符串、
//! header / query（disabled → 停用）、body（raw / urlencoded /
//! formdata）、collection / request 级 auth（basic / bearer / apikey）、
//! response 数组 → 响应示例。

use std::collections::HashMap;

use miyo_core::model::{
    ApiKeyLocation, AuthSpec, BodySpec, HttpMethod, KeyValue, MultipartField, MultipartValueType,
    RequestSpec,
};
use miyo_core::AppError;
use serde_json::Value;

use crate::import::{parse_value, ImportedEndpoint, ImportedExample};

/// 导入 Postman 集合 v2.1，返回待落库的接口列表。
pub fn import_postman(text: &str) -> Result<Vec<ImportedEndpoint>, AppError> {
    let doc = parse_value(text)?;
    let root = doc
        .as_object()
        .ok_or_else(|| AppError::Validation("Postman 集合根节点不是对象".to_string()))?;
    if !root.contains_key("item") {
        return Err(AppError::Validation(
            "不是有效的 Postman 集合（缺少 item 列表）".to_string(),
        ));
    }
    let schema = root
        .get("info")
        .and_then(|i| i.get("schema"))
        .and_then(|s| s.as_str())
        .unwrap_or_default();
    if !schema.contains("postman") {
        return Err(AppError::Validation(
            "不是有效的 Postman 集合 v2.1（info.schema 缺失）".to_string(),
        ));
    }

    let collection_auth = parse_auth(root.get("auth"));
    let mut out = Vec::new();
    let items = root
        .get("item")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut path: Vec<String> = Vec::new();
    for item in items {
        walk_items(item, &mut path, &collection_auth, &mut out);
    }
    Ok(out)
}

/// 递归 item 树：分组入栈（保留完整嵌套路径）、请求出栈打包。
///
/// 早期实现只记「一级分组」（`folder_hint`），`A/B/C/reqA` 导入后变成
/// `A/reqA`，深层目录全部丢失（issue #242）；现在把整条路径带到接口上，
/// 由前端逐级复用 / 新建文件夹。
fn walk_items(
    item: Value,
    path: &mut Vec<String>,
    collection_auth: &Option<AuthSpec>,
    out: &mut Vec<ImportedEndpoint>,
) {
    let Some(obj) = item.as_object() else {
        return;
    };
    let name = obj
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(children) = obj.get("item").and_then(|v| v.as_array()) {
        // 分组 → 路径入栈，处理完子节点再出栈（兄弟分组互不影响）。
        let grouped = !name.trim().is_empty();
        if grouped {
            path.push(name.clone());
        }
        for child in children.clone() {
            walk_items(child, path, collection_auth, out);
        }
        if grouped {
            path.pop();
        }
        return;
    }
    let Some(request) = obj.get("request") else {
        return;
    };
    let req_name = obj
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if let Some(ep) = map_request(&req_name, request, path.clone(), collection_auth, obj) {
        out.push(ep);
    }
}

/// 从 Postman raw URL 取出落库路径，并拆出查询参数。
///
/// 带 scheme 的地址保留主机（`https://baidu.com/sddsd`）。集合里各请求域名不同
/// 时，砍成相对路径会全部落到共用前缀 `http://localhost`，改一条的域名会串到
/// 其他请求（issue #234）。没有 scheme 的仍取第一个 `/` 之后的相对路径。
fn split_request_url(raw: &str) -> (String, Vec<(String, String)>) {
    let raw = raw.trim();
    let before_frag = raw.split_once('#').map(|(a, _)| a).unwrap_or(raw);
    let (base, query) = before_frag.split_once('?').unwrap_or((before_frag, ""));
    let pairs = if query.is_empty() {
        Vec::new()
    } else {
        query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                (decode_query_component(key), decode_query_component(value))
            })
            .filter(|(key, _)| !key.is_empty())
            .collect()
    };
    if base.is_empty() {
        return ("/".to_string(), pairs);
    }
    let path = if let Some(rest) = base
        .strip_prefix("https://")
        .or_else(|| base.strip_prefix("http://"))
        .or_else(|| base.strip_prefix("wss://"))
        .or_else(|| base.strip_prefix("ws://"))
    {
        if rest.is_empty() || rest.starts_with('/') {
            "/".to_string()
        } else if rest.contains('/') {
            base.to_string()
        } else {
            format!("{base}/")
        }
    } else {
        match base.find('/') {
            Some(i) => base[i..].to_string(),
            None => "/".to_string(),
        }
    };
    (path, pairs)
}

/// `application/x-www-form-urlencoded` 的 query 组件：`+` 与 `%XX` 还原。
fn decode_query_component(raw: &str) -> String {
    let replaced = raw.replace('+', " ");
    let bytes = replaced.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &replaced[i + 1..i + 3];
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or(replaced)
}

fn map_request(
    item_name: &str,
    request: &Value,
    folder_path: Vec<String>,
    collection_auth: &Option<AuthSpec>,
    parent: &serde_json::Map<String, Value>,
) -> Option<ImportedEndpoint> {
    let req = request.as_object()?;
    let method = req
        .get("method")
        .and_then(|x| x.as_str())
        .unwrap_or("GET")
        .parse::<HttpMethod>()
        .ok()?;

    // URL：字符串或对象。
    let url_val = req.get("url");
    let mut params = Vec::new();
    let mut raw_path = String::new();
    match url_val {
        Some(Value::String(s)) => raw_path = s.clone(),
        Some(Value::Object(url_obj)) => {
            raw_path = url_obj
                .get("raw")
                .and_then(|x| x.as_str())
                .map(|x| x.to_string())
                .unwrap_or_default();
            if let Some(query) = url_obj.get("query").and_then(|v| v.as_array()) {
                for q in query {
                    let Some(q) = q.as_object() else {
                        continue;
                    };
                    params.push(KeyValue {
                        key: q
                            .get("key")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                        value: q
                            .get("value")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                        enabled: !q.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false),
                        description: q
                            .get("description")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                        field_type: Default::default(),
                        required: true,
                        example: q
                            .get("value")
                            .and_then(|x| x.as_str())
                            .unwrap_or("")
                            .to_string(),
                    });
                }
            }
        }
        _ => {}
    }
    if raw_path.is_empty() {
        return None;
    }

    let mut headers = Vec::new();
    if let Some(hs) = req.get("header").and_then(|v| v.as_array()) {
        for h in hs {
            let Some(h) = h.as_object() else {
                continue;
            };
            headers.push(KeyValue {
                key: h
                    .get("key")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                value: h
                    .get("value")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                enabled: !h.get("disabled").and_then(|x| x.as_bool()).unwrap_or(false),
                description: h
                    .get("description")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                field_type: Default::default(),
                required: true,
                example: String::new(),
            });
        }
    }

    let body = parse_body(req.get("body"));

    let auth = parse_auth(req.get("auth"))
        .or_else(|| collection_auth.clone())
        .unwrap_or(AuthSpec::None);

    let description = req
        .get("description")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    // 响应示例。
    let mut examples = Vec::new();
    if let Some(responses) = parent.get("response").and_then(|v| v.as_array()) {
        for r in responses {
            let Some(r) = r.as_object() else {
                continue;
            };
            let status = r
                .get("code")
                .and_then(|x| x.as_u64())
                .map(|x| x as u16)
                .unwrap_or(200);
            let content_type = r
                .get("header")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter().find_map(|h| {
                        let h = h.as_object()?;
                        let k = h.get("key").and_then(|x| x.as_str())?;
                        if k.eq_ignore_ascii_case("content-type") {
                            h.get("value")
                                .and_then(|x| x.as_str())
                                .map(|x| x.to_string())
                        } else {
                            None
                        }
                    })
                })
                .or_else(|| {
                    r.get("_postman_previewlanguage")
                        .and_then(|x| x.as_str())
                        .map(|x| {
                            if x.contains("html") {
                                "text/html".to_string()
                            } else {
                                "application/json".to_string()
                            }
                        })
                })
                .unwrap_or_else(|| "application/json".to_string());
            let name = r
                .get("name")
                .and_then(|x| x.as_str())
                .map(|x| x.to_string())
                .unwrap_or_else(|| format!("响应 {status}"));
            let body = r
                .get("body")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            examples.push(ImportedExample {
                name,
                status,
                content_type,
                headers: HashMap::new(),
                body,
            });
        }
    }

    let (path, query_from_raw) = split_request_url(&raw_path);
    // 字符串形态的 URL 没有 query 数组，查询要从 raw 里拆出来，否则 `?q=1` 被丢掉。
    if params.is_empty() {
        for (key, value) in query_from_raw {
            params.push(KeyValue {
                key,
                value: value.clone(),
                enabled: true,
                description: String::new(),
                field_type: Default::default(),
                required: true,
                example: value,
            });
        }
    }

    Some(ImportedEndpoint {
        name: if item_name.is_empty() {
            format!("{method} {path}")
        } else {
            item_name.to_string()
        },
        method,
        path,
        description,
        request: RequestSpec {
            params,
            headers,
            path_variables: Vec::new(),
            auth,
            body,
            ..Default::default()
        },
        examples,
        folder_path,
    })
}

fn parse_body(body: Option<&Value>) -> BodySpec {
    let Some(body) = body.and_then(|b| b.as_object()) else {
        return BodySpec::None;
    };
    let mode = body.get("mode").and_then(|x| x.as_str()).unwrap_or("");
    match mode {
        "raw" => {
            let raw = body
                .get("raw")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let lang = body
                .get("options")
                .and_then(|o| o.get("raw"))
                .and_then(|r| r.get("language"))
                .and_then(|l| l.as_str())
                .unwrap_or("json");
            if lang.contains("json") {
                BodySpec::Json { raw }
            } else if lang == "xml" || lang == "html" || lang == "text" {
                BodySpec::Text { raw }
            } else {
                BodySpec::Json { raw }
            }
        }
        "urlencoded" => {
            let fields = body
                .get("urlencoded")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| {
                            let f = f.as_object()?;
                            Some(KeyValue {
                                key: f
                                    .get("key")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                value: f
                                    .get("value")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                enabled: !f
                                    .get("disabled")
                                    .and_then(|x| x.as_bool())
                                    .unwrap_or(false),
                                description: f
                                    .get("description")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                field_type: Default::default(),
                                required: true,
                                example: String::new(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            BodySpec::UrlEncoded { fields }
        }
        "formdata" => {
            let fields = body
                .get("formdata")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|f| {
                            let f = f.as_object()?;
                            let value_type =
                                if f.get("type").and_then(|x| x.as_str()) == Some("file") {
                                    MultipartValueType::FilePath
                                } else {
                                    MultipartValueType::Text
                                };
                            Some(MultipartField {
                                key: f
                                    .get("key")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                value: f
                                    .get("value")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                value_type,
                                enabled: !f
                                    .get("disabled")
                                    .and_then(|x| x.as_bool())
                                    .unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            BodySpec::Multipart { fields }
        }
        "file" => BodySpec::Text {
            raw: body
                .get("file")
                .and_then(|f| f.get("src"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
        },
        _ => BodySpec::None,
    }
}

fn parse_auth(auth: Option<&Value>) -> Option<AuthSpec> {
    let obj = auth?.as_object()?;
    let ty = obj.get("type").and_then(|x| x.as_str()).unwrap_or("noauth");
    let arr = obj.get(ty).and_then(|v| v.as_array());
    let cred = |name: &str| -> String {
        arr.and_then(|arr| {
            arr.iter().find_map(|k| {
                let k = k.as_object()?;
                if k.get("key").and_then(|x| x.as_str()) == Some(name) {
                    k.get("value")
                        .and_then(|x| x.as_str())
                        .map(|x| x.to_string())
                } else {
                    None
                }
            })
        })
        .unwrap_or_default()
    };
    match ty {
        "basic" => Some(AuthSpec::Basic {
            username: cred("username"),
            password: cred("password"),
        }),
        "bearer" => Some(AuthSpec::Bearer {
            token: cred("token"),
        }),
        "apikey" => Some(AuthSpec::ApiKey {
            key: cred("key"),
            value: cred("value"),
            location: if cred("in") == "header" {
                ApiKeyLocation::Header
            } else {
                ApiKeyLocation::Query
            },
        }),
        "digest" => Some(AuthSpec::Digest {
            username: cred("username"),
            password: cred("password"),
        }),
        "hawk" => Some(AuthSpec::Hawk {
            key_id: cred("authId"),
            key: cred("authKey"),
        }),
        "awsv4" => Some(AuthSpec::AwsV4 {
            access_key: cred("accessKey"),
            secret_key: cred("secretKey"),
            region: cred("region"),
            service: cred("service"),
            session_token: Some(cred("sessionToken")).filter(|s| !s.is_empty()),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLLECTION: &str = r#"{
      "info": {
        "name": "Demo",
        "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
      },
      "auth": {
        "type": "bearer",
        "bearer": [{ "key": "token", "value": "abc123" }]
      },
      "item": [
        {
          "name": "用户管理",
          "item": [
            {
              "name": "获取用户",
              "request": {
                "method": "GET",
                "header": [{ "key": "Accept", "value": "application/json" }],
                "url": {
                  "raw": "https://api.example.com/users/{{uid}}?verbose=1&expand=0",
                  "host": ["api.example.com"],
                  "path": ["users", "{{uid}}"],
                  "query": [
                    { "key": "verbose", "value": "1" },
                    { "key": "expand", "value": "0", "disabled": true }
                  ]
                },
                "auth": {
                  "type": "apikey",
                  "apikey": [
                    { "key": "key", "value": "X-API-Key", "type": "string" },
                    { "key": "value", "value": "k1", "type": "string" },
                    { "key": "in", "value": "header", "type": "string" }
                  ]
                },
                "description": "获取用户信息"
              },
              "response": [
                {
                  "name": "成功",
                  "code": 200,
                  "header": [{ "key": "Content-Type", "value": "application/json" }],
                  "body": "{\"ok\":true}"
                }
              ]
            }
          ]
        },
        {
          "name": "登录",
          "request": {
            "method": "POST",
            "body": {
              "mode": "urlencoded",
              "urlencoded": [{ "key": "u", "value": "admin" }]
            },
            "url": "https://api.example.com/login"
          }
        }
      ]
    }"#;

    #[test]
    fn rejects_non_postman_docs() {
        assert!(import_postman(r#"{"item":[]}"#).is_err());
        assert!(import_postman("nonsense").is_err());
    }

    #[test]
    fn folder_recursion_and_url_mapping() {
        let list = import_postman(COLLECTION).unwrap();
        assert_eq!(list.len(), 2);

        let get = list.iter().find(|e| e.method.to_string() == "GET").unwrap();
        assert_eq!(get.folder_path, vec!["用户管理".to_string()]);
        assert_eq!(get.path, "https://api.example.com/users/{{uid}}");
        assert_eq!(get.name, "获取用户");
        assert_eq!(get.request.params.len(), 2);
        assert!(get.request.params[0].enabled);
        assert!(!get.request.params[1].enabled);
        assert_eq!(get.request.headers[0].key, "Accept");
        assert_eq!(get.description, "获取用户信息");
        assert_eq!(get.examples.len(), 1);
        assert_eq!(get.examples[0].status, 200);
        assert_eq!(get.examples[0].content_type, "application/json");
        assert!(get.examples[0].body.contains("ok"));
    }

    /// 回归（issue #242）：Postman 的多级目录必须整条保留，不能拍平成一级。
    #[test]
    fn nested_folders_keep_full_path() {
        let doc = r#"{
          "info": {
            "name": "nested",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
          },
          "item": [
            {
              "name": "A",
              "item": [
                {
                  "name": "B",
                  "item": [
                    {
                      "name": "C",
                      "item": [
                        {
                          "name": "reqA",
                          "request": { "method": "GET", "url": "https://x.io/a" }
                        }
                      ]
                    }
                  ]
                },
                {
                  "name": "reqB",
                  "request": { "method": "GET", "url": "https://x.io/b" }
                }
              ]
            }
          ]
        }"#;
        let list = import_postman(doc).unwrap();
        assert_eq!(list.len(), 2);
        let deep = list.iter().find(|e| e.name == "reqA").unwrap();
        assert_eq!(
            deep.folder_path,
            vec!["A".to_string(), "B".to_string(), "C".to_string()]
        );
        // 兄弟分组的路径互不污染（出栈成对）。
        let shallow = list.iter().find(|e| e.name == "reqB").unwrap();
        assert_eq!(shallow.folder_path, vec!["A".to_string()]);
    }

    #[test]
    fn request_auth_overrides_collection() {
        let list = import_postman(COLLECTION).unwrap();
        let get = list.iter().find(|e| e.method.to_string() == "GET").unwrap();
        assert!(matches!(
            get.request.auth,
            miyo_core::model::AuthSpec::ApiKey { .. }
        ));
        if let miyo_core::model::AuthSpec::ApiKey {
            key,
            value,
            location,
        } = &get.request.auth
        {
            assert_eq!(key, "X-API-Key");
            assert_eq!(value, "k1");
            assert!(matches!(location, miyo_core::model::ApiKeyLocation::Header));
        }
    }

    #[test]
    fn collection_auth_fallback_and_urlencoded_body() {
        let list = import_postman(COLLECTION).unwrap();
        let post = list
            .iter()
            .find(|e| e.method.to_string() == "POST")
            .unwrap();
        assert!(post.folder_path.is_empty());
        assert!(matches!(
            post.request.auth,
            miyo_core::model::AuthSpec::Bearer { .. }
        ));
        if let miyo_core::model::AuthSpec::Bearer { token } = &post.request.auth {
            assert_eq!(token, "abc123");
        }
        let miyo_core::model::BodySpec::UrlEncoded { fields } = &post.request.body else {
            panic!("期望 urlencoded body");
        };
        assert_eq!(fields[0].key, "u");
        assert_eq!(fields[0].value, "admin");
        assert_eq!(post.path, "https://api.example.com/login");
    }

    #[test]
    fn distinct_hosts_stay_on_each_request() {
        let doc = r#"{
          "info": {
            "name": "scatter",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
          },
          "item": [
            {
              "name": "baidu",
              "request": { "method": "GET", "url": "https://baidu.com/sddsd" }
            },
            {
              "name": "google",
              "request": {
                "method": "GET",
                "url": "https://google.com/sdfsdf?q=1&n=%E5%90%8D"
              }
            }
          ]
        }"#;
        let list = import_postman(doc).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].path, "https://baidu.com/sddsd");
        assert_eq!(list[1].path, "https://google.com/sdfsdf");
        assert_eq!(list[1].request.params[0].key, "q");
        assert_eq!(list[1].request.params[0].value, "1");
        assert_eq!(list[1].request.params[1].value, "名");
    }

    #[test]
    fn signing_auth_types_imported() {
        for (ty, fields, expect) in [
            (
                "digest",
                r#"[{ "key": "username", "value": "u" }, { "key": "password", "value": "p" }]"#,
                "digest",
            ),
            (
                "hawk",
                r#"[{ "key": "authId", "value": "id1" }, { "key": "authKey", "value": "k1" }]"#,
                "hawk",
            ),
            (
                "awsv4",
                r#"[{ "key": "accessKey", "value": "AK" }, { "key": "secretKey", "value": "SK" },
                    { "key": "region", "value": "us-east-1" }, { "key": "service", "value": "iam" },
                    { "key": "sessionToken", "value": "tok" }]"#,
                "awsv4",
            ),
        ] {
            let auth = serde_json::json!({
                "type": ty,
                ty: serde_json::from_str::<serde_json::Value>(fields).unwrap(),
            });
            let parsed = parse_auth(Some(&auth)).expect("应解析出签名认证");
            let tag = serde_json::to_value(&parsed).unwrap()["type"].to_string();
            assert_eq!(tag, format!("\"{expect}\""));
        }
        // hawk 字段映射校验。
        let hawk = parse_auth(Some(&serde_json::json!({
            "type": "hawk",
            "hawk": [{ "key": "authId", "value": "id1" }, { "key": "authKey", "value": "k1" }],
        })))
        .unwrap();
        assert!(matches!(
            hawk,
            miyo_core::model::AuthSpec::Hawk { ref key_id, .. } if key_id == "id1"
        ));
    }
}
