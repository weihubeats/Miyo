//! 批量调度性能测试：串行 / 并行调度 50~1000 场景。

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use miyo_core::perf;
use miyo_test::batch::{
    execute_batch, BatchMode, BatchPlanItem, BatchPolicy, FailurePolicy, ItemOutcome,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

fn plan(n: usize) -> Vec<BatchPlanItem> {
    (0..n)
        .map(|i| BatchPlanItem {
            item_id: format!("item-{i}"),
            scenario_id: Uuid::new_v4(),
            name: format!("Perf Scenario {i}"),
        })
        .collect()
}

#[tokio::test]
async fn perf_batch_schedule() {
    let stress = std::env::var("MIYO_PERF_STRESS")
        .map(|v| matches!(v.as_str(), "1" | "true" | "TRUE"))
        .unwrap_or(false);
    let sizes: &[usize] = if stress {
        &[50, 200, 500, 1000]
    } else {
        &[50, 200]
    };
    for &size in sizes {
        for (mode, concurrency) in [(BatchMode::Serial, 1), (BatchMode::Parallel, 8)] {
            let policy = BatchPolicy {
                mode,
                concurrency,
                failure_policy: FailurePolicy::Continue,
                retry_count: 0,
                pass_vars: false,
            };
            let started = std::time::Instant::now();
            let summary = execute_batch(
                plan(size),
                policy,
                CancellationToken::new(),
                Arc::new(AtomicBool::new(false)),
                |item, _attempt, _vars| async move { ItemOutcome::passed(&item) },
                |_| {},
                |_| {},
            )
            .await;
            perf::record(
                if mode == BatchMode::Serial {
                    "batch.schedule.serial"
                } else {
                    "batch.schedule.parallel"
                },
                started.elapsed().as_secs_f64() * 1000.0,
                Some(summary.outcomes.len()),
                None,
            );
        }
    }
    if let Ok(out) = std::env::var("MIYO_PERF_OUT") {
        perf::write_snapshot(std::path::Path::new(&out));
    }
}
