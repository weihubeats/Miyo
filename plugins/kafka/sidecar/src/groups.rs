//! 只读 Consumer Group 查询：列表、成员 / 分配、已提交 Offset、Log End Offset 与 Lag。
//!
//! rdkafka 0.40 的高层 AdminClient 尚未封装 Consumer Group API，因此这里通过
//! librdkafka 的 Admin 事件接口（`rd_kafka_ListConsumerGroups` /
//! `rd_kafka_DescribeConsumerGroups` / `rd_kafka_ListConsumerGroupOffsets` /
//! `rd_kafka_ListOffsets`）在 blocking 线程中执行只读查询。
//!
//! 本模块只读，不调用任何 Alter / Delete / Offset 提交 API；查询不会加入
//! Consumer Group，也不会改变 Group 状态或成员关系。

use rdkafka::admin::AdminClient;
use rdkafka::bindings as rk;
use rdkafka::client::DefaultClientContext;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::config::redact_secrets;
use crate::protocol::{
    ConsumerGroupCoordinator, ConsumerGroupDetailData, ConsumerGroupLagSummary,
    ConsumerGroupListData, ConsumerGroupMember, ConsumerGroupMemberPartition, ConsumerGroupOffset,
    ConsumerGroupOverviewData, ConsumerGroupSummary, ConsumerGroupSummaryStats, ErrorCode,
    OperationError,
};

const GROUP_NOT_FOUND_CODE: i32 = 69; // RD_KAFKA_RESP_ERR_GROUP_ID_NOT_FOUND
/// 概览单次 IPC 的内部预算：低于宿主 15s 请求窗口，超时前返回部分结果。
const GROUP_OVERVIEW_BUDGET_MS: u64 = 8_000;
const GROUP_DESCRIBE_BATCH_SIZE: usize = 250;
const GROUP_DESCRIBE_CONCURRENCY: usize = 4;
const GROUP_OFFSETS_CONCURRENCY: usize = 8;
const GROUP_LEO_BATCH_SIZE: usize = 500;
const GROUP_LEO_CONCURRENCY: usize = 4;

fn remaining_timeout_ms(deadline: Instant, max_timeout_ms: u64) -> Option<u64> {
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .as_millis() as u64;
    if remaining == 0 {
        return None;
    }
    // AdminOptions 内部最小 1000ms；剩余时间不足 1s 时最多再等 1s。
    Some(remaining.min(max_timeout_ms).max(1_000))
}

fn parallel_map<T, R, F>(items: &[T], concurrency: usize, worker: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    if items.is_empty() {
        return Vec::new();
    }
    let concurrency = concurrency.max(1).min(items.len());
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, R)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..concurrency {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= items.len() {
                    break;
                }
                let value = worker(&items[index]);
                results.lock().unwrap().push((index, value));
            });
        }
    });
    let mut collected = results
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    collected.sort_by_key(|(index, _)| *index);
    collected.into_iter().map(|(_, value)| value).collect()
}

type PartitionKey = (String, i32);
type LatestOffsetInfo = (Option<i64>, Option<String>);
type GroupTopicOffsets = (HashMap<i32, i64>, HashMap<i32, String>);

struct Queue(*mut rk::rd_kafka_queue_t);

impl Queue {
    fn new(client: *mut rk::rd_kafka_t) -> Result<Self, OperationError> {
        let ptr = unsafe { rk::rd_kafka_queue_new(client) };
        if ptr.is_null() {
            return Err(OperationError::new(
                ErrorCode::AdminFailed,
                "创建 Kafka Admin 事件队列失败",
            ));
        }
        Ok(Self(ptr))
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        unsafe {
            rk::rd_kafka_queue_destroy(self.0);
        }
    }
}

struct AdminOptions(*mut rk::rd_kafka_AdminOptions_t);

impl AdminOptions {
    fn new(
        client: *mut rk::rd_kafka_t,
        op: rk::rd_kafka_admin_op_t,
        timeout_ms: u64,
    ) -> Result<Self, OperationError> {
        let options = unsafe { rk::rd_kafka_AdminOptions_new(client, op) };
        if options.is_null() {
            return Err(OperationError::new(
                ErrorCode::AdminFailed,
                "创建 Kafka Admin 请求选项失败",
            ));
        }
        let options = Self(options);
        let mut err_buf = [0 as c_char; 512];
        let timeout = timeout_ms.clamp(1_000, 30_000) as i32;
        let err = unsafe {
            rk::rd_kafka_AdminOptions_set_request_timeout(
                options.0,
                timeout,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if err != rk::rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR {
            let reason = unsafe { cstr_to_string(err_buf.as_ptr()) }
                .unwrap_or_else(|| format!("Admin 请求超时设置失败：{err:?}"));
            return Err(OperationError::new(
                ErrorCode::AdminFailed,
                format!("设置 Kafka Admin 请求超时失败：{reason}"),
            ));
        }
        Ok(options)
    }
}

impl Drop for AdminOptions {
    fn drop(&mut self) {
        unsafe {
            rk::rd_kafka_AdminOptions_destroy(self.0);
        }
    }
}

struct AdminEvent(*mut rk::rd_kafka_event_t);

impl AdminEvent {
    fn poll(queue: &Queue, timeout_ms: u64) -> Result<Self, OperationError> {
        let event =
            unsafe { rk::rd_kafka_queue_poll(queue.0, timeout_ms.clamp(1_000, 30_000) as i32) };
        if event.is_null() {
            return Err(OperationError::new(
                ErrorCode::RequestTimeout,
                "查询 Consumer Group 超时：Kafka Admin 未在限定时间内返回结果",
            ));
        }
        Ok(Self(event))
    }

    fn ensure_ok(&self) -> Result<(), OperationError> {
        let code = unsafe { rk::rd_kafka_event_error(self.0) };
        if code == rk::rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR {
            return Ok(());
        }
        let reason = unsafe {
            cstr_to_string(rk::rd_kafka_event_error_string(self.0))
                .unwrap_or_else(|| format!("Kafka Admin 事件错误：{code:?}"))
        };
        Err(map_error_code(
            code as i32,
            "查询 Consumer Group 失败",
            &reason,
        ))
    }
}

impl Drop for AdminEvent {
    fn drop(&mut self) {
        unsafe {
            rk::rd_kafka_event_destroy(self.0);
        }
    }
}

struct TopicPartitionList(*mut rk::rd_kafka_topic_partition_list_t);

impl TopicPartitionList {
    fn new(capacity: usize) -> Result<Self, OperationError> {
        let ptr = unsafe {
            rk::rd_kafka_topic_partition_list_new(capacity.min(i32::MAX as usize) as i32)
        };
        if ptr.is_null() {
            return Err(OperationError::new(
                ErrorCode::AdminFailed,
                "创建 Kafka TopicPartitionList 失败",
            ));
        }
        Ok(Self(ptr))
    }

    fn add_latest(&mut self, topic: &str, partition: i32) -> Result<(), OperationError> {
        let topic_c = CString::new(topic).map_err(|_| {
            OperationError::new(ErrorCode::InvalidRequest, "Topic 名称包含非法字符 NUL")
        })?;
        let elem =
            unsafe { rk::rd_kafka_topic_partition_list_add(self.0, topic_c.as_ptr(), partition) };
        if elem.is_null() {
            return Err(OperationError::new(
                ErrorCode::AdminFailed,
                "向 Kafka TopicPartitionList 添加分区失败",
            ));
        }
        // ListOffsets 请求使用 -1 (latest) 查询当前 Log End Offset。
        unsafe {
            (*elem).offset = -1;
        }
        Ok(())
    }
}

impl Drop for TopicPartitionList {
    fn drop(&mut self) {
        unsafe {
            rk::rd_kafka_topic_partition_list_destroy(self.0);
        }
    }
}

struct ListGroupOffsetsRequest(*mut rk::rd_kafka_ListConsumerGroupOffsets_t);

impl ListGroupOffsetsRequest {
    fn new(group_id: &str) -> Result<Self, OperationError> {
        Self::with_partitions(group_id, ptr::null())
    }

    fn with_partitions(
        group_id: &str,
        partitions: *const rk::rd_kafka_topic_partition_list_t,
    ) -> Result<Self, OperationError> {
        let group_c = CString::new(group_id).map_err(|_| {
            OperationError::new(
                ErrorCode::InvalidRequest,
                "Consumer Group ID 包含非法字符 NUL",
            )
        })?;
        let ptr =
            unsafe { rk::rd_kafka_ListConsumerGroupOffsets_new(group_c.as_ptr(), partitions) };
        if ptr.is_null() {
            return Err(OperationError::new(
                ErrorCode::AdminFailed,
                "创建 Consumer Group Offset 查询请求失败",
            ));
        }
        Ok(Self(ptr))
    }
}

impl Drop for ListGroupOffsetsRequest {
    fn drop(&mut self) {
        unsafe {
            rk::rd_kafka_ListConsumerGroupOffsets_destroy(self.0);
        }
    }
}

unsafe fn cstr_to_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        None
    } else {
        Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
    }
}

