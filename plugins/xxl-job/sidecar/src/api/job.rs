//! 任务管理接口：`/jobinfo/*`。

use serde_json::Value;

use crate::api::parse::parse_page;
use crate::api::profile::{JobNameField, JobWriteStyle};
use crate::api::{encode_query, normalize_job, page_params, value_to_form, XxlJobAdminClient};
use crate::error::{ErrorCode, OperationError};

#[derive(Debug, Clone)]
pub struct JobListQuery {
    pub job_group: i64,
    pub trigger_status: i64,
    pub keyword: String,
    pub executor_handler: String,
    pub author: String,
    pub offset: u64,
    pub limit: u64,
}

impl Default for JobListQuery {
    fn default() -> Self {
        Self {
            job_group: -1,
            trigger_status: -1,
            keyword: String::new(),
            executor_handler: String::new(),
            author: String::new(),
            offset: 0,
            limit: 20,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PageResult {
    pub items: Vec<Value>,
    pub total: u64,
    pub offset: u64,
    pub limit: u64,
}

pub struct JobApi<'a> {
    client: &'a XxlJobAdminClient,
}

impl<'a> JobApi<'a> {
    pub(crate) fn new(client: &'a XxlJobAdminClient) -> Self {
        Self { client }
    }

    fn job_name_param(&self, value: &str) -> (String, String) {
        let key = match self.client.profile.job_name_field {
            JobNameField::JobDesc => "jobDesc",
            JobNameField::Name => "name",
        };
        (key.to_string(), value.to_string())
    }

    pub async fn page_list(&self, query: &JobListQuery) -> Result<PageResult, OperationError> {
        let profile = &self.client.profile;
        let mut pairs = page_params(profile, query.offset, query.limit);
        pairs.push(("jobGroup".to_string(), query.job_group.to_string()));
        pairs.push((
            "triggerStatus".to_string(),
            query.trigger_status.to_string(),
        ));
        pairs.push(self.job_name_param(&query.keyword));
        pairs.push((
            "executorHandler".to_string(),
            query.executor_handler.clone(),
        ));
        pairs.push(("author".to_string(), query.author.clone()));
        let url = format!("jobinfo/pageList?{}", encode_query(&pairs));
        let reply = self.client.session.get(&url).await?;
        let page = parse_page(&reply)?;
        Ok(PageResult {
            items: page.items.into_iter().map(normalize_job).collect(),
            total: page.total,
            offset: query.offset,
            limit: query.limit,
        })
    }

    /// 通过分页扫描按 id 查找任务（官方无单任务 JSON 读取接口）。
    pub async fn get(&self, job_id: i64) -> Result<Value, OperationError> {
        const PAGE_SIZE: u64 = 100;
        for page_index in 0..50u64 {
            let query = JobListQuery {
                offset: page_index * PAGE_SIZE,
                limit: PAGE_SIZE,
                ..JobListQuery::default()
            };
            let page = self.page_list(&query).await?;
            if let Some(found) = page
                .items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_i64) == Some(job_id))
            {
                return Ok(found.clone());
            }
            if page.items.is_empty() || (page_index + 1) * PAGE_SIZE >= page.total {
                break;
            }
        }
        Err(OperationError::with_code(
            ErrorCode::NotFound,
            format!("任务不存在：{job_id}"),
        ))
    }

    pub async fn insert(&self, job: &Value) -> Result<Value, OperationError> {
        let path = match self.client.profile.job_write_style {
            JobWriteStyle::AddRemove => "jobinfo/add",
            JobWriteStyle::InsertDelete => "jobinfo/insert",
        };
        self.submit_job(path, job).await
    }

    pub async fn update(&self, job: &Value) -> Result<Value, OperationError> {
        self.submit_job("jobinfo/update", job).await
    }

    async fn submit_job(&self, path: &str, job: &Value) -> Result<Value, OperationError> {
        let mut fields = value_to_form(job)?;
        // 统一任务名字段到当前 profile 需要的参数名。
        let target_key = match self.client.profile.job_name_field {
            JobNameField::JobDesc => "jobDesc",
            JobNameField::Name => "name",
        };
        if let Some((_, name)) = fields.iter().find(|(k, _)| k == "name").cloned() {
            fields.retain(|(k, _)| k != "jobDesc" && k != "name");
            fields.push((target_key.to_string(), name));
        } else if let Some((_, desc)) = fields.iter().find(|(k, _)| k == "jobDesc").cloned() {
            fields.retain(|(k, _)| k != "jobDesc" && k != "name");
            fields.push((target_key.to_string(), desc));
        }
        self.client.post_form_json(path, &fields).await
    }

    pub async fn delete(&self, id: i64) -> Result<Value, OperationError> {
        let path = match self.client.profile.job_write_style {
            JobWriteStyle::AddRemove => "jobinfo/remove",
            JobWriteStyle::InsertDelete => "jobinfo/delete",
        };
        let fields = self.id_fields(id);
        self.client.post_form_json(path, &fields).await
    }

    pub async fn start(&self, id: i64) -> Result<Value, OperationError> {
        let fields = self.id_fields(id);
        self.client.post_form_json("jobinfo/start", &fields).await
    }

    pub async fn stop(&self, id: i64) -> Result<Value, OperationError> {
        let fields = self.id_fields(id);
        self.client.post_form_json("jobinfo/stop", &fields).await
    }

    fn id_fields(&self, id: i64) -> Vec<(String, String)> {
        match self.client.profile.job_write_style {
            JobWriteStyle::AddRemove => vec![("id".to_string(), id.to_string())],
            JobWriteStyle::InsertDelete => vec![("ids[]".to_string(), id.to_string())],
        }
    }

    pub async fn trigger(
        &self,
        id: i64,
        executor_param: &str,
        address_list: &str,
    ) -> Result<Value, OperationError> {
        let fields = vec![
            ("id".to_string(), id.to_string()),
            ("executorParam".to_string(), executor_param.to_string()),
            ("addressList".to_string(), address_list.to_string()),
        ];
        self.client.post_form_json("jobinfo/trigger", &fields).await
    }

    pub async fn next_trigger_time(
        &self,
        schedule_type: &str,
        schedule_conf: &str,
    ) -> Result<Vec<String>, OperationError> {
        let pairs = vec![
            ("scheduleType".to_string(), schedule_type.to_string()),
            ("scheduleConf".to_string(), schedule_conf.to_string()),
        ];
        let url = format!("jobinfo/nextTriggerTime?{}", encode_query(&pairs));
        let value = self.client.get_json(&url).await?;
        let times = value
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(times)
    }
}
