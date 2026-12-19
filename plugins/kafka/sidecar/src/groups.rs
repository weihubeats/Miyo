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
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::ptr;

use crate::config::redact_secrets;
use crate::protocol::{
    ConsumerGroupCoordinator, ConsumerGroupDetailData, ConsumerGroupListData, ConsumerGroupMember,
    ConsumerGroupMemberPartition, ConsumerGroupOffset, ConsumerGroupSummary,
    ConsumerGroupSummaryStats, ErrorCode, OperationError,
};

const GROUP_NOT_FOUND_CODE: i32 = 69; // RD_KAFKA_RESP_ERR_GROUP_ID_NOT_FOUND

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

/// 一次 Admin 请求描述多个 Consumer Group（成员、分配、状态）。
fn describe_groups_batch(
    admin: &AdminClient<DefaultClientContext>,
    group_ids: &[String],
    timeout_ms: u64,
) -> Result<HashMap<String, BatchGroupDescription>, OperationError> {
    if group_ids.is_empty() {
        return Ok(HashMap::new());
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
    let mut described = HashMap::new();
    if descriptions.is_null() {
        return Ok(described);
    }
    for index in 0..count {
        let description = unsafe { *descriptions.add(index) };
        if description.is_null() {
            continue;
        }
        if let Some((code, _)) =
            error_string(unsafe { rk::rd_kafka_ConsumerGroupDescription_error(description) })
        {
            if code != 0 {
                continue;
            }
        }
        let group_id =
            unsafe { cstr_to_string(rk::rd_kafka_ConsumerGroupDescription_group_id(description)) }
                .unwrap_or_default();
        if group_id.is_empty() {
            continue;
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
        described.insert(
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
    Ok(described)
}

/// 查询单个 Group 在指定 Topic 各 Partition 上的 committed offset。
///
/// ListConsumerGroupOffsets 可通过 partitions 参数只请求目标 Topic 的分区，
/// 避免读取 Group 在其他 Topic 上的全部 Offset。
fn list_group_topic_offsets(
    admin: &AdminClient<DefaultClientContext>,
    group_id: &str,
    partitions: *const rk::rd_kafka_topic_partition_list_t,
    timeout_ms: u64,
) -> Result<GroupTopicOffsets, OperationError> {
    let client = admin_client_ptr(admin);
    let request = ListGroupOffsetsRequest::with_partitions(group_id, partitions)?;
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
    let listed = list_consumer_groups(admin, timeout_ms, secrets)?;
    if listed.groups.is_empty() {
        return Ok(crate::protocol::TopicConsumersData {
            topic: topic.to_string(),
            groups: Vec::new(),
            simulated: false,
            queried_at_ms: now_ms(),
        });
    }
    let group_ids: Vec<String> = listed
        .groups
        .iter()
        .map(|group| group.group_id.clone())
        .collect();
    let described = describe_groups_batch(admin, &group_ids, timeout_ms)?;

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
        });
    }
    let mut partition_filter = TopicPartitionList::new(topic_partitions.len())?;
    for partition in &topic_partitions {
        partition_filter.add_latest(topic, *partition)?;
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
        let Some(description) = described.get(&summary.group_id) else {
            continue;
        };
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
        let (committed, errors) = match list_group_topic_offsets(
            admin,
            &summary.group_id,
            partition_filter.0,
            timeout_ms,
        ) {
            Ok(result) => result,
            Err(err) if err.code == ErrorCode::GroupNotFound => continue,
            Err(err) => return Err(err),
        };
        if members.is_empty() && committed.is_empty() && errors.is_empty() {
            continue;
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
        return Ok(crate::protocol::TopicConsumersData {
            topic: topic.to_string(),
            groups: Vec::new(),
            simulated: false,
            queried_at_ms: now_ms(),
        });
    }

    let needed: Vec<PartitionKey> = topic_partitions
        .iter()
        .map(|partition| (topic.to_string(), *partition))
        .collect();
    let latest = latest_log_end_offsets(admin, &needed, timeout_ms, secrets)?;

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
    Ok(crate::protocol::TopicConsumersData {
        topic: topic.to_string(),
        groups,
        simulated: false,
        queried_at_ms: now_ms(),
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
