//! 操作分发：健康检查、插件私有存储、Admin 实例管理与认证会话。

use std::sync::Arc;
use std::time::Instant;

use serde_json::{json, Value};

use crate::api::executor::ExecutorListQuery;
use crate::api::job::{JobListQuery, PageResult};
use crate::api::log::LogListQuery;
use crate::config::ConfigStore;
use crate::error::{ErrorCode, OperationError};
use crate::manager::InstanceManager;
use crate::protocol::{
    AdminDeleteParams, AdminDuplicateParams, AdminIdParams, AdminSaveParams, AdminTestParams,
    DashboardOverviewParams, ExecutorListParams, ExecutorUpsertParams, GlueGetParams,
    GlueHistoryParams, GlueRollbackParams, GlueSaveParams, HealthData, InstanceTargetParams,
    JobListParams, JobNextTriggerParams, JobTriggerParams, JobUpsertParams, LogExecDetailParams,
    LogListParams, LogStatusParams, OperationResult, StorageDeleteData, StorageDeleteParams,
    StorageGetData, StorageGetParams, StorageKeysData, StorageSetData, StorageSetParams,
    API_VERSION,
};
use crate::SIDECAR_VERSION;

pub struct CommandContext {
    pub store: ConfigStore,
    pub manager: InstanceManager,
    pub started: Instant,
    pub test_mode: bool,
}

pub async fn dispatch(ctx: &Arc<CommandContext>, method: &str, params: Value) -> OperationResult {
    match method {
        "health" => health(ctx),
        "storage.get" => storage_get(ctx, params),
        "storage.set" => storage_set(ctx, params),
        "storage.delete" => storage_delete(ctx, params),
        "storage.keys" => storage_keys(ctx),
        "admin.list" => to_json(ctx.manager.list().await?),
        "admin.get" => {
            let input: AdminIdParams = parse_params(params)?;
            to_json(ctx.manager.get(&input.instance_id).await?)
        }
        "admin.save" => {
            let input: AdminSaveParams = parse_params(params)?;
            to_json(ctx.manager.save(input).await?)
        }
        "admin.delete" => {
            let input: AdminDeleteParams = parse_params(params)?;
            to_json(ctx.manager.delete(input).await?)
        }
        "admin.duplicate" => {
            let input: AdminDuplicateParams = parse_params(params)?;
            to_json(ctx.manager.duplicate(input).await?)
        }
        "admin.set_default" => {
            let input: AdminIdParams = parse_params(params)?;
            to_json(ctx.manager.set_default(&input.instance_id).await?)
        }
        "admin.test" => {
            let input: AdminTestParams = parse_params(params)?;
            to_json(ctx.manager.test(input).await?)
        }
        "session.login" => {
            let input: AdminIdParams = parse_params(params)?;
            to_json(ctx.manager.login(&input.instance_id).await?)
        }
        "session.logout" => {
            let input: AdminIdParams = parse_params(params)?;
            to_json(ctx.manager.logout(&input.instance_id).await?)
        }
        "session.status" => {
            let input: AdminIdParams = parse_params(params)?;
            to_json(ctx.manager.status(&input.instance_id).await?)
        }
        "dashboard.overview" => {
            let input: DashboardOverviewParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            let overview = crate::api::dashboard_overview(
                &client,
                &crate::api::dashboard::DashboardQuery {
                    days: input.days.unwrap_or(7),
                },
            )
            .await?;
            to_json(overview)
        }
        "job.list" => {
            let input: JobListParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            let page = client
                .jobs()
                .page_list(&JobListQuery {
                    job_group: input.job_group.unwrap_or(-1),
                    trigger_status: input.trigger_status.unwrap_or(-1),
                    keyword: input.keyword.unwrap_or_default(),
                    executor_handler: input.executor_handler.unwrap_or_default(),
                    author: input.author.unwrap_or_default(),
                    offset: input.offset.unwrap_or(0),
                    limit: input.pagesize.unwrap_or(20).clamp(1, 500),
                })
                .await?;
            Ok(page_json(page))
        }
        "job.get" => {
            let input: InstanceTargetParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.jobs().get(input.id).await
        }
        "job.insert" => {
            let input: JobUpsertParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.jobs().insert(&input.job).await
        }
        "job.update" => {
            let input: JobUpsertParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.jobs().update(&input.job).await
        }
        "job.delete" | "job.start" | "job.stop" => {
            let input: InstanceTargetParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            match method {
                "job.delete" => client.jobs().delete(input.id).await,
                "job.start" => client.jobs().start(input.id).await,
                _ => client.jobs().stop(input.id).await,
            }
        }
        "job.trigger" => {
            let input: JobTriggerParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client
                .jobs()
                .trigger(
                    input.id,
                    input.executor_param.as_deref().unwrap_or(""),
                    input.address_list.as_deref().unwrap_or(""),
                )
                .await
        }
        "job.next_trigger_time" => {
            let input: JobNextTriggerParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            let times = client
                .jobs()
                .next_trigger_time(&input.schedule_type, &input.schedule_conf)
                .await?;
            Ok(json!({ "times": times }))
        }
        "executor.list" => {
            let input: ExecutorListParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            let page = client
                .executors()
                .page_list(&ExecutorListQuery {
                    appname: input.appname.unwrap_or_default(),
                    title: input.title.unwrap_or_default(),
                    offset: input.offset.unwrap_or(0),
                    limit: input.pagesize.unwrap_or(20).clamp(1, 500),
                })
                .await?;
            Ok(page_json(page))
        }
        "executor.registry" => {
            let input: InstanceTargetParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.executors().registry_nodes(input.id).await
        }
        "executor.meta" => {
            let input: AdminIdParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            to_json(client.executors().meta())
        }
        "executor.insert" => {
            let input: ExecutorUpsertParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.executors().insert(&input.executor).await
        }
        "executor.update" => {
            let input: ExecutorUpsertParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.executors().update(&input.executor).await
        }
        "executor.delete" => {
            let input: InstanceTargetParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.executors().delete(input.id).await
        }
        "log.list" => {
            let input: LogListParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            let query = LogListQuery {
                job_group: input.job_group,
                job_id: input.job_id,
                log_status: input.log_status.unwrap_or(-1),
                filter_time: input.filter_time.unwrap_or_default(),
                offset: input.offset.unwrap_or(0),
                limit: input.pagesize.unwrap_or(20).clamp(1, 200),
            };
            let trigger_result = input.trigger_result.unwrap_or(0);
            let page = if trigger_result == 1 || trigger_result == 2 {
                client
                    .logs()
                    .page_list_by_trigger(&query, trigger_result)
                    .await?
            } else {
                client.logs().page_list(&query).await?
            };
            Ok(page_json(page))
        }
        "log.status" => {
            let input: LogStatusParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client
                .logs()
                .status(input.job_group, input.job_id, input.log_id)
                .await
        }
        "log.meta" => {
            let input: AdminIdParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            to_json(client.logs().meta())
        }
        "log.get" => {
            let input: LogStatusParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client
                .logs()
                .get(input.job_group, input.job_id, input.log_id)
                .await
        }
        "log.kill" => {
            let input: InstanceTargetParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.logs().kill(input.id).await
        }
        "log.exec_detail" => {
            let input: LogExecDetailParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client
                .logs()
                .exec_detail(input.log_id, input.from_line_num.unwrap_or(0))
                .await
        }
        "glue.get" => {
            let input: GlueGetParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.glue().get(input.job_id).await
        }
        "glue.save" => {
            let input: GlueSaveParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client
                .glue()
                .save(input.id, &input.glue_source, &input.glue_remark)
                .await
        }
        "glue.history" => {
            let input: GlueHistoryParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.glue().history(input.job_id).await
        }
        "glue.rollback" => {
            let input: GlueRollbackParams = parse_params(params)?;
            let client = ctx.manager.client_for(&input.instance_id).await?;
            client.glue().rollback(input.job_id, input.log_id).await
        }
        other => Err(OperationError::new(
            ErrorCode::MethodNotFound,
            format!("未知方法：{other}"),
        )),
    }
}

