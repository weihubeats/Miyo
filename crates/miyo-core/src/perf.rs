//! 后端性能采样器：固定事件名 + 纯数值元数据，不记录请求体或凭证。
//!
//! 通过 `MIYO_PERF=1` 启用；未启用时 record 仅做一次缓存布尔判断，几乎零开销。
//! 指标输出供性能测试写出 JSON 基线，不依赖任何外部服务。

use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct PerfSample {
    pub name: String,
    pub duration_ms: f64,
    pub rows: Option<usize>,
    pub bytes: Option<usize>,
    pub count: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct PerfSummary {
    pub name: String,
    pub count: usize,
    pub min_ms: f64,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub rows: Option<usize>,
    pub bytes: Option<usize>,
}

static ENABLED: OnceLock<bool> = OnceLock::new();
static SAMPLES: OnceLock<Mutex<Vec<PerfSample>>> = OnceLock::new();

fn collector() -> &'static Mutex<Vec<PerfSample>> {
    SAMPLES.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn enabled() -> bool {
    *ENABLED.get_or_init(|| match std::env::var("MIYO_PERF") {
        Ok(v) => matches!(v.as_str(), "1" | "true" | "TRUE" | "yes"),
        Err(_) => false,
    })
}

pub fn clear() {
    if let Ok(mut list) = collector().lock() {
        list.clear();
    }
}

pub fn record(name: &str, duration_ms: f64, rows: Option<usize>, bytes: Option<usize>) {
    if (!enabled() && !cfg!(test)) || !duration_ms.is_finite() {
        return;
    }
    if let Ok(mut list) = collector().lock() {
        if list.len() >= 5000 {
            return;
        }
        list.push(PerfSample {
            name: name.to_string(),
            duration_ms: duration_ms.max(0.0),
            rows,
            bytes,
            count: Some(1),
        });
    }
}

pub struct PerfTimer {
    name: &'static str,
    started: Instant,
    rows: Option<usize>,
    bytes: Option<usize>,
}

impl PerfTimer {
    pub fn start(name: &'static str) -> Self {
        Self {
            name,
            started: Instant::now(),
            rows: None,
            bytes: None,
        }
    }

    pub fn with_rows(mut self, rows: usize) -> Self {
        self.rows = Some(rows);
        self
    }

    pub fn with_bytes(mut self, bytes: usize) -> Self {
        self.bytes = Some(bytes);
        self
    }

    pub fn finish(self) {
        if enabled() {
            record(
                self.name,
                self.started.elapsed().as_secs_f64() * 1000.0,
                self.rows,
                self.bytes,
            );
        }
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 * p).ceil() as usize)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

pub fn summaries() -> Vec<PerfSummary> {
    let Ok(list) = collector().lock() else {
        return Vec::new();
    };
    let mut grouped: std::collections::BTreeMap<String, Vec<&PerfSample>> =
        std::collections::BTreeMap::new();
    for sample in list.iter() {
        grouped.entry(sample.name.clone()).or_default().push(sample);
    }
    grouped
        .into_iter()
        .map(|(name, items)| {
            let mut durations: Vec<f64> = items.iter().map(|s| s.duration_ms).collect();
            durations.sort_by(|a, b| a.total_cmp(b));
            let sum: f64 = durations.iter().sum();
            let last = items.last();
            PerfSummary {
                name,
                count: items.len(),
                min_ms: round3(durations[0]),
                avg_ms: round3(sum / durations.len() as f64),
                p50_ms: round3(percentile(&durations, 0.5)),
                p95_ms: round3(percentile(&durations, 0.95)),
                p99_ms: round3(percentile(&durations, 0.99)),
                max_ms: round3(*durations.last().unwrap_or(&0.0)),
                rows: last.and_then(|s| s.rows),
                bytes: last.and_then(|s| s.bytes),
            }
        })
        .collect()
}

fn json_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', " ")
}

pub fn snapshot_json() -> String {
    let mut out = String::from("{\n  \"summaries\": [");
    let rows = summaries();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "\n    {{\"name\": \"{}\", \"count\": {}, \"minMs\": {}, \"avgMs\": {}, \"p50Ms\": {}, \"p95Ms\": {}, \"p99Ms\": {}, \"maxMs\": {}, \"rows\": {}, \"bytes\": {}}}",
            json_escape(&row.name),
            row.count,
            row.min_ms,
            row.avg_ms,
            row.p50_ms,
            row.p95_ms,
            row.p99_ms,
            row.max_ms,
            row.rows.map(|v| v.to_string()).unwrap_or_else(|| "null".into()),
            row.bytes.map(|v| v.to_string()).unwrap_or_else(|| "null".into()),
        ));
    }
    out.push_str("\n  ]\n}\n");
    out
}

pub fn write_snapshot(path: &std::path::Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, snapshot_json());
}

#[cfg(test)]
mod tests {
    use super::*;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn summary_percentile_is_deterministic() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear();
        for v in [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0] {
            record("test.op", v, Some(10), Some(100));
        }
        let rows = summaries();
        let row = rows
            .iter()
            .find(|r| r.name == "test.op")
            .expect("test.op summary");
        assert_eq!(row.p50_ms, 5.0);
        assert_eq!(row.max_ms, 10.0);
        assert_eq!(row.rows, Some(10));
        clear();
    }

    #[test]
    fn snapshot_uses_numeric_metadata_only() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        clear();
        record("sqlite.list", 1.25, Some(42), None);
        let json = snapshot_json();
        assert!(json.contains("\"name\": \"sqlite.list\""));
        assert!(!json.contains("token"));
        clear();
    }
}
