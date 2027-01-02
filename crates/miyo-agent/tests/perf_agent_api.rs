//! Agent API 性能测试：启动真实 axum 服务并发起本地健康 / 项目查询。

use miyo_agent::{start, AgentState};
use miyo_core::perf;
use miyo_storage::db::memory_pool;

#[tokio::test]
async fn perf_agent_api() {
    let db = memory_pool().await.expect("memory db");
    let state = AgentState::new(db, "perf-token");
    let server = start(state).await.expect("agent server");
    let addr = server.address();
    let client = reqwest::Client::new();
    for _ in 0..5 {
        let resp = client
            .get(format!("{addr}/agent/projects"))
            .header("Authorization", "Bearer perf-token")
            .send()
            .await
            .expect("agent health");
        assert!(resp.status().is_success());
        let _ = resp.bytes().await;
    }
    server.stop().await;
    if let Ok(out) = std::env::var("MIYO_PERF_OUT") {
        perf::write_snapshot(std::path::Path::new(&out));
    }
}