fn map_error_code(code: i32, context: &str, reason: &str) -> OperationError {
    let code_enum = match code {
        GROUP_NOT_FOUND_CODE => ErrorCode::GroupNotFound,
        _ => ErrorCode::AdminFailed,
    };
    let label = if code_enum == ErrorCode::GroupNotFound {
        "Consumer Group 不存在"
    } else {
        context
    };
    OperationError::new(code_enum, format!("{label}：{reason}"))
        .with_details(json!({ "broker_error_code": code, "broker_error": reason }))
}

fn error_string(error: *const rk::rd_kafka_error_t) -> Option<(i32, String)> {
    if error.is_null() {
        return None;
    }
    let code = unsafe { rk::rd_kafka_error_code(error) } as i32;
    let name = unsafe { cstr_to_string(rk::rd_kafka_error_name(error)) };
    let message = unsafe { cstr_to_string(rk::rd_kafka_error_string(error)) };
    let reason = match (name, message) {
        (Some(name), Some(message)) if !name.is_empty() => format!("{name}: {message}"),
        (_, Some(message)) => message,
        (Some(name), None) => name,
        (None, None) => "Kafka 返回未知错误".to_string(),
    };
    Some((code, reason))
}

fn group_state_name(state: rk::rd_kafka_consumer_group_state_t) -> String {
    unsafe { cstr_to_string(rk::rd_kafka_consumer_group_state_name(state)) }
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Unknown".to_string())
}

fn group_type_name(group_type: rk::rd_kafka_consumer_group_type_t) -> String {
    unsafe { cstr_to_string(rk::rd_kafka_consumer_group_type_name(group_type)) }
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Unknown".to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn admin_client_ptr(admin: &AdminClient<DefaultClientContext>) -> *mut rk::rd_kafka_t {
    admin.inner().native_ptr()
}

fn cstr_topic(ptr: *const c_char) -> String {
    unsafe { cstr_to_string(ptr) }.unwrap_or_default()
}

fn tpl_entries(
    tpl: *const rk::rd_kafka_topic_partition_list_t,
) -> Vec<(String, i32, i64, Option<String>)> {
    if tpl.is_null() {
        return Vec::new();
    }
    let count = unsafe { (*tpl).cnt.max(0) as usize };
    if count == 0 || unsafe { (*tpl).elems.is_null() } {
        return Vec::new();
    }
    let elems = unsafe { std::slice::from_raw_parts((*tpl).elems, count) };
    elems
        .iter()
        .map(|elem| {
            let topic = cstr_topic(elem.topic);
            let error = if elem.err == rk::rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR {
                None
            } else {
                unsafe { cstr_to_string(rk::rd_kafka_err2str(elem.err)) }
                    .filter(|value| !value.is_empty())
            };
            (topic, elem.partition, elem.offset, error)
        })
        .collect()
}

/// 列出真实集群的 Consumer Groups（只读）。
pub(crate) fn list_consumer_groups(
    admin: &AdminClient<DefaultClientContext>,
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
) -> Result<ConsumerGroupListData, OperationError> {
    let client = admin_client_ptr(admin);
    let options = AdminOptions::new(
        client,
        rk::rd_kafka_admin_op_t::RD_KAFKA_ADMIN_OP_LISTCONSUMERGROUPS,
        timeout_ms,
    )?;
    let queue = Queue::new(client)?;
    unsafe {
        rk::rd_kafka_ListConsumerGroups(client, options.0, queue.0);
    }
    let event = AdminEvent::poll(&queue, timeout_ms)?;
    event.ensure_ok()?;
    let result = unsafe { rk::rd_kafka_event_ListConsumerGroups_result(event.0) };
    if result.is_null() {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            "Kafka Admin 未返回 ListConsumerGroups 结果",
        ));
    }

    let mut groups = Vec::new();
    let mut count: usize = 0;
    let valid = unsafe { rk::rd_kafka_ListConsumerGroups_result_valid(result, &mut count) };
    if !valid.is_null() {
        for index in 0..count {
            let listing = unsafe { *valid.add(index) };
            if listing.is_null() {
                continue;
            }
            let group_id =
                unsafe { cstr_to_string(rk::rd_kafka_ConsumerGroupListing_group_id(listing)) }
                    .unwrap_or_default();
            if group_id.is_empty() {
                continue;
            }
            let simple =
                unsafe { rk::rd_kafka_ConsumerGroupListing_is_simple_consumer_group(listing) != 0 };
            let state = unsafe { rk::rd_kafka_ConsumerGroupListing_state(listing) };
            let group_type = unsafe { rk::rd_kafka_ConsumerGroupListing_type(listing) };
            groups.push(ConsumerGroupSummary {
                group_id,
                state: group_state_name(state),
                simple_consumer_group: simple,
                group_type: group_type_name(group_type),
                simulated: false,
            });
        }
    }

    let mut error_count: usize = 0;
    let errors = unsafe { rk::rd_kafka_ListConsumerGroups_result_errors(result, &mut error_count) };
    let mut error_messages = Vec::new();
    if !errors.is_null() {
        for index in 0..error_count {
            let error = unsafe { *errors.add(index) };
            if let Some((code, reason)) = error_string(error) {
                error_messages.push((code, reason));
            }
        }
    }
    if groups.is_empty() && !error_messages.is_empty() {
        let (code, reason) = &error_messages[0];
        return Err(map_error_code(
            *code,
            "查询 Consumer Group 列表失败",
            &redact_secrets(reason, secrets),
        ));
    }
    groups.sort_by(|a, b| a.group_id.cmp(&b.group_id));
    Ok(ConsumerGroupListData {
        groups,
        simulated: false,
        queried_at_ms: now_ms(),
    })
}

