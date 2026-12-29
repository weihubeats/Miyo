//! 执行器管理接口：`/jobgroup/*`。

use serde_json::{json, Value};

use crate::api::job::PageResult;
use crate::api::parse::parse_page;
use crate::api::profile::{ApiFamily, ExecutorTitleField, ExecutorWriteStyle};
use crate::api::{encode_query, page_params, value_to_form, XxlJobAdminClient};
use crate::error::OperationError;

#[derive(Debug, Clone)]
pub struct ExecutorListQuery {
    pub appname: String,
    pub title: String,
    pub offset: u64,
    pub limit: u64,
}

impl Default for ExecutorListQuery {
    fn default() -> Self {
        Self {
            appname: String::new(),
            title: String::new(),
            offset: 0,
            limit: 20,
        }
    }
}

pub struct ExecutorApi<'a> {
    client: &'a XxlJobAdminClient,
}

impl<'a> ExecutorApi<'a> {
    pub(crate) fn new(client: &'a XxlJobAdminClient) -> Self {
        Self { client }
    }

    pub fn meta(&self) -> Value {
        let profile = &self.client.profile;
        json!({
            "profile": profile.variant_name(),
            "family": match profile.family {
                ApiFamily::Legacy => "legacy",
                ApiFamily::V33 => "v33",
                ApiFamily::V35 => "v35",
            },
            "executor_title_field": match profile.executor_title_field {
                ExecutorTitleField::Title => "title",
                ExecutorTitleField::Name => "name",
            },
            "executor_appname_editable": profile.executor_appname_editable(),
            "executor_access_token_supported": profile.executor_access_token_supported(),
        })
    }

    pub async fn page_list(&self, query: &ExecutorListQuery) -> Result<PageResult, OperationError> {
        let mut pairs = page_params(&self.client.profile, query.offset, query.limit);
        pairs.push(("appname".to_string(), query.appname.clone()));
        let title_key = match self.client.profile.executor_title_field {
            ExecutorTitleField::Title => "title",
            ExecutorTitleField::Name => "name",
        };
        pairs.push((title_key.to_string(), query.title.clone()));
        let url = format!("jobgroup/pageList?{}", encode_query(&pairs));
        let reply = self.client.session.get(&url).await?;
        let page = parse_page(&reply)?;
        Ok(PageResult {
            items: page.items.into_iter().map(normalize_executor).collect(),
            total: page.total,
            offset: query.offset,
            limit: query.limit,
        })
    }

    pub async fn load(&self, id: i64) -> Result<Value, OperationError> {
        let url = format!(
            "jobgroup/loadById?{}",
            encode_query(&[("id".to_string(), id.to_string())])
        );
        let value = self.client.get_json(&url).await?;
        Ok(normalize_executor(value))
    }

    pub async fn registry_nodes(&self, id: i64) -> Result<Value, OperationError> {
        let group = self.load(id).await?;
        let title = group.get("title").cloned().unwrap_or(Value::Null);
        let name = group.get("name").cloned().unwrap_or(Value::Null);
        let appname = group.get("appname").cloned().unwrap_or(Value::Null);
        let address_list = group.get("addressList").cloned().unwrap_or(Value::Null);
        let address_type = group.get("addressType").cloned().unwrap_or(Value::from(0));
        let update_time = group.get("updateTime").cloned().unwrap_or(Value::Null);
        let access_token = group.get("accessToken").cloned().unwrap_or(Value::Null);
        let nodes = actual_registry_nodes(&group, &address_type);
        let configured = address_list
            .as_str()
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(Value::from)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut out = serde_json::Map::new();
        out.insert("id".to_string(), Value::from(id));
        out.insert("appname".to_string(), appname);
        out.insert("title".to_string(), title);
        out.insert("name".to_string(), name);
        out.insert("address_type".to_string(), address_type);
        out.insert("address_list".to_string(), address_list);
        out.insert("update_time".to_string(), update_time);
        out.insert("access_token".to_string(), access_token);
        out.insert("registry_nodes".to_string(), Value::Array(nodes));
        out.insert("configured_addresses".to_string(), Value::Array(configured));
        Ok(Value::Object(out))
    }

