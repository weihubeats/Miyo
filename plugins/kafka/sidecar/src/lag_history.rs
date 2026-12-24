//! Consumer Lag 历史趋势：本地文件持久化 + 只读采样统计。
//!
//! 设计约束：
//! - 仅本机文件（`MIYO_PLUGIN_DATA_DIR/lag_history.json`），不引入 Redis / MinIO / Prometheus；
//! - 只对用户显式关注的 Group 采样，不默认轮询大集群全部 Group；
//! - 所有样本必须由真实 Kafka Admin 只读查询产生，失败不补点、不伪造；
//! - 一个后台 Tokio 任务驱动采样，Admin 调用走 `spawn_blocking`，单飞互斥，
//!   不阻塞 RPC 主循环，也不影响生产 / 消费任务。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::protocol::{
    ErrorCode, LagHistoryGetData, LagHistoryGroupData, LagHistoryStats, LagHistoryWatchData,
    LagPartitionSample, LagPartitionStats, LagSample, LagSampleStatus, LagTopicStats,
    OperationError,
};

pub(crate) const DEFAULT_SAMPLE_INTERVAL_MS: u64 = 30_000;
pub(crate) const MIN_SAMPLE_INTERVAL_MS: u64 = 10_000;
pub(crate) const MAX_SAMPLE_INTERVAL_MS: u64 = 300_000;
pub(crate) const DEFAULT_RETENTION_MS: u64 = 6 * 60 * 60 * 1000;
pub(crate) const MAX_RETENTION_MS: u64 = 24 * 60 * 60 * 1000;
pub(crate) const MAX_SAMPLES_PER_GROUP: usize = 2880;
pub(crate) const MAX_WATCHED_GROUPS: usize = 50;
pub(crate) const MAX_STORE_BYTES: usize = 32 * 1024 * 1024;
/// 后台采样器的检查节拍；实际采样由每个集群的 sample_interval_ms 控制。
pub(crate) const SAMPLER_TICK_MS: u64 = 5_000;
/// 连续失败时的最大退避间隔。
pub(crate) const MAX_BACKOFF_MS: u64 = 300_000;
/// 认定为「异常增长」的 Lag 增速阈值（条/分钟），需至少 3 个采样点。
pub(crate) const ABNORMAL_GROWTH_PER_MIN: f64 = 60.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ClusterHistoryState {
    #[serde(default)]
    pub watched_groups: Vec<String>,
    #[serde(default = "default_sample_interval_ms")]
    pub sample_interval_ms: u64,
    #[serde(default = "default_retention_ms")]
    pub retention_ms: u64,
    #[serde(default)]
    pub last_sample: Option<LagSampleStatus>,
    #[serde(default)]
    pub consecutive_failures: u32,
    #[serde(default)]
    pub samples: BTreeMap<String, Vec<LagSample>>,
}

impl Default for ClusterHistoryState {
    fn default() -> Self {
        Self {
            watched_groups: Vec::new(),
            sample_interval_ms: DEFAULT_SAMPLE_INTERVAL_MS,
            retention_ms: DEFAULT_RETENTION_MS,
            last_sample: None,
            consecutive_failures: 0,
            samples: BTreeMap::new(),
        }
    }
}

fn default_sample_interval_ms() -> u64 {
    DEFAULT_SAMPLE_INTERVAL_MS
}