/// 查询单个 Consumer Group 的状态、成员、分配、已提交 Offset、LEO 与 Lag（只读）。
pub(crate) fn consumer_group_detail(
    admin: &AdminClient<DefaultClientContext>,
    group_id: &str,
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
) -> Result<ConsumerGroupDetailData, OperationError> {
    if group_id.trim().is_empty() {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            "Consumer Group ID 不能为空",
        ));
    }
    if group_id.contains('\0') {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            "Consumer Group ID 包含非法字符 NUL",
        ));
    }
    let client = admin_client_ptr(admin);
    let group_c = CString::new(group_id).map_err(|_| {
        OperationError::new(
            ErrorCode::InvalidRequest,
            "Consumer Group ID 包含非法字符 NUL",
        )
    })?;

    // 1) DescribeConsumerGroups：状态、成员、成员分配、Coordinator。
    let describe_options = AdminOptions::new(
        client,
        rk::rd_kafka_admin_op_t::RD_KAFKA_ADMIN_OP_DESCRIBECONSUMERGROUPS,
        timeout_ms,
    )?;
    let describe_queue = Queue::new(client)?;
    let mut group_ptrs = [group_c.as_ptr() as *const c_char];
    unsafe {
        rk::rd_kafka_DescribeConsumerGroups(
            client,
            group_ptrs.as_mut_ptr(),
            group_ptrs.len(),
            describe_options.0,
            describe_queue.0,
        );
    }
    let describe_event = AdminEvent::poll(&describe_queue, timeout_ms)?;
    describe_event.ensure_ok()?;
    let describe_result =
        unsafe { rk::rd_kafka_event_DescribeConsumerGroups_result(describe_event.0) };
    if describe_result.is_null() {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            "Kafka Admin 未返回 DescribeConsumerGroups 结果",
        ));
    }
    let mut description_count: usize = 0;
    let descriptions = unsafe {
        rk::rd_kafka_DescribeConsumerGroups_result_groups(describe_result, &mut description_count)
    };
    if descriptions.is_null() || description_count == 0 {
        return Err(OperationError::new(
            ErrorCode::GroupNotFound,
            format!("Consumer Group 不存在：{group_id}"),
        ));
    }
    let description = unsafe { *descriptions.add(0) };
    if description.is_null() {
        return Err(OperationError::new(
            ErrorCode::GroupNotFound,
            format!("Consumer Group 不存在：{group_id}"),
        ));
    }
    let description_error = unsafe { rk::rd_kafka_ConsumerGroupDescription_error(description) };
    if let Some((code, reason)) = error_string(description_error) {
        if code != 0 {
            let reason = redact_secrets(&reason, secrets);
            return Err(map_error_code(
                code,
                &format!("查询 Consumer Group「{group_id}」详情失败"),
                &reason,
            ));
        }
    }

    let state =
        group_state_name(unsafe { rk::rd_kafka_ConsumerGroupDescription_state(description) });
    let simple =
        unsafe { rk::rd_kafka_ConsumerGroupDescription_is_simple_consumer_group(description) != 0 };
    let group_type =
        group_type_name(unsafe { rk::rd_kafka_ConsumerGroupDescription_type(description) });
    let partition_assignor = unsafe {
        cstr_to_string(rk::rd_kafka_ConsumerGroupDescription_partition_assignor(
            description,
        ))
    }
    .filter(|value| !value.is_empty());
    let coordinator_node =
        unsafe { rk::rd_kafka_ConsumerGroupDescription_coordinator(description) };
    let coordinator = if coordinator_node.is_null() {
        None
    } else {
        Some(ConsumerGroupCoordinator {
            id: unsafe { rk::rd_kafka_Node_id(coordinator_node) },
            host: unsafe { cstr_to_string(rk::rd_kafka_Node_host(coordinator_node)) }
                .unwrap_or_default(),
            port: unsafe { rk::rd_kafka_Node_port(coordinator_node) },
            rack: unsafe { cstr_to_string(rk::rd_kafka_Node_rack(coordinator_node)) }
                .filter(|value| !value.is_empty()),
        })
    };

    let member_count = unsafe { rk::rd_kafka_ConsumerGroupDescription_member_count(description) };
    let mut members = Vec::with_capacity(member_count);
    for index in 0..member_count {
        let member_ptr =
            unsafe { rk::rd_kafka_ConsumerGroupDescription_member(description, index) };
        if member_ptr.is_null() {
            continue;
        }
        let member_id =
            unsafe { cstr_to_string(rk::rd_kafka_MemberDescription_consumer_id(member_ptr)) }
                .unwrap_or_default();
        let client_id =
            unsafe { cstr_to_string(rk::rd_kafka_MemberDescription_client_id(member_ptr)) }
                .unwrap_or_default();
        let client_host =
            unsafe { cstr_to_string(rk::rd_kafka_MemberDescription_host(member_ptr)) }
                .unwrap_or_default();
        let group_instance_id =
            unsafe { cstr_to_string(rk::rd_kafka_MemberDescription_group_instance_id(member_ptr)) }
                .filter(|value| !value.is_empty());
        let assignment = unsafe { rk::rd_kafka_MemberDescription_assignment(member_ptr) };
        let assigned_partitions = if assignment.is_null() {
            Vec::new()
        } else {
            let tpl = unsafe { rk::rd_kafka_MemberAssignment_partitions(assignment) };
            tpl_entries(tpl)
                .into_iter()
                .map(|(topic, partition, _, _)| ConsumerGroupMemberPartition { topic, partition })
                .collect()
        };
        members.push(ConsumerGroupMember {
            member_id,
            client_id,
            client_host,
            group_instance_id,
            assigned_partitions,
        });
    }
    members.sort_by(|a, b| {
        a.client_id
            .cmp(&b.client_id)
            .then(a.member_id.cmp(&b.member_id))
    });

    // Kafka 4.x 对从未存在 / 已不存在的 Group 可能返回 state=Dead 且 error 为空；
    // 此时通过 ListConsumerGroups 确认该 Group 是否真实存在于集群，避免把不存在
    // 的 Group 伪装成空详情。
    if state.eq_ignore_ascii_case("dead") && members.is_empty() {
        let listed = list_consumer_groups(admin, timeout_ms, secrets)?;
        if !listed.groups.iter().any(|group| group.group_id == group_id) {
            return Err(OperationError::new(
                ErrorCode::GroupNotFound,
                format!("Consumer Group 不存在：{group_id}"),
            ));
        }
    }

    // 2) ListConsumerGroupOffsets：请求全部分区（partitions = NULL）。
    let offsets_request = ListGroupOffsetsRequest::new(group_id)?;
    let offsets_options = AdminOptions::new(
        client,
        rk::rd_kafka_admin_op_t::RD_KAFKA_ADMIN_OP_LISTCONSUMERGROUPOFFSETS,
        timeout_ms,
    )?;
    let offsets_queue = Queue::new(client)?;
    let mut request_ptrs = [offsets_request.0];
    unsafe {
        rk::rd_kafka_ListConsumerGroupOffsets(
            client,
            request_ptrs.as_mut_ptr(),
            request_ptrs.len(),
            offsets_options.0,
            offsets_queue.0,
        );
    }
    let offsets_event = AdminEvent::poll(&offsets_queue, timeout_ms)?;
    offsets_event.ensure_ok()?;
    let offsets_result =
        unsafe { rk::rd_kafka_event_ListConsumerGroupOffsets_result(offsets_event.0) };
    if offsets_result.is_null() {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            "Kafka Admin 未返回 ListConsumerGroupOffsets 结果",
        ));
    }
    let mut group_result_count: usize = 0;
    let group_results = unsafe {
        rk::rd_kafka_ListConsumerGroupOffsets_result_groups(offsets_result, &mut group_result_count)
    };
    let mut committed: HashMap<PartitionKey, i64> = HashMap::new();
    let mut offset_errors: HashMap<PartitionKey, String> = HashMap::new();
    if !group_results.is_null() {
        for index in 0..group_result_count {
            let group_result = unsafe { *group_results.add(index) };
            if group_result.is_null() {
                continue;
            }
            let result_name =
                unsafe { cstr_to_string(rk::rd_kafka_group_result_name(group_result)) }
                    .unwrap_or_default();
            if !result_name.is_empty() && result_name != group_id {
                continue;
            }
            if let Some((code, reason)) =
                error_string(unsafe { rk::rd_kafka_group_result_error(group_result) })
            {
                if code != 0 {
                    let reason = redact_secrets(&reason, secrets);
                    return Err(map_error_code(
                        code,
                        &format!("查询 Consumer Group「{group_id}」Offset 失败"),
                        &reason,
                    ));
                }
            }
            let partitions = unsafe { rk::rd_kafka_group_result_partitions(group_result) };
            for (topic, partition, offset, error) in tpl_entries(partitions) {
                if let Some(error) = error {
                    offset_errors.insert((topic, partition), redact_secrets(&error, secrets));
                    continue;
                }
                // Kafka 对未提交 Offset 返回 -1 / RD_KAFKA_OFFSET_INVALID(-1001)；
                // 有效 committed offset 从 0 开始。
                if offset >= 0 {
                    committed.insert((topic, partition), offset);
                }
            }
        }
    }

    // 3) 需要 LEO 的分区 = 已提交 Offset 的分区 ∪ 所有成员分配的分区。
    let mut assigned_set: HashSet<PartitionKey> = HashSet::new();
    for member in &members {
        for assigned in &member.assigned_partitions {
            assigned_set.insert((assigned.topic.clone(), assigned.partition));
        }
    }
    let mut needed: BTreeMap<PartitionKey, ()> = BTreeMap::new();
    for key in committed.keys() {
        needed.insert(key.clone(), ());
    }
    for key in &assigned_set {
        needed.insert(key.clone(), ());
    }
    for key in offset_errors.keys() {
        needed.insert(key.clone(), ());
    }

    let latest = if needed.is_empty() {
        HashMap::new()
    } else {
        latest_log_end_offsets(
            admin,
            &needed.keys().cloned().collect::<Vec<_>>(),
            timeout_ms,
            secrets,
        )?
    };

    let mut offsets = Vec::with_capacity(needed.len());
    let mut total_committed = 0i64;
    let mut total_leo = 0i64;
    let mut total_lag = 0i64;
    let mut committed_count = 0usize;
    let mut assigned_count = 0usize;
    for (topic, partition) in needed.keys() {
        let key = (topic.clone(), *partition);
        let committed_offset = committed.get(&key).copied();
        let (log_end_offset, leo_error) = latest.get(&key).cloned().unwrap_or((None, None));
        let lag = match (committed_offset, log_end_offset) {
            (Some(committed_offset), Some(log_end)) => Some((log_end - committed_offset).max(0)),
            _ => None,
        };
        let assigned = assigned_set.contains(&key);
        if committed_offset.is_some() {
            committed_count += 1;
            total_committed += committed_offset.unwrap_or(0);
        }
        if let Some(log_end) = log_end_offset {
            total_leo += log_end;
        }
        if let Some(lag_value) = lag {
            total_lag += lag_value;
        }
        if assigned {
            assigned_count += 1;
        }
        let error = offset_errors.get(&key).cloned().or(leo_error);
        offsets.push(ConsumerGroupOffset {
            topic: topic.clone(),
            partition: *partition,
            committed_offset,
            log_end_offset,
            lag,
            assigned,
            error,
        });
    }
    offsets.sort_by(|a, b| a.topic.cmp(&b.topic).then(a.partition.cmp(&b.partition)));

    let progress_percent = if total_leo > 0 {
        Some(((total_committed as f64 / total_leo as f64) * 100.0).clamp(0.0, 100.0))
    } else {
        None
    };
    let summary = ConsumerGroupSummaryStats {
        member_count: members.len(),
        partition_count: offsets.len(),
        assigned_partition_count: assigned_count,
        committed_partition_count: committed_count,
        total_committed_offset: total_committed,
        total_log_end_offset: total_leo,
        total_lag,
        progress_percent,
    };

    Ok(ConsumerGroupDetailData {
        group_id: group_id.to_string(),
        state,
        simple_consumer_group: simple,
        group_type,
        partition_assignor,
        coordinator,
        members,
        offsets,
        summary,
        simulated: false,
        queried_at_ms: now_ms(),
    })
}