fn page_json(page: PageResult) -> Value {
    json!({
        "items": page.items,
        "total": page.total,
        "offset": page.offset,
        "limit": page.limit,
    })
}

fn to_json<T: serde::Serialize>(value: T) -> OperationResult {
    serde_json::to_value(value)
        .map_err(|e| OperationError::new(ErrorCode::Internal, format!("响应序列化失败：{e}")))
}

fn health(ctx: &Arc<CommandContext>) -> OperationResult {
    let storage_error = ctx.store.load_error();
    let data = HealthData {
        status: "ok".to_string(),
        sidecar_version: SIDECAR_VERSION.to_string(),
        protocol_version: miyo_sidecar::SIDECAR_PROTOCOL_VERSION,
        api_version: API_VERSION,
        uptime_ms: ctx.started.elapsed().as_millis() as u64,
        storage_ok: storage_error.is_none(),
        storage_keys: ctx.store.key_count(),
        test_mode: ctx.test_mode,
        operations: crate::protocol::Operation::ALL
            .iter()
            .filter(|op| !op.test_only() || ctx.test_mode)
            .map(|op| op.method().to_string())
            .collect(),
        storage_error,
    };
    Ok(serde_json::to_value(data).unwrap_or(Value::Null))
}

fn parse_params<T: serde::de::DeserializeOwned>(params: Value) -> Result<T, OperationError> {
    serde_json::from_value(params)
        .map_err(|e| OperationError::invalid(format!("参数校验失败：{e}")))
}

fn storage_get(ctx: &Arc<CommandContext>, params: Value) -> OperationResult {
    let input: StorageGetParams = parse_params(params)?;
    let value = ctx.store.get(&input.key)?;
    to_json(StorageGetData {
        key: input.key,
        value,
    })
}

fn storage_set(ctx: &Arc<CommandContext>, params: Value) -> OperationResult {
    let input: StorageSetParams = parse_params(params)?;
    ctx.store.set(&input.key, input.value)?;
    to_json(StorageSetData {
        key: input.key,
        saved: true,
    })
}

fn storage_delete(ctx: &Arc<CommandContext>, params: Value) -> OperationResult {
    let input: StorageDeleteParams = parse_params(params)?;
    let deleted = ctx.store.delete(&input.key)?;
    to_json(StorageDeleteData {
        key: input.key,
        deleted,
    })
}

fn storage_keys(ctx: &Arc<CommandContext>) -> OperationResult {
    let keys = ctx.store.keys()?;
    to_json(StorageKeysData { keys })
}