fn default_retention_ms() -> u64 {
    DEFAULT_RETENTION_MS
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PersistedLagHistory {
    pub version: u32,
    #[serde(default)]
    pub clusters: BTreeMap<String, ClusterHistoryState>,
}

impl Default for PersistedLagHistory {
    fn default() -> Self {
        Self {
            version: 1,
            clusters: BTreeMap::new(),
        }
    }
}

pub(crate) struct LagHistoryStore {
    path: PathBuf,
    state: Mutex<PersistedLagHistory>,
    load_error: Option<String>,
    last_persist_error: Mutex<Option<String>>,
}

#[derive(Debug, Clone)]
pub(crate) struct SamplingTarget {
    pub connection_id: String,
    pub group_ids: Vec<String>,
    pub sample_interval_ms: u64,
    pub last_sample_at_ms: Option<i64>,
    pub consecutive_failures: u32,
}

impl LagHistoryStore {
    pub fn open(plugin_data_dir: &Path) -> Self {
        let path = plugin_data_dir.join("lag_history.json");
        let mut load_error = None;
        let mut state = PersistedLagHistory::default();
        if path.exists() {
            match std::fs::read_to_string(&path)
                .map_err(|err| format!("读取 Lag 历史文件失败：{err}"))
                .and_then(|text| {
                    serde_json::from_str::<PersistedLagHistory>(&text)
                        .map_err(|err| format!("Lag 历史文件损坏：{err}"))
                }) {
                Ok(persisted) => state = persisted,
                Err(err) => {
                    let backup = path.with_extension("corrupt.json");
                    let _ = std::fs::copy(&path, &backup);
                    load_error = Some(err);
                }
            }
        }
        Self {
            path,
            state: Mutex::new(state),
            load_error,
            last_persist_error: Mutex::new(None),
        }
    }

    pub fn load_error(&self) -> Option<String> {
        self.load_error.clone()
    }

    pub fn persist_error(&self) -> Option<String> {
        self.last_persist_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn file_size_bytes(&self) -> u64 {
        std::fs::metadata(&self.path)
            .map(|meta| meta.len())
            .unwrap_or(0)
    }

    fn guard(&self) -> Result<std::sync::MutexGuard<'_, PersistedLagHistory>, OperationError> {
        if let Some(err) = &self.load_error {
            return Err(OperationError::new(ErrorCode::Internal, err.clone()));
        }
        Ok(self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    fn persist(&self, state: &PersistedLagHistory) -> Result<(), OperationError> {
        let body = serde_json::to_vec(state).map_err(|err| {
            OperationError::new(ErrorCode::Internal, format!("Lag 历史序列化失败：{err}"))
        })?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                OperationError::new(ErrorCode::Internal, format!("创建 Lag 历史目录失败：{err}"))
            })?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, &body).map_err(|err| {
            OperationError::new(ErrorCode::Internal, format!("写入 Lag 历史失败：{err}"))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        if let Err(err) = std::fs::rename(&tmp, &self.path) {
            #[cfg(windows)]
            {
                let _ = std::fs::remove_file(&self.path);
                if std::fs::rename(&tmp, &self.path).is_ok() {
                    return Ok(());
                }
            }
            let _ = std::fs::remove_file(&tmp);
            return Err(OperationError::new(
                ErrorCode::Internal,
                format!("替换 Lag 历史文件失败：{err}"),
            ));
        }
        Ok(())
    }

    fn persist_tracked(&self, state: &PersistedLagHistory) {
        let result = self.persist(state);
        *self
            .last_persist_error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            result.as_ref().err().map(|err| err.message.clone());
    }

    /// 更新用户关注的 Group 列表与采样参数（不影响 Kafka 侧任何状态）。
    pub fn set_watch(
        &self,
        connection_id: &str,
        group_ids: Vec<String>,
        sample_interval_ms: Option<u64>,
        retention_ms: Option<u64>,
    ) -> Result<LagHistoryWatchData, OperationError> {
        let mut state = self.guard()?;
        let cluster = state.clusters.entry(connection_id.to_string()).or_default();
        if let Some(interval) = sample_interval_ms {
            cluster.sample_interval_ms = clamp_interval(interval);
        }
        if let Some(retention) = retention_ms {
            cluster.retention_ms = clamp_retention(retention);
        }
        let mut seen = std::collections::HashSet::new();
        cluster.watched_groups = group_ids
            .into_iter()
            .filter(|id| !id.trim().is_empty() && seen.insert(id.clone()))
            .take(MAX_WATCHED_GROUPS)
            .collect();
        let data = LagHistoryWatchData {
            connection_id: connection_id.to_string(),
            watched_groups: cluster.watched_groups.clone(),
            sample_interval_ms: cluster.sample_interval_ms,
            retention_ms: cluster.retention_ms,
            saved: true,
        };
        self.persist_tracked(&state);
        Ok(data)
    }

    /// 清空整个集群或单个 Group 的历史（仅本地文件）。
    pub fn clear(&self, connection_id: &str, group_id: Option<&str>) -> Result<(), OperationError> {
        let mut state = self.guard()?;
        match group_id {
            None => {
                state.clusters.remove(connection_id);
            }
            Some(group_id) => {
                if let Some(cluster) = state.clusters.get_mut(connection_id) {
                    cluster.watched_groups.retain(|id| id != group_id);
                    cluster.samples.remove(group_id);
                }
            }
        }
        self.persist_tracked(&state);
        Ok(())
    }

    pub fn remove_connection(&self, connection_id: &str) {
        if let Ok(mut state) = self.guard() {
            if state.clusters.remove(connection_id).is_some() {
                self.persist_tracked(&state);
            }
        }
    }

    /// 追加一条真实采样；传入的 sample 必须来自 `consumer_group_detail`。
    pub fn record_sample(
        &self,
        connection_id: &str,
        group_id: &str,
        sample: LagSample,
        now_ms: i64,
    ) -> Result<(), OperationError> {
        let mut state = self.guard()?;
        let cluster = state.clusters.entry(connection_id.to_string()).or_default();
        let series = cluster.samples.entry(group_id.to_string()).or_default();
        series.push(sample);
        prune_series(series, now_ms, cluster.retention_ms);
        enforce_store_cap(&mut state);
        self.persist_tracked(&state);
        Ok(())
    }

    /// 记录一轮采样任务的整体成功 / 失败状态。
    pub fn record_status(
        &self,
        connection_id: &str,
        status: LagSampleStatus,
    ) -> Result<(), OperationError> {
        let mut state = self.guard()?;
        let cluster = state.clusters.entry(connection_id.to_string()).or_default();
        cluster.consecutive_failures = if status.ok {
            0
        } else {
            cluster.consecutive_failures.saturating_add(1)
        };
        cluster.last_sample = Some(status);
        self.persist_tracked(&state);
        Ok(())
    }

    pub fn sampling_targets(&self) -> Vec<SamplingTarget> {
        let Ok(state) = self.guard() else {
            return Vec::new();
        };
        state
            .clusters
            .iter()
            .filter(|(_, cluster)| !cluster.watched_groups.is_empty())
            .map(|(connection_id, cluster)| SamplingTarget {
                connection_id: connection_id.clone(),
                group_ids: cluster.watched_groups.clone(),
                sample_interval_ms: cluster.sample_interval_ms,
                last_sample_at_ms: cluster.last_sample.as_ref().map(|s| s.at_ms),
                consecutive_failures: cluster.consecutive_failures,
            })
            .collect()
    }

    pub fn get_data(
        &self,
        connection_id: &str,
        group_id: Option<&str>,
        range_ms: Option<u64>,
        now_ms: i64,
    ) -> Result<LagHistoryGetData, OperationError> {
        let state = self.guard()?;
        let cluster = state.clusters.get(connection_id);
        let watched_groups = cluster
            .map(|c| c.watched_groups.clone())
            .unwrap_or_default();
        let sample_interval_ms = cluster
            .map(|c| c.sample_interval_ms)
            .unwrap_or(DEFAULT_SAMPLE_INTERVAL_MS);
        let retention_ms = cluster
            .map(|c| c.retention_ms)
            .unwrap_or(DEFAULT_RETENTION_MS);
        let last_sample = cluster.and_then(|c| c.last_sample.clone());
        let consecutive_failures = cluster.map(|c| c.consecutive_failures).unwrap_or(0);
        let groups = cluster
            .map(|c| {
                let ids: Vec<String> = match group_id {
                    Some(id) => vec![id.to_string()],
                    None => c.watched_groups.clone(),
                };
                ids.into_iter()
                    .filter_map(|id| {
                        let series = c.samples.get(&id)?;
                        let samples = filter_by_range(series, range_ms, now_ms);
                        let stats = summarize_samples(&samples, range_ms.unwrap_or(0), now_ms);
                        Some(LagHistoryGroupData {
                            group_id: id,
                            samples,
                            stats,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(LagHistoryGetData {
            connection_id: connection_id.to_string(),
            watched_groups,
            sample_interval_ms,
            retention_ms,
            last_sample,
            consecutive_failures,
            file_size_bytes: self.file_size_bytes(),
            storage_error: self.load_error().or_else(|| self.persist_error()),
            groups,
            queried_at_ms: now_ms,
        })
    }
}

pub(crate) fn clamp_interval(value: u64) -> u64 {
    value.clamp(MIN_SAMPLE_INTERVAL_MS, MAX_SAMPLE_INTERVAL_MS)
}

pub(crate) fn clamp_retention(value: u64) -> u64 {
    value.clamp(DEFAULT_SAMPLE_INTERVAL_MS, MAX_RETENTION_MS)
}

/// 后台任务的退避间隔：连续失败越多，降频越明显，最多 5 分钟。
pub(crate) fn backoff_ms(interval_ms: u64, consecutive_failures: u32) -> u64 {
    if consecutive_failures <= 1 {
        return interval_ms;
    }
    let factor = 2u64.saturating_pow(consecutive_failures.min(5) - 1);
    interval_ms.saturating_mul(factor).min(MAX_BACKOFF_MS)
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 保留期内按时间升序裁剪单个 Group 的采样序列。
pub(crate) fn prune_series(series: &mut Vec<LagSample>, now_ms: i64, retention_ms: u64) {
    let cutoff = now_ms.saturating_sub(retention_ms as i64);
    series.retain(|sample| sample.at_ms >= cutoff);
    if series.len() > MAX_SAMPLES_PER_GROUP {
        let excess = series.len() - MAX_SAMPLES_PER_GROUP;
        series.drain(..excess);
    }
}

/// 超过总文件上限时，按最旧采样优先全局裁剪。
fn enforce_store_cap(state: &mut PersistedLagHistory) {
    if estimate_bytes(state) <= MAX_STORE_BYTES {
        return;
    }
    loop {
        let oldest = state
            .clusters
            .iter()
            .flat_map(|(cid, cluster)| {
                cluster.samples.iter().flat_map(move |(gid, series)| {
                    series.first().map(|s| (s.at_ms, cid.clone(), gid.clone()))
                })
            })
            .min_by_key(|item| item.0);
        let Some((_, cid, gid)) = oldest else {
            return;
        };
        if let Some(series) = state
            .clusters
            .get_mut(&cid)
            .and_then(|cluster| cluster.samples.get_mut(&gid))
        {
            if series.is_empty() {
                return;
            }
            series.remove(0);
        }
        if estimate_bytes(state) <= MAX_STORE_BYTES
            || state
                .clusters
                .values()
                .all(|c| c.samples.values().all(|s| s.is_empty()))
        {
            return;
        }
    }
}

fn estimate_bytes(state: &PersistedLagHistory) -> usize {
    serde_json::to_vec(state).map(|v| v.len()).unwrap_or(0)
}

pub(crate) fn filter_by_range(
    series: &[LagSample],
    range_ms: Option<u64>,
    now_ms: i64,
) -> Vec<LagSample> {
    let cutoff = range_ms.map(|range| now_ms.saturating_sub(range as i64));
    series
        .iter()
        .filter(|sample| cutoff.map_or(true, |cutoff| sample.at_ms >= cutoff))
        .cloned()
        .collect()
}

/// 纯计算：从真实采样序列汇总当前 / 最大 / 增长速度 / 异常增长 / Topic 与 Partition 统计。
pub(crate) fn summarize_samples(
    samples: &[LagSample],
    range_ms: u64,
    _now_ms: i64,
) -> LagHistoryStats {
    let empty = LagHistoryStats {
        sample_count: 0,
        range_ms,
        first_at_ms: None,
        last_at_ms: None,
        current_lag: None,
        max_lag: 0,
        min_lag: 0,
        delta_lag: 0,
        growth_per_min: 0.0,
        abnormal_growth: false,
        growth_threshold_per_min: ABNORMAL_GROWTH_PER_MIN,
        point_growth_per_min: Vec::new(),
        topics: Vec::new(),
        partitions: Vec::new(),
    };
    if samples.is_empty() {
        return empty;
    }
    let first = &samples[0];
    let last = &samples[samples.len() - 1];
    let duration_ms = last.at_ms.saturating_sub(first.at_ms).max(1);
    let delta_lag = last.total_lag.saturating_sub(first.total_lag);
    let growth_per_min = delta_lag as f64 * 60_000.0 / duration_ms as f64;
    let point_growth_per_min = samples
        .iter()
        .enumerate()
        .map(|(index, sample)| {
            if index == 0 {
                return 0.0;
            }
            let prev = &samples[index - 1];
            let dt = sample.at_ms.saturating_sub(prev.at_ms).max(1);
            sample.total_lag.saturating_sub(prev.total_lag) as f64 * 60_000.0 / dt as f64
        })
        .collect();
    let abnormal_growth =
        samples.len() >= 3 && delta_lag > 0 && growth_per_min >= ABNORMAL_GROWTH_PER_MIN;

    let mut topics: BTreeMap<String, LagTopicStats> = BTreeMap::new();
    let mut partitions: BTreeMap<(String, i32), LagPartitionStats> = BTreeMap::new();
    let mut first_partition_lag: BTreeMap<(String, i32), i64> = BTreeMap::new();
    for (index, sample) in samples.iter().enumerate() {
        for part in &sample.partitions {
            let key = (part.topic.clone(), part.partition);
            let lag = part.lag.unwrap_or(0);
            let entry = partitions
                .entry(key.clone())
                .or_insert_with(|| LagPartitionStats {
                    topic: part.topic.clone(),
                    partition: part.partition,
                    current_lag: 0,
                    max_lag: 0,
                    delta_lag: 0,
                    growth_per_min: 0.0,
                    assigned: part.assigned,
                });
            entry.max_lag = entry.max_lag.max(lag);
            if index == 0 {
                first_partition_lag.insert(key, lag);
            }
            if index == samples.len() - 1 {
                entry.current_lag = lag;
                entry.assigned = part.assigned;
            }
        }
    }
    for (key, entry) in partitions.iter_mut() {
        let first_lag = first_partition_lag.get(key).copied().unwrap_or(0);
        entry.delta_lag = entry.current_lag - first_lag;
        entry.growth_per_min = entry.delta_lag as f64 * 60_000.0 / duration_ms as f64;
    }
    for sample in samples {
        let mut per_topic: BTreeMap<&str, (usize, i64)> = BTreeMap::new();
        for part in &sample.partitions {
            let entry = per_topic.entry(part.topic.as_str()).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += part.lag.unwrap_or(0);
        }
        for (topic, (count, lag)) in per_topic {
            let entry = topics
                .entry(topic.to_string())
                .or_insert_with(|| LagTopicStats {
                    topic: topic.to_string(),
                    partition_count: count,
                    current_lag: 0,
                    max_lag: 0,
                    delta_lag: 0,
                    growth_per_min: 0.0,
                });
            entry.max_lag = entry.max_lag.max(lag);
        }
    }
    if let Some(last) = samples.last() {
        let mut per_topic: BTreeMap<&str, (usize, i64)> = BTreeMap::new();
        for part in &last.partitions {
            let entry = per_topic.entry(part.topic.as_str()).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += part.lag.unwrap_or(0);
        }
        for (topic, (count, lag)) in per_topic {
            let entry = topics
                .entry(topic.to_string())
                .or_insert_with(|| LagTopicStats {
                    topic: topic.to_string(),
                    partition_count: count,
                    current_lag: 0,
                    max_lag: 0,
                    delta_lag: 0,
                    growth_per_min: 0.0,
                });
            entry.partition_count = count;
            entry.current_lag = lag;
        }
    }
    if let Some(first) = samples.first() {
        let mut per_topic: BTreeMap<&str, i64> = BTreeMap::new();
        for part in &first.partitions {
            *per_topic.entry(part.topic.as_str()).or_insert(0) += part.lag.unwrap_or(0);
        }
        for (topic, lag) in per_topic {
            if let Some(entry) = topics.get_mut(topic) {
                entry.delta_lag = entry.current_lag - lag;
                entry.growth_per_min = entry.delta_lag as f64 * 60_000.0 / duration_ms as f64;
            }
        }
    }
    LagHistoryStats {
        sample_count: samples.len(),
        range_ms,
        first_at_ms: Some(first.at_ms),
        last_at_ms: Some(last.at_ms),
        current_lag: Some(last.total_lag),
        max_lag: samples.iter().map(|s| s.total_lag).max().unwrap_or(0),
        min_lag: samples.iter().map(|s| s.total_lag).min().unwrap_or(0),
        delta_lag,
        growth_per_min,
        abnormal_growth,
        growth_threshold_per_min: ABNORMAL_GROWTH_PER_MIN,
        point_growth_per_min,
        topics: topics.into_values().collect(),
        partitions: partitions.into_values().collect(),
    }
}

/// 从一次 `consumer_group_detail` 结果构造真实采样点。
pub(crate) fn sample_from_detail(
    detail: &crate::protocol::ConsumerGroupDetailData,
    at_ms: i64,
) -> LagSample {
    let partitions: Vec<LagPartitionSample> = detail
        .offsets
        .iter()
        .map(|offset| LagPartitionSample {
            topic: offset.topic.clone(),
            partition: offset.partition,
            committed_offset: offset.committed_offset,
            log_end_offset: offset.log_end_offset,
            lag: offset.lag,
            assigned: offset.assigned,
        })
        .collect();
    let max_lag = partitions
        .iter()
        .map(|p| p.lag.unwrap_or(0))
        .max()
        .unwrap_or(0);
    let lagging_partition_count = partitions.iter().filter(|p| p.lag.unwrap_or(0) > 0).count();
    let unassigned_partition_count = partitions.iter().filter(|p| !p.assigned).count();
    LagSample {
        at_ms,
        total_lag: detail.summary.total_lag,
        max_lag,
        lagging_partition_count,
        unassigned_partition_count,
        member_count: detail.summary.member_count,
        state: detail.state.clone(),
        partitions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::LagSampleStatus;

    fn sample(at_ms: i64, total_lag: i64, p0_lag: i64, p1_lag: i64) -> LagSample {
        LagSample {
            at_ms,
            total_lag,
            max_lag: p0_lag.max(p1_lag),
            lagging_partition_count: 2,
            unassigned_partition_count: 0,
            member_count: 1,
            state: "Stable".into(),
            partitions: vec![
                LagPartitionSample {
                    topic: "orders".into(),
                    partition: 0,
                    committed_offset: Some(10),
                    log_end_offset: Some(10 + p0_lag),
                    lag: Some(p0_lag),
                    assigned: true,
                },
                LagPartitionSample {
                    topic: "orders".into(),
                    partition: 1,
                    committed_offset: Some(20),
                    log_end_offset: Some(20 + p1_lag),
                    lag: Some(p1_lag),
                    assigned: true,
                },
            ],
        }
    }

    #[test]
    fn summarize_detects_abnormal_growth_only_with_enough_samples() {
        let two = [sample(0, 0, 0, 0), sample(60_000, 120, 60, 60)];
        let stats = summarize_samples(&two, 0, 120_000);
        assert_eq!(stats.abnormal_growth, false);
        assert!((stats.growth_per_min - 120.0).abs() < 0.01);

        let three = [
            sample(0, 0, 0, 0),
            sample(60_000, 120, 60, 60),
            sample(120_000, 240, 120, 120),
        ];
        let stats = summarize_samples(&three, 0, 120_000);
        assert_eq!(stats.abnormal_growth, true);
        assert_eq!(stats.max_lag, 240);
        assert_eq!(stats.current_lag, Some(240));
        assert_eq!(stats.delta_lag, 240);
        assert_eq!(stats.topics.len(), 1);
        assert_eq!(stats.topics[0].current_lag, 240);
        assert_eq!(stats.partitions.len(), 2);
        assert_eq!(stats.partitions[0].current_lag, 120);
    }

    #[test]
    fn summarize_flags_no_abnormal_growth_on_flat_or_decreasing_lag() {
        let flat = [
            sample(0, 100, 50, 50),
            sample(60_000, 100, 50, 50),
            sample(120_000, 100, 50, 50),
        ];
        assert_eq!(summarize_samples(&flat, 0, 120_000).abnormal_growth, false);
        let decreasing = [
            sample(0, 300, 150, 150),
            sample(60_000, 200, 100, 100),
            sample(120_000, 100, 50, 50),
        ];
        let stats = summarize_samples(&decreasing, 0, 120_000);
        assert_eq!(stats.abnormal_growth, false);
        assert_eq!(stats.delta_lag, -200);
    }

    #[test]
    fn clamp_and_backoff_are_bounded() {
        assert_eq!(clamp_interval(100), MIN_SAMPLE_INTERVAL_MS);
        assert_eq!(clamp_interval(999_999), MAX_SAMPLE_INTERVAL_MS);
        assert_eq!(clamp_retention(1), DEFAULT_SAMPLE_INTERVAL_MS);
        assert_eq!(clamp_retention(99 * 3_600_000), MAX_RETENTION_MS);
        assert_eq!(backoff_ms(30_000, 0), 30_000);
        assert_eq!(backoff_ms(30_000, 3), 120_000);
        assert_eq!(backoff_ms(30_000, 99), MAX_BACKOFF_MS);
    }

    #[test]
    fn store_persists_and_recovers_watch_and_samples_across_reopen() {
        let dir = std::env::temp_dir().join(format!("miyo-lag-history-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = LagHistoryStore::open(&dir);
        store
            .set_watch("conn-1", vec!["group-a".into()], Some(45_000), None)
            .unwrap();
        store
            .record_sample("conn-1", "group-a", sample(1_000, 10, 4, 6), 1_000)
            .unwrap();
        store
            .record_status(
                "conn-1",
                LagSampleStatus {
                    at_ms: 1_000,
                    ok: true,
                    sampled_groups: 1,
                    failed_groups: 0,
                    error: None,
                },
            )
            .unwrap();
        drop(store);

        let reopened = LagHistoryStore::open(&dir);
        let data = reopened.get_data("conn-1", None, None, 2_000).unwrap();
        assert_eq!(data.watched_groups, vec!["group-a"]);
        assert_eq!(data.sample_interval_ms, 45_000);
        assert_eq!(data.groups.len(), 1);
        assert_eq!(data.groups[0].samples.len(), 1);
        assert_eq!(data.groups[0].stats.current_lag, Some(10));
        assert_eq!(data.last_sample.as_ref().unwrap().ok, true);
        reopened.clear("conn-1", None).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn prune_series_keeps_retention_and_max_count() {
        let mut series: Vec<LagSample> = (0..100).map(|i| sample(i * 1_000, i, i, 0)).collect();
        prune_series(&mut series, 99_000, 60_000);
        assert_eq!(series.len(), 61);
        assert!(series.iter().all(|s| s.at_ms >= 39_000));
    }
}