struct GroupOffsetsBatchEntry {
    committed: HashMap<PartitionKey, i64>,
    errors: HashMap<PartitionKey, String>,
    group_error: Option<String>,
}

fn failed_offsets_entry(message: String) -> GroupOffsetsBatchEntry {
    GroupOffsetsBatchEntry {
        committed: HashMap::new(),
        errors: HashMap::new(),
        group_error: Some(message),
    }
}

/// 单个 Group 的 committed offset（只读）。Kafka Broker 对一个 ListConsumerGroupOffsets
/// 请求只接受单个 Group，因此调用方用有界并发多次调用本函数。
fn list_group_offsets_single(
    admin: &AdminClient<DefaultClientContext>,
    group_id: &str,
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
) -> Result<GroupOffsetsBatchEntry, OperationError> {
    let client = admin_client_ptr(admin);
    let request = ListGroupOffsetsRequest::new(group_id)?;
    let options = AdminOptions::new(
        client,
        rk::rd_kafka_admin_op_t::RD_KAFKA_ADMIN_OP_LISTCONSUMERGROUPOFFSETS,
        timeout_ms,
    )?;
    let queue = Queue::new(client)?;
    let mut request_ptrs = [request.0];
    unsafe {
        rk::rd_kafka_ListConsumerGroupOffsets(
            client,
            request_ptrs.as_mut_ptr(),
            1,
            options.0,
            queue.0,
        );
    }
    let event = AdminEvent::poll(&queue, timeout_ms)?;
    event.ensure_ok()?;
    let result = unsafe { rk::rd_kafka_event_ListConsumerGroupOffsets_result(event.0) };
    if result.is_null() {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            "Kafka Admin 未返回 ListConsumerGroupOffsets 结果",
        ));
    }
    let mut count: usize = 0;
    let groups = unsafe { rk::rd_kafka_ListConsumerGroupOffsets_result_groups(result, &mut count) };
    let mut entry = GroupOffsetsBatchEntry {
        committed: HashMap::new(),
        errors: HashMap::new(),
        group_error: None,
    };
    if groups.is_null() {
        return Ok(entry);
    }
    for index in 0..count {
        let group_result = unsafe { *groups.add(index) };
        if group_result.is_null() {
            continue;
        }
        let result_name = unsafe { cstr_to_string(rk::rd_kafka_group_result_name(group_result)) }
            .unwrap_or_default();
        if !result_name.is_empty() && result_name != group_id {
            continue;
        }
        if let Some((code, reason)) =
            error_string(unsafe { rk::rd_kafka_group_result_error(group_result) })
        {
            if code != 0 {
                entry.group_error = Some(redact_secrets(&reason, secrets));
                continue;
            }
        }
        let partitions = unsafe { rk::rd_kafka_group_result_partitions(group_result) };
        for (topic, partition, offset, error) in tpl_entries(partitions) {
            if let Some(error) = error {
                entry
                    .errors
                    .insert((topic, partition), redact_secrets(&error, secrets));
                continue;
            }
            if offset >= 0 {
                entry.committed.insert((topic, partition), offset);
            }
        }
    }
    Ok(entry)
}

/// 读取多个 Consumer Group 的 committed offset：单个 Group 错误不阻断其他 Group，
/// 通过有界并发限制同时在途的 Kafka Admin 请求数量，并受整体 deadline 约束。
fn list_groups_offsets_batch(
    admin: &AdminClient<DefaultClientContext>,
    group_ids: &[String],
    timeout_ms: u64,
    deadline: Instant,
    secrets: &crate::config::SecretBundle,
    concurrency: usize,
) -> HashMap<String, GroupOffsetsBatchEntry> {
    let outcomes = parallel_map(group_ids, concurrency, |group_id| {
        let entry = match remaining_timeout_ms(deadline, timeout_ms) {
            Some(remaining) => match list_group_offsets_single(admin, group_id, remaining, secrets)
            {
                Ok(entry) => entry,
                Err(err) => failed_offsets_entry(redact_secrets(&err.message, secrets)),
            },
            None => {
                failed_offsets_entry("查询超时：未在本次概览时间预算内完成（可重试）".to_string())
            }
        };
        (group_id.clone(), entry)
    });
    outcomes.into_iter().collect()
}

fn latest_log_end_offsets_batched(
    admin: &AdminClient<DefaultClientContext>,
    partitions: &[(String, i32)],
    timeout_ms: u64,
    deadline: Instant,
    secrets: &crate::config::SecretBundle,
) -> HashMap<PartitionKey, LatestOffsetInfo> {
    if partitions.is_empty() {
        return HashMap::new();
    }
    let chunks: Vec<Vec<(String, i32)>> = partitions
        .chunks(GROUP_LEO_BATCH_SIZE)
        .map(|chunk| chunk.to_vec())
        .collect();
    let outcomes = parallel_map(
        &chunks,
        GROUP_LEO_CONCURRENCY,
        |chunk| match remaining_timeout_ms(deadline, timeout_ms) {
            Some(remaining) => match latest_log_end_offsets(admin, chunk, remaining, secrets) {
                Ok(map) => map,
                Err(err) => {
                    let message = redact_secrets(&err.message, secrets);
                    chunk
                        .iter()
                        .map(|key| (key.clone(), (None, Some(message.clone()))))
                        .collect()
                }
            },
            None => {
                let message = "查询超时：未在本次概览时间预算内完成（可重试）".to_string();
                chunk
                    .iter()
                    .map(|key| (key.clone(), (None, Some(message.clone()))))
                    .collect()
            }
        },
    );
    let mut out = HashMap::new();
    for map in outcomes {
        out.extend(map);
    }
    out
}

struct GroupPartitionSummary {
    topic_count: usize,
    topics: Vec<String>,
    partition_count: usize,
    assigned_partition_count: usize,
    committed_partition_count: usize,
    lag_known_partition_count: usize,
    unassigned_partition_count: usize,
    lagging_partition_count: usize,
    total_committed_offset: i64,
    total_log_end_offset: i64,
    total_lag: i64,
    max_lag: i64,
}

/// 纯计算：按分区维度汇总 Topic 数、分配数、Committed / LEO / Lag。
///
/// LEO 或 Committed 缺失的分区不伪造 Lag，只计入 `lag_known_partition_count` 之外的
/// 已知信息；`unassigned_partition_count` 表示「没有活跃成员分配」的实时状态，
/// 不直接等同于消费故障（例如 Empty Group 的已提交分区均为未分配）。
fn summarize_group_partitions(
    group_keys: &BTreeSet<PartitionKey>,
    committed: &HashMap<PartitionKey, i64>,
    latest: &HashMap<PartitionKey, LatestOffsetInfo>,
    assigned: &HashSet<PartitionKey>,
) -> GroupPartitionSummary {
    let mut topics = BTreeSet::new();
    let mut committed_count = 0usize;
    let mut assigned_count = 0usize;
    let mut lag_known_count = 0usize;
    let mut lagging_count = 0usize;
    let mut total_committed = 0i64;
    let mut total_leo = 0i64;
    let mut total_lag = 0i64;
    let mut max_lag = 0i64;
    for key in group_keys {
        topics.insert(key.0.as_str());
        let committed_offset = committed.get(key).copied();
        let (log_end_offset, _) = latest.get(key).cloned().unwrap_or((None, None));
        let lag = match (committed_offset, log_end_offset) {
            (Some(committed), Some(log_end)) => Some((log_end - committed).max(0)),
            _ => None,
        };
        if let Some(committed) = committed_offset {
            committed_count += 1;
            total_committed += committed;
        }
        if let Some(log_end) = log_end_offset {
            total_leo += log_end;
        }
        if let Some(lag_value) = lag {
            lag_known_count += 1;
            total_lag += lag_value;
            max_lag = max_lag.max(lag_value);
            if lag_value > 0 {
                lagging_count += 1;
            }
        }
        if assigned.contains(key) {
            assigned_count += 1;
        }
    }
    GroupPartitionSummary {
        topic_count: topics.len(),
        topics: topics.into_iter().map(str::to_string).collect(),
        partition_count: group_keys.len(),
        assigned_partition_count: assigned_count,
        committed_partition_count: committed_count,
        lag_known_partition_count: lag_known_count,
        unassigned_partition_count: group_keys.len().saturating_sub(assigned_count),
        lagging_partition_count: lagging_count,
        total_committed_offset: total_committed,
        total_log_end_offset: total_leo,
        total_lag,
        max_lag,
    }
}

