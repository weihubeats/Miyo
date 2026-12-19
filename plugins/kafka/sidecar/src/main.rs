//! Miyo Kafka Sidecar 前缀——独立进程，通过 stdio 协议与宿主通信。
//!
//! 启动日志只写 stderr；stdout 由协议服务独占，任何普通日志都不得写入。

use miyo_kafka_sidecar::{serve, BackendMode};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    let filter = EnvFilter::try_from_env("MIYO_KAFKA_SIDECAR_LOG")
        .unwrap_or_else(|_| EnvFilter::new("miyo_kafka_sidecar=info,warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();

    let mode = BackendMode::from_env();
    tracing::info!(
        version = miyo_kafka_sidecar::SIDECAR_VERSION,
        backend = mode.as_str(),
        "Kafka sidecar 启动"
    );

    if let Err(err) = serve(tokio::io::stdin(), tokio::io::stdout(), mode).await {
        tracing::error!(error = %err, "Kafka sidecar 退出");
        std::process::exit(1);
    }
}