    pub async fn insert(&self, executor: &Value) -> Result<Value, OperationError> {
        let path = match self.client.profile.executor_write_style {
            ExecutorWriteStyle::SaveRemove => "jobgroup/save",
            ExecutorWriteStyle::InsertDelete => "jobgroup/insert",
        };
        let payload = normalize_executor_payload(&self.client.profile, executor);
        let fields = value_to_form(&payload)?;
        self.client.post_form_json(path, &fields).await
    }

    pub async fn update(&self, executor: &Value) -> Result<Value, OperationError> {
        let mut payload = normalize_executor_payload(&self.client.profile, executor);
        if self.client.profile.family == ApiFamily::V35 {
            if let Some(id) = payload.get("id").and_then(Value::as_i64) {
                let existing = self.load(id).await?;
                if let Some(obj) = payload.as_object_mut() {
                    // 3.5 更新接口不会修改 app_name，但后续地址刷新依赖请求中的 appname；
                    // 同时 accessToken 缺省时必须保留原值，避免误清空。
                    if let Some(appname) = existing.get("appname") {
                        obj.insert("appname".to_string(), appname.clone());
                    }
                    if !obj.contains_key("accessToken") {
                        if let Some(token) = existing.get("accessToken") {
                            obj.insert("accessToken".to_string(), token.clone());
                        }
                    }
                }
            }
        }
        let fields = value_to_form(&payload)?;
        self.client.post_form_json("jobgroup/update", &fields).await
    }

    pub async fn delete(&self, id: i64) -> Result<Value, OperationError> {
        let (path, fields) = match self.client.profile.executor_write_style {
            ExecutorWriteStyle::SaveRemove => {
                ("jobgroup/remove", vec![("id".to_string(), id.to_string())])
            }
            ExecutorWriteStyle::InsertDelete => (
                "jobgroup/delete",
                vec![("ids[]".to_string(), id.to_string())],
            ),
        };
        self.client.post_form_json(path, &fields).await
    }
}

/// 手动录入模式下部分 Admin 版本会把 addressList 本地切分成 registryList，
/// 不能当作真实注册节点返回；在线节点仅对自动注册模式有意义。
fn actual_registry_nodes(group: &Value, address_type: &Value) -> Vec<Value> {
    let manual = address_type.as_i64() == Some(1) || address_type.as_u64() == Some(1);
    if manual {
        return Vec::new();
    }
    group
        .get("registryList")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn normalize_executor(mut value: Value) -> Value {
    let Some(obj) = value.as_object_mut() else {
        return value;
    };
    if !obj.contains_key("title") {
        if let Some(name) = obj.get("name").cloned() {
            obj.insert("title".to_string(), name);
        }
    }
    if !obj.contains_key("name") {
        if let Some(title) = obj.get("title").cloned() {
            obj.insert("name".to_string(), title);
        }
    }
    let has_registry = obj.get("registryList").and_then(Value::as_array).is_some();
    if !has_registry {
        let derived = obj
            .get("addressList")
            .and_then(Value::as_str)
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(Value::from)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        obj.insert("registryList".to_string(), Value::Array(derived));
    }
    value
}

fn normalize_executor_payload(profile: &crate::api::ApiProfile, executor: &Value) -> Value {
    let mut payload = executor.clone();
    let Some(obj) = payload.as_object_mut() else {
        return payload;
    };
    let title = obj
        .get("title")
        .or_else(|| obj.get("name"))
        .cloned()
        .unwrap_or(Value::Null);
    match profile.executor_title_field {
        ExecutorTitleField::Title => {
            if !title.is_null() {
                obj.insert("title".to_string(), title);
            }
            obj.remove("name");
        }
        ExecutorTitleField::Name => {
            if !title.is_null() {
                obj.insert("name".to_string(), title);
            }
            obj.remove("title");
        }
    }
    payload
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_executor_never_exposes_derived_registry_nodes() {
        let group = json!({
            "addressType": 1,
            "registryList": ["http://127.0.0.1:9999"]
        });
        assert!(actual_registry_nodes(&group, &json!(1)).is_empty());

        let auto = json!({
            "addressType": 0,
            "registryList": ["http://127.0.0.1:9999"]
        });
        assert_eq!(actual_registry_nodes(&auto, &json!(0)).len(), 1);
    }
}