/// 批量查询 Consumer Group 的成员数、状态、分区 Lag 汇总（只读）。
///
/// - 可通过 `group_ids` 仅查询指定批次（UI 分批渐进加载），或用 `offset/limit` 分页；
/// - DescribeGroups 按批拆分，ListConsumerGroupOffsets 受 Broker 单 Group 限制按 Group
///   有界并发执行（不随数量无限增加并发），ListOffsets 按分区拆批；
/// - 单批次/单个 Group 失败记录到对应 `error`，其余 Group 继续返回；
/// - 整体受约 8s 内部预算约束，超时前返回已有结果并标记 `partial`。
pub(crate) fn consumer_group_overview(
    admin: &AdminClient<DefaultClientContext>,
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
    group_ids_filter: &[String],
    limit: Option<usize>,
    offset: usize,
) -> Result<ConsumerGroupOverviewData, OperationError> {
    let started = Instant::now();
    let budget_ms = timeout_ms.clamp(1_000, GROUP_OVERVIEW_BUDGET_MS);
    let deadline = started + Duration::from_millis(budget_ms);
    let list_timeout = remaining_timeout_ms(deadline, timeout_ms).unwrap_or(budget_ms);
    let listed = list_consumer_groups(admin, list_timeout, secrets)?;
    let total_group_count = listed.groups.len();
    if listed.groups.is_empty() {
        return Ok(ConsumerGroupOverviewData {
            groups: Vec::new(),
            simulated: false,
            queried_at_ms: now_ms(),
            total_group_count: 0,
            partial: false,
            failed_group_count: 0,
        });
    }
    let requested_filter: Option<HashSet<&str>> = if group_ids_filter.is_empty() {
        None
    } else {
        Some(group_ids_filter.iter().map(String::as_str).collect())
    };
    let target_groups: Vec<ConsumerGroupSummary> = listed
        .groups
        .into_iter()
        .filter(|group| {
            requested_filter
                .as_ref()
                .map(|set| set.contains(group.group_id.as_str()))
                .unwrap_or(true)
        })
        .skip(offset)
        .take(limit.unwrap_or(usize::MAX))
        .collect();
    if target_groups.is_empty() {
        return Ok(ConsumerGroupOverviewData {
            groups: Vec::new(),
            simulated: false,
            queried_at_ms: now_ms(),
            total_group_count,
            partial: false,
            failed_group_count: 0,
        });
    }
    let group_ids: Vec<String> = target_groups
        .iter()
        .map(|group| group.group_id.clone())
        .collect();

    // 1) DescribeGroups：按批拆分 + 有界并发；单批失败只影响该批 Group。
    let describe_started = Instant::now();
    let describe_chunks: Vec<Vec<String>> = group_ids
        .chunks(GROUP_DESCRIBE_BATCH_SIZE)
        .map(|chunk| chunk.to_vec())
        .collect();
    let describe_outcomes = parallel_map(&describe_chunks, GROUP_DESCRIBE_CONCURRENCY, |chunk| {
        let result = match remaining_timeout_ms(deadline, timeout_ms) {
            Some(remaining) => describe_groups_batch(admin, chunk, remaining, secrets)
                .map_err(|err| redact_secrets(&err.message, secrets)),
            None => Err("查询超时：未在本次概览时间预算内完成（可重试）".to_string()),
        };
        (chunk.clone(), result)
    });
    let mut described: HashMap<String, BatchGroupDescription> = HashMap::new();
    let mut describe_errors: HashMap<String, String> = HashMap::new();
    for (chunk, outcome) in describe_outcomes {
        match outcome {
            Ok(outcome) => {
                for (group_id, description) in outcome.described {
                    described.insert(group_id, description);
                }
                for (group_id, message) in outcome.errors {
                    describe_errors.insert(group_id, message);
                }
                for group_id in chunk {
                    if !described.contains_key(&group_id)
                        && !describe_errors.contains_key(&group_id)
                    {
                        describe_errors.insert(
                            group_id,
                            "Broker 未返回该 Consumer Group 的描述".to_string(),
                        );
                    }
                }
            }
            Err(message) => {
                for group_id in chunk {
                    describe_errors.insert(group_id, message.clone());
                }
            }
        }
    }

    let describe_ms = describe_started.elapsed().as_millis() as u64;

    // 2) ListConsumerGroupOffsets：librdkafka 限制单请求单 Group，有界并发 + 整体预算。
    let offsets_started = Instant::now();
    let offsets_by_group = list_groups_offsets_batch(
        admin,
        &group_ids,
        timeout_ms,
        deadline,
        secrets,
        GROUP_OFFSETS_CONCURRENCY,
    );
    let offsets_ms = offsets_started.elapsed().as_millis() as u64;

    let mut assigned_by_group: HashMap<String, HashSet<PartitionKey>> = HashMap::new();
    let mut needed: BTreeMap<PartitionKey, ()> = BTreeMap::new();
    for group_id in &group_ids {
        let mut assigned: HashSet<PartitionKey> = HashSet::new();
        if let Some(description) = described.get(group_id) {
            for member in &description.members {
                for (topic, partition) in &member.assignments {
                    assigned.insert((topic.clone(), *partition));
                }
            }
        }
        if let Some(offsets) = offsets_by_group.get(group_id) {
            for key in offsets.committed.keys() {
                needed.insert(key.clone(), ());
            }
            for key in offsets.errors.keys() {
                needed.insert(key.clone(), ());
            }
        }
        for key in &assigned {
            needed.insert(key.clone(), ());
        }
        assigned_by_group.insert(group_id.clone(), assigned);
    }

    // 3) ListOffsets：按分区拆批并限制并发；失败分区不伪造 Lag。
    let leo_started = Instant::now();
    let latest = if needed.is_empty() {
        HashMap::new()
    } else {
        let keys: Vec<PartitionKey> = needed.keys().cloned().collect();
        latest_log_end_offsets_batched(admin, &keys, timeout_ms, deadline, secrets)
    };
    let leo_ms = leo_started.elapsed().as_millis() as u64;

    let mut groups = Vec::with_capacity(target_groups.len());
    let mut failed_group_count = 0usize;
    for summary in target_groups {
        let description = described.get(&summary.group_id);
        let offsets = offsets_by_group.get(&summary.group_id);
        let assigned = assigned_by_group
            .get(&summary.group_id)
            .cloned()
            .unwrap_or_default();

        let mut group_keys: BTreeSet<PartitionKey> = BTreeSet::new();
        if let Some(offsets) = offsets {
            for key in offsets.committed.keys() {
                group_keys.insert(key.clone());
            }
            for key in offsets.errors.keys() {
                group_keys.insert(key.clone());
            }
        }
        for key in &assigned {
            group_keys.insert(key.clone());
        }

        let empty_committed = HashMap::new();
        let committed = offsets
            .map(|entry| &entry.committed)
            .unwrap_or(&empty_committed);
        let stats = summarize_group_partitions(&group_keys, committed, &latest, &assigned);

        let mut errors: Vec<String> = Vec::new();
        if let Some(message) = describe_errors.get(&summary.group_id) {
            errors.push(format!("DescribeGroup：{message}"));
        }
        if let Some(message) = offsets.and_then(|entry| entry.group_error.as_ref()) {
            errors.push(format!("Offset：{message}"));
        }
        if let Some((_, Some(message))) = group_keys
            .iter()
            .find_map(|key| latest.get(key).filter(|(_, error)| error.is_some()))
        {
            errors.push(format!("ListOffsets：{message}"));
        }
        let error = if errors.is_empty() {
            None
        } else {
            failed_group_count += 1;
            Some(errors.join("；"))
        };

        groups.push(ConsumerGroupLagSummary {
            group_id: summary.group_id,
            state: description
                .map(|value| value.state.clone())
                .unwrap_or_else(|| summary.state.clone()),
            simple_consumer_group: description
                .map(|value| value.simple)
                .unwrap_or(summary.simple_consumer_group),
            group_type: description
                .map(|value| value.group_type.clone())
                .unwrap_or_else(|| summary.group_type.clone()),
            member_count: description.map(|value| value.member_count).unwrap_or(0),
            topic_count: stats.topic_count,
            topics: stats.topics,
            partition_count: stats.partition_count,
            assigned_partition_count: stats.assigned_partition_count,
            committed_partition_count: stats.committed_partition_count,
            lag_known_partition_count: stats.lag_known_partition_count,
            unassigned_partition_count: stats.unassigned_partition_count,
            lagging_partition_count: stats.lagging_partition_count,
            total_committed_offset: stats.total_committed_offset,
            total_log_end_offset: stats.total_log_end_offset,
            total_lag: stats.total_lag,
            max_lag: stats.max_lag,
            error,
        });
    }
    groups.sort_by(|a, b| {
        b.total_lag
            .cmp(&a.total_lag)
            .then(a.group_id.cmp(&b.group_id))
    });
    let partial = failed_group_count > 0;
    tracing::info!(
        total_group_count,
        target_group_count = group_ids.len(),
        describe_chunks = describe_chunks.len(),
        offset_requests = group_ids.len(),
        offset_concurrency = GROUP_OFFSETS_CONCURRENCY,
        failed_group_count,
        partial,
        describe_ms,
        offsets_ms,
        leo_ms,
        elapsed_ms = started.elapsed().as_millis() as u64,
        "Consumer Group 概览查询完成"
    );
    Ok(ConsumerGroupOverviewData {
        groups,
        simulated: false,
        queried_at_ms: now_ms(),
        total_group_count,
        partial,
        failed_group_count,
    })
}

