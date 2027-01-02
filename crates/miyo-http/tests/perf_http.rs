//! HTTP 引擎性能测试：真实本地 socket 请求耗时 + JSON 响应解析/请求序列化耗时。

use std::time::Instant;

use miyo_core::model::{HttpMethod, RequestSpec};
use miyo_core::perf;
use miyo_http::client::{parse_graphql_response, send_request};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn start_server(body_size: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let body = format!(
        "{{\"data\":{{\"items\":[{}]}}}}",
        vec!["1"; body_size].join(",")
    );
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let payload = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    payload.len(),
                    payload
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}/perf")
}

#[tokio::test]
async fn perf_http_engine() {
    let url = start_server(2000).await;
    let spec = RequestSpec::default();
    for _ in 0..5 {
        send_request(HttpMethod::GET, &url, &spec, Some(5000))
            .await
            .expect("http perf request");
    }

    let body = format!(
        "{{\"data\":{{\"items\":[{}]}}}}",
        vec![r#"{"id":1,"name":"perf"}"#; 2000].join(",")
    );
    for _ in 0..5 {
        let started = Instant::now();
        let parsed = parse_graphql_response(body.as_bytes()).expect("parse response");
        perf::record(
            "http.response_parse.manual",
            started.elapsed().as_secs_f64() * 1000.0,
            None,
            Some(body.len()),
        );
        assert!(parsed.data.is_some());
    }

    for _ in 0..5 {
        let value = serde_json::json!({
            "query": "query { items { id name } }",
            "variables": { "items": vec!["v"; 1000] }
        });
        let started = Instant::now();
        let text = serde_json::to_string(&value).expect("serialize");
        perf::record(
            "http.response_serialize",
            started.elapsed().as_secs_f64() * 1000.0,
            None,
            Some(text.len()),
        );
    }

    if let Ok(out) = std::env::var("MIYO_PERF_OUT") {
        perf::write_snapshot(std::path::Path::new(&out));
    }
}