/// 使用 Kafka ListOffsets 一次查询多个分区的最新 Log End Offset。
fn latest_log_end_offsets(
    admin: &AdminClient<DefaultClientContext>,
    partitions: &[(String, i32)],
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
) -> Result<HashMap<PartitionKey, LatestOffsetInfo>, OperationError> {
    let client = admin_client_ptr(admin);
    let mut tpl = TopicPartitionList::new(partitions.len())?;
    for (topic, partition) in partitions {
        tpl.add_latest(topic, *partition)?;
    }
    let options = AdminOptions::new(
        client,
        rk::rd_kafka_admin_op_t::RD_KAFKA_ADMIN_OP_LISTOFFSETS,
        timeout_ms,
    )?;
    let queue = Queue::new(client)?;
    unsafe {
        rk::rd_kafka_ListOffsets(client, tpl.0, options.0, queue.0);
    }
    let event = AdminEvent::poll(&queue, timeout_ms)?;
    event.ensure_ok()?;
    let result = unsafe { rk::rd_kafka_event_ListOffsets_result(event.0) };
    if result.is_null() {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            "Kafka Admin 未返回 ListOffsets 结果",
        ));
    }
    let mut count: usize = 0;
    let infos = unsafe { rk::rd_kafka_ListOffsets_result_infos(result, &mut count) };
    let mut out = HashMap::new();
    if !infos.is_null() {
        for index in 0..count {
            let info = unsafe { *infos.add(index) };
            if info.is_null() {
                continue;
            }
            let partition_ptr = unsafe { rk::rd_kafka_ListOffsetsResultInfo_topic_partition(info) };
            if partition_ptr.is_null() {
                continue;
            }
            let elem = unsafe { &*partition_ptr };
            let topic = cstr_topic(elem.topic);
            if topic.is_empty() {
                continue;
            }
            let error = if elem.err == rk::rd_kafka_resp_err_t::RD_KAFKA_RESP_ERR_NO_ERROR {
                None
            } else {
                unsafe { cstr_to_string(rk::rd_kafka_err2str(elem.err)) }
                    .map(|reason| redact_secrets(&reason, secrets))
                    .filter(|reason| !reason.is_empty())
            };
            let offset = if error.is_none() && elem.offset >= 0 {
                Some(elem.offset)
            } else {
                None
            };
            out.insert((topic, elem.partition), (offset, error));
        }
    }
    Ok(out)
}

struct BatchGroupMember {
    member_id: String,
    client_id: String,
    client_host: String,
    group_instance_id: Option<String>,
    assignments: Vec<(String, i32)>,
}

struct BatchGroupDescription {
    state: String,
    simple: bool,
    group_type: String,
    member_count: usize,
    members: Vec<BatchGroupMember>,
}

#[derive(Default)]
struct DescribeGroupsOutcome {
    described: HashMap<String, BatchGroupDescription>,
    errors: HashMap<String, String>,
}

/// 一次 Admin 请求描述少量多个 Consumer Group（成员、分配、状态），单个 Group
/// 错误记录到 `errors`，不阻断同批其他 Group。
fn describe_groups_batch(
    admin: &AdminClient<DefaultClientContext>,
    group_ids: &[String],
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
) -> Result<DescribeGroupsOutcome, OperationError> {
    if group_ids.is_empty() {
        return Ok(DescribeGroupsOutcome::default());
    }
    let client = admin_client_ptr(admin);
    let cstrings: Vec<CString> = group_ids
        .iter()
        .map(|group_id| {
            CString::new(group_id.as_str()).map_err(|_| {
                OperationError::new(
                    ErrorCode::InvalidRequest,
                    "Consumer Group ID 包含非法字符 NUL",
                )
            })
        })
        .collect::<Result<_, _>>()?;
    let mut pointers: Vec<*const c_char> = cstrings.iter().map(|value| value.as_ptr()).collect();
    let options = AdminOptions::new(
        client,
        rk::rd_kafka_admin_op_t::RD_KAFKA_ADMIN_OP_DESCRIBECONSUMERGROUPS,
        timeout_ms,
    )?;
    let queue = Queue::new(client)?;
    unsafe {
        rk::rd_kafka_DescribeConsumerGroups(
            client,
            pointers.as_mut_ptr(),
            pointers.len(),
            options.0,
            queue.0,
        );
    }
    let event = AdminEvent::poll(&queue, timeout_ms)?;
    event.ensure_ok()?;
    let result = unsafe { rk::rd_kafka_event_DescribeConsumerGroups_result(event.0) };
    if result.is_null() {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            "Kafka Admin 未返回 DescribeConsumerGroups 结果",
        ));
    }
    let mut count: usize = 0;
    let descriptions =
        unsafe { rk::rd_kafka_DescribeConsumerGroups_result_groups(result, &mut count) };
    let mut outcome = DescribeGroupsOutcome::default();
    if descriptions.is_null() {
        return Ok(outcome);
    }
    for index in 0..count {
        let description = unsafe { *descriptions.add(index) };
        if description.is_null() {
            continue;
        }
        let group_id =
            unsafe { cstr_to_string(rk::rd_kafka_ConsumerGroupDescription_group_id(description)) }
                .unwrap_or_default();
        if group_id.is_empty() {
            continue;
        }
        if let Some((code, reason)) =
            error_string(unsafe { rk::rd_kafka_ConsumerGroupDescription_error(description) })
        {
            if code != 0 {
                outcome
                    .errors
                    .insert(group_id, redact_secrets(&reason, secrets));
                continue;
            }
        }
        let state =
            group_state_name(unsafe { rk::rd_kafka_ConsumerGroupDescription_state(description) });
        let simple = unsafe {
            rk::rd_kafka_ConsumerGroupDescription_is_simple_consumer_group(description) != 0
        };
        let group_type =
            group_type_name(unsafe { rk::rd_kafka_ConsumerGroupDescription_type(description) });
        let member_count =
            unsafe { rk::rd_kafka_ConsumerGroupDescription_member_count(description) };
        let mut members = Vec::with_capacity(member_count);
        for member_index in 0..member_count {
            let member_ptr =
                unsafe { rk::rd_kafka_ConsumerGroupDescription_member(description, member_index) };
            if member_ptr.is_null() {
                continue;
            }
            let assignment = unsafe { rk::rd_kafka_MemberDescription_assignment(member_ptr) };
            let assignments = if assignment.is_null() {
                Vec::new()
            } else {
                let tpl = unsafe { rk::rd_kafka_MemberAssignment_partitions(assignment) };
                tpl_entries(tpl)
                    .into_iter()
                    .map(|(topic, partition, _, _)| (topic, partition))
                    .collect()
            };
            members.push(BatchGroupMember {
                member_id: unsafe {
                    cstr_to_string(rk::rd_kafka_MemberDescription_consumer_id(member_ptr))
                }
                .unwrap_or_default(),
                client_id: unsafe {
                    cstr_to_string(rk::rd_kafka_MemberDescription_client_id(member_ptr))
                }
                .unwrap_or_default(),
                client_host: unsafe {
                    cstr_to_string(rk::rd_kafka_MemberDescription_host(member_ptr))
                }
                .unwrap_or_default(),
                group_instance_id: unsafe {
                    cstr_to_string(rk::rd_kafka_MemberDescription_group_instance_id(member_ptr))
                }
                .filter(|value| !value.is_empty()),
                assignments,
            });
        }
        outcome.described.insert(
            group_id,
            BatchGroupDescription {
                state,
                simple,
                group_type,
                member_count,
                members,
            },
        );
    }
    Ok(outcome)
}

/// 查询单个 Group 在指定 Topic 各 Partition 上的 committed offset。
///
/// ListConsumerGroupOffsets 可通过 partitions 参数只请求目标 Topic 的分区，
/// 避免读取 Group 在其他 Topic 上的全部 Offset。
fn list_group_topic_offsets(
    admin: &AdminClient<DefaultClientContext>,
    group_id: &str,
    topic: &str,
    partitions: &[i32],
    timeout_ms: u64,
) -> Result<GroupTopicOffsets, OperationError> {
    let mut partition_filter = TopicPartitionList::new(partitions.len())?;
    for partition in partitions {
        partition_filter.add_latest(topic, *partition)?;
    }
    let client = admin_client_ptr(admin);
    let request = ListGroupOffsetsRequest::with_partitions(group_id, partition_filter.0)?;
    let options = AdminOptions::new(
        client,
        rk::rd_kafka_admin_op_t::RD_KAFKA_ADMIN_OP_LISTCONSUMERGROUPOFFSETS,
        timeout_ms,
    )?;
    let queue = Queue::new(client)?;
    let mut request_ptrs = [request.0];
    unsafe {
        rk::rd_kafka_ListConsumerGroupOffsets(
            client,
            request_ptrs.as_mut_ptr(),
            request_ptrs.len(),
            options.0,
            queue.0,
        );
    }
    let event = AdminEvent::poll(&queue, timeout_ms)?;
    event.ensure_ok()?;
    let result = unsafe { rk::rd_kafka_event_ListConsumerGroupOffsets_result(event.0) };
    if result.is_null() {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            "Kafka Admin 未返回 ListConsumerGroupOffsets 结果",
        ));
    }
    let mut group_count: usize = 0;
    let groups =
        unsafe { rk::rd_kafka_ListConsumerGroupOffsets_result_groups(result, &mut group_count) };
    let mut committed = HashMap::new();
    let mut errors = HashMap::new();
    if groups.is_null() {
        return Ok((committed, errors));
    }
    for index in 0..group_count {
        let group_result = unsafe { *groups.add(index) };
        if group_result.is_null() {
            continue;
        }
        let result_name = unsafe { cstr_to_string(rk::rd_kafka_group_result_name(group_result)) }
            .unwrap_or_default();
        if !result_name.is_empty() && result_name != group_id {
            continue;
        }
        if let Some((code, reason)) =
            error_string(unsafe { rk::rd_kafka_group_result_error(group_result) })
        {
            if code != 0 {
                return Err(map_error_code(
                    code,
                    "查询 Consumer Group Offset 失败",
                    &reason,
                ));
            }
        }
        let partitions = unsafe { rk::rd_kafka_group_result_partitions(group_result) };
        for (topic, partition, offset, error) in tpl_entries(partitions) {
            let _ = topic;
            if let Some(error) = error {
                errors.insert(partition, error);
            } else if offset >= 0 {
                committed.insert(partition, offset);
            }
        }
    }
    Ok((committed, errors))
}

/// 列出引用了指定 Topic 的 Consumer Groups（当前有成员分配或存在已提交 Offset）。
///
/// 只读查询：先用一次 DescribeConsumerGroups 批量读取全部 Group 的成员分配，
/// 再对每个 Group 只请求本 Topic 分区的 committed offset，最后用一次 ListOffsets
/// 批量读取本 Topic 的 LEO；不会加入 Group、不会提交或修改 Offset。
pub(crate) fn topic_consumer_groups(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
) -> Result<crate::protocol::TopicConsumersData, OperationError> {
    if topic.trim().is_empty() {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            "Topic 名称不能为空",
        ));
    }
    let started = Instant::now();
    // Topic 消费者查询会对全部 Group 逐个读取 Offset，给足总预算；
    // 单次 Admin 请求仍受连接 timeout_ms 限制。
    let budget_ms = timeout_ms
        .clamp(1_000, GROUP_OVERVIEW_BUDGET_MS)
        .max(12_000);
    let deadline = started + Duration::from_millis(budget_ms);
    let listed = list_consumer_groups(
        admin,
        remaining_timeout_ms(deadline, timeout_ms).unwrap_or(budget_ms),
        secrets,
    )?;
    if listed.groups.is_empty() {
        return Ok(crate::protocol::TopicConsumersData {
            topic: topic.to_string(),
            groups: Vec::new(),
            simulated: false,
            queried_at_ms: now_ms(),
            partial: false,
            failed_group_count: 0,
            error: None,
        });
    }
    let group_ids: Vec<String> = listed
        .groups
        .iter()
        .map(|group| group.group_id.clone())
        .collect();

    // DescribeGroups 按批拆分 + 有界并发，避免大集群单请求响应过大。
    let describe_chunks: Vec<Vec<String>> = group_ids
        .chunks(GROUP_DESCRIBE_BATCH_SIZE)
        .map(|chunk| chunk.to_vec())
        .collect();
    let describe_outcomes = parallel_map(&describe_chunks, GROUP_DESCRIBE_CONCURRENCY, |chunk| {
        let result = match remaining_timeout_ms(deadline, timeout_ms) {
            Some(remaining) => describe_groups_batch(admin, chunk, remaining, secrets)
                .map_err(|err| redact_secrets(&err.message, secrets)),
            None => Err("查询超时：未在本次查询时间预算内完成（可重试）".to_string()),
        };
        (chunk.clone(), result)
    });
    let mut described: HashMap<String, BatchGroupDescription> = HashMap::new();
    let mut failed_group_ids: HashSet<String> = HashSet::new();
    let mut first_error: Option<String> = None;
    for (chunk, outcome) in describe_outcomes {
        match outcome {
            Ok(outcome) => {
                for (group_id, description) in outcome.described {
                    described.insert(group_id, description);
                }
                for (group_id, message) in outcome.errors {
                    first_error.get_or_insert_with(|| message.clone());
                    failed_group_ids.insert(group_id);
                }
            }
            Err(message) => {
                first_error.get_or_insert_with(|| message.clone());
                for group_id in chunk {
                    failed_group_ids.insert(group_id);
                }
            }
        }
    }

    // 只请求本 Topic 的分区，减少每个 Group 的 Offset 响应数据量。
    let topic_meta = crate::kafka::topic_detail_metadata(admin, topic, timeout_ms, secrets)?;
    let mut topic_partitions: Vec<i32> = topic_meta
        .partitions
        .iter()
        .map(|partition| partition.id)
        .collect();
    topic_partitions.sort_unstable();
    topic_partitions.dedup();
    if topic_partitions.is_empty() {
        return Ok(crate::protocol::TopicConsumersData {
            topic: topic.to_string(),
            groups: Vec::new(),
            simulated: false,
            queried_at_ms: now_ms(),
            partial: false,
            failed_group_count: 0,
            error: None,
        });
    }

    // 每个 Group 一个受限范围 Offset 请求；Broker 限制单请求单 Group，使用有界并发。
    let offset_outcomes = parallel_map(&group_ids, GROUP_OFFSETS_CONCURRENCY, |group_id| {
        let outcome = match remaining_timeout_ms(deadline, timeout_ms) {
            Some(remaining) => {
                list_group_topic_offsets(admin, group_id, topic, &topic_partitions, remaining)
                    .map_err(|err| (err.code, redact_secrets(&err.message, secrets)))
            }
            None => Err((
                ErrorCode::RequestTimeout,
                "查询超时：未在本次查询时间预算内完成（可重试）".to_string(),
            )),
        };
        (group_id.clone(), outcome)
    });
    let mut offsets_by_group: HashMap<String, GroupTopicOffsets> = HashMap::new();
    let mut offset_errors_by_group: HashMap<String, String> = HashMap::new();
    for (group_id, outcome) in offset_outcomes {
        match outcome {
            Ok(result) => {
                offsets_by_group.insert(group_id, result);
            }
            Err((code, message)) => {
                if code == ErrorCode::GroupNotFound {
                    continue;
                }
                first_error.get_or_insert_with(|| message.clone());
                offset_errors_by_group.insert(group_id, message);
            }
        }
    }

    struct GroupCandidate {
        summary: ConsumerGroupSummary,
        description: BatchGroupDescription,
        members: Vec<crate::protocol::TopicConsumerMember>,
        committed: HashMap<i32, i64>,
        errors: HashMap<i32, String>,
    }
    let mut candidates: Vec<GroupCandidate> = Vec::new();
    for summary in listed.groups {
        if failed_group_ids.contains(&summary.group_id) {
            continue;
        }
        let Some(description) = described.get(&summary.group_id) else {
            failed_group_ids.insert(summary.group_id);
            continue;
        };
        let offset_error = offset_errors_by_group.remove(&summary.group_id);
        let (committed, mut errors) = offsets_by_group
            .remove(&summary.group_id)
            .unwrap_or_default();
        let members: Vec<crate::protocol::TopicConsumerMember> = description
            .members
            .iter()
            .filter_map(|member| {
                let assigned: Vec<i32> = member
                    .assignments
                    .iter()
                    .filter(|(assigned_topic, _)| assigned_topic == topic)
                    .map(|(_, partition)| *partition)
                    .collect();
                if assigned.is_empty() {
                    return None;
                }
                Some(crate::protocol::TopicConsumerMember {
                    member_id: member.member_id.clone(),
                    client_id: member.client_id.clone(),
                    client_host: member.client_host.clone(),
                    group_instance_id: member.group_instance_id.clone(),
                    assigned_partitions: assigned,
                })
            })
            .collect();
        if members.is_empty() {
            if offset_error.is_some() || (committed.is_empty() && errors.is_empty()) {
                continue;
            }
        }
        if let Some(message) = offset_error {
            for partition in &topic_partitions {
                errors.entry(*partition).or_insert_with(|| message.clone());
            }
        }
        candidates.push(GroupCandidate {
            summary,
            description: BatchGroupDescription {
                state: description.state.clone(),
                simple: description.simple,
                group_type: description.group_type.clone(),
                member_count: description.member_count,
                members: Vec::new(),
            },
            members,
            committed,
            errors,
        });
    }
    if candidates.is_empty() {
        let failed_group_count = failed_group_ids.len();
        return Ok(crate::protocol::TopicConsumersData {
            topic: topic.to_string(),
            groups: Vec::new(),
            simulated: false,
            queried_at_ms: now_ms(),
            partial: failed_group_count > 0,
            failed_group_count,
            error: first_error,
        });
    }

    let needed: Vec<PartitionKey> = topic_partitions
        .iter()
        .map(|partition| (topic.to_string(), *partition))
        .collect();
    let latest = latest_log_end_offsets_batched(admin, &needed, timeout_ms, deadline, secrets);

    let mut groups = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let mut assigned_set: HashSet<i32> = HashSet::new();
        for member in &candidate.members {
            for partition in &member.assigned_partitions {
                assigned_set.insert(*partition);
            }
        }
        let mut offsets = Vec::new();
        let mut total_lag = 0i64;
        let mut max_lag = 0i64;
        let mut committed_count = 0usize;
        let mut assigned_count = 0usize;
        for partition in &topic_partitions {
            let committed_offset = candidate.committed.get(partition).copied();
            let error = candidate.errors.get(partition).cloned();
            let assigned = assigned_set.contains(partition);
            if committed_offset.is_none() && error.is_none() && !assigned {
                continue;
            }
            let (log_end_offset, leo_error) = latest
                .get(&(topic.to_string(), *partition))
                .cloned()
                .unwrap_or((None, None));
            let lag = match (committed_offset, log_end_offset) {
                (Some(committed), Some(log_end)) => Some((log_end - committed).max(0)),
                _ => None,
            };
            if committed_offset.is_some() {
                committed_count += 1;
            }
            if assigned {
                assigned_count += 1;
            }
            if let Some(lag_value) = lag {
                total_lag += lag_value;
                max_lag = max_lag.max(lag_value);
            }
            offsets.push(ConsumerGroupOffset {
                topic: topic.to_string(),
                partition: *partition,
                committed_offset,
                log_end_offset,
                lag,
                assigned,
                error: error.or(leo_error),
            });
        }
        if offsets.is_empty() {
            continue;
        }
        groups.push(crate::protocol::TopicConsumerGroup {
            group_id: candidate.summary.group_id,
            state: candidate.description.state,
            simple_consumer_group: candidate.description.simple,
            group_type: candidate.description.group_type,
            member_count: candidate.description.member_count,
            topic_member_count: candidate.members.len(),
            members: candidate.members,
            offsets,
            committed_partition_count: committed_count,
            assigned_partition_count: assigned_count,
            total_lag,
            max_lag,
        });
    }
    groups.sort_by(|a, b| b.max_lag.cmp(&a.max_lag).then(a.group_id.cmp(&b.group_id)));
    let failed_group_count = failed_group_ids.len();
    let partial = failed_group_count > 0;
    tracing::info!(
        topic,
        listed_groups = group_ids.len(),
        returned_groups = groups.len(),
        describe_chunks = describe_chunks.len(),
        offset_requests = group_ids.len(),
        offset_concurrency = GROUP_OFFSETS_CONCURRENCY,
        failed_group_count,
        partial,
        elapsed_ms = started.elapsed().as_millis() as u64,
        "Topic Consumer Groups 查询完成"
    );
    Ok(crate::protocol::TopicConsumersData {
        topic: topic.to_string(),
        groups,
        simulated: false,
        queried_at_ms: now_ms(),
        partial,
        failed_group_count,
        error: first_error,
    })
}

/// 针对某条消息的 Partition + Offset，按各 Consumer Group 的 committed Offset
/// 推断消费进度；不伪造「每条消息被哪个消费者实例处理」的事实。
pub(crate) fn message_consumer_status(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    partition: i32,
    offset: i64,
    timeout_ms: u64,
    secrets: &crate::config::SecretBundle,
) -> Result<crate::protocol::MessageConsumersData, OperationError> {
    if offset < 0 {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            "Message Offset 必须 >= 0",
        ));
    }
    let consumers = topic_consumer_groups(admin, topic, timeout_ms, secrets)?;
    let groups = consumers
        .groups
        .into_iter()
        .map(|group| {
            let partition_offset = group
                .offsets
                .iter()
                .find(|offset_item| offset_item.partition == partition);
            let committed_offset = partition_offset.and_then(|item| item.committed_offset);
            let status = match committed_offset {
                Some(committed) if committed > offset => "consumed",
                Some(committed) if committed == offset => "pending",
                Some(_) => "behind",
                None => "unknown",
            };
            let members: Vec<crate::protocol::TopicConsumerMember> = group
                .members
                .iter()
                .filter(|member| member.assigned_partitions.contains(&partition))
                .cloned()
                .collect();
            crate::protocol::MessageConsumerGroup {
                group_id: group.group_id,
                state: group.state,
                simple_consumer_group: group.simple_consumer_group,
                group_type: group.group_type,
                committed_offset,
                log_end_offset: partition_offset.and_then(|item| item.log_end_offset),
                lag: partition_offset.and_then(|item| item.lag),
                assigned: !members.is_empty(),
                members,
                status: status.to_string(),
            }
        })
        .collect();
    Ok(crate::protocol::MessageConsumersData {
        topic: topic.to_string(),
        partition,
        offset,
        groups,
        simulated: false,
        queried_at_ms: now_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_group_partitions_counts_topics_lag_and_unassigned() {
        let mut keys = BTreeSet::new();
        for (topic, partition) in [("orders", 0), ("orders", 1), ("payments", 0), ("events", 2)] {
            keys.insert((topic.to_string(), partition));
        }
        let mut committed = HashMap::new();
        committed.insert(("orders".to_string(), 0), 10i64);
        committed.insert(("orders".to_string(), 1), 20i64);
        committed.insert(("payments".to_string(), 0), 5i64);
        // ("events", 2) 没有 committed offset，不伪造 Lag。
        let mut latest = HashMap::new();
        latest.insert(("orders".to_string(), 0), (Some(15i64), None));
        latest.insert(("orders".to_string(), 1), (Some(20i64), None));
        latest.insert(("payments".to_string(), 0), (Some(30i64), None));
        latest.insert(("events".to_string(), 2), (Some(7i64), None));
        let mut assigned = HashSet::new();
        assigned.insert(("orders".to_string(), 0));
        assigned.insert(("orders".to_string(), 1));
        assigned.insert(("events".to_string(), 2));

        let stats = summarize_group_partitions(&keys, &committed, &latest, &assigned);
        assert_eq!(stats.topic_count, 3);
        assert_eq!(stats.topics, vec!["events", "orders", "payments"]);
        assert_eq!(stats.partition_count, 4);
        assert_eq!(stats.assigned_partition_count, 3);
        assert_eq!(stats.committed_partition_count, 3);
        assert_eq!(stats.lag_known_partition_count, 3);
        assert_eq!(stats.unassigned_partition_count, 1);
        assert_eq!(stats.lagging_partition_count, 2);
        assert_eq!(stats.total_committed_offset, 35);
        assert_eq!(stats.total_log_end_offset, 72);
        assert_eq!(stats.total_lag, 30);
        assert_eq!(stats.max_lag, 25);
    }

    #[test]
    fn summarize_group_partitions_handles_empty_group() {
        let mut keys = BTreeSet::new();
        keys.insert(("orders".to_string(), 0));
        keys.insert(("orders".to_string(), 1));
        let mut committed = HashMap::new();
        committed.insert(("orders".to_string(), 0), 4i64);
        let mut latest = HashMap::new();
        latest.insert(("orders".to_string(), 0), (Some(10i64), None));
        latest.insert(("orders".to_string(), 1), (Some(3i64), None));
        let assigned = HashSet::new();

        let stats = summarize_group_partitions(&keys, &committed, &latest, &assigned);
        assert_eq!(stats.topic_count, 1);
        assert_eq!(stats.unassigned_partition_count, 2);
        assert_eq!(stats.lag_known_partition_count, 1);
        assert_eq!(stats.lagging_partition_count, 1);
        assert_eq!(stats.total_lag, 6);
    }
}
