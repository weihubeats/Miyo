//! Agent 控制面鉴权、Host 校验与 MCP 工具权限校验。

use super::*;

/// 令牌常数时间比较：长度先行比较（长度本身非秘密），等长时逐字节异或
/// 累加后统一判零——与 `!=` 的早退比较不同，比较耗时不随匹配前缀变化，
/// 避免被计时侧信道逐字节猜出 token。手写实现，不引入新依赖。
pub(super) fn token_matches(provided: Option<&str>, expected: &str) -> bool {
    let Some(provided) = provided else {
        return false;
    };
    if provided.len() != expected.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in provided.as_bytes().iter().zip(expected.as_bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Host 头合法性：控制面只服务本机调用。防 DNS rebinding 纵深——恶意网页
/// 把解析到 127.0.0.1 的自有域名发来时 Host 为攻击者域名，直接拒绝
///（本机 curl / Agent / MCP 不受影响；保留全部 localhost 测试能力）。
pub(super) fn host_allowed(host_header: &str) -> bool {
    // 去端口：IPv6 形如 [::1]:4110，IPv4/域名形如 127.0.0.1:4110
    let bare = if let Some(rest) = host_header.strip_prefix('[') {
        rest.split(']').next().unwrap_or(rest)
    } else {
        host_header
            .rsplit_once(':')
            .map(|(h, _)| h)
            .unwrap_or(host_header)
    };
    matches!(
        bare.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1"
    )
}

pub(super) async fn auth(State(state): State<AgentState>, req: Request, next: Next) -> Response {
    // Host 校验先于鉴权（rebinding 下 Host 即攻击特征；无 Host 的 HTTP/1.0
    // 客户端按拒绝处理——本机集成方均为 HTTP/1.1+）。
    let host_ok = req
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(host_allowed)
        .unwrap_or(false);
    if !host_ok {
        tracing::warn!(
            "[agent] 非法 Host 请求：{} {}",
            req.method(),
            req.uri().path()
        );
        return (
            StatusCode::FORBIDDEN,
            Json(ApiErrorBody {
                code: "FORBIDDEN".into(),
                message: "控制面仅接受本机访问（Host 须为 127.0.0.1 / localhost / ::1）".into(),
            }),
        )
            .into_response();
    }
    // 存活探针公开（token 证明走 challenge 应答，见 `health`）——
    // 鉴权请求仍逐个校验 Bearer。
    if req.uri().path() == "/agent/health" {
        return next.run(req).await;
    }
    let provided = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::to_string)
        .or_else(|| {
            req.headers()
                .get("x-agent-token")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        });
    // 不泄露 token 内容，只记录是否缺失。
    if !token_matches(provided.as_deref(), state.token.as_str()) {
        tracing::warn!("[agent] 未授权请求：{} {}", req.method(), req.uri().path());
        return (
            StatusCode::UNAUTHORIZED,
            Json(ApiErrorBody {
                code: "UNAUTHORIZED".into(),
                message: "缺少或错误的令牌（Authorization: Bearer <token>）".into(),
            }),
        )
            .into_response();
    }
    next.run(req).await
}

// ---------- Handlers ----------

/// 存活探针（公开端点：中间件跳过 token 校验，保留 Host 校验）。
///
/// 发现协议（防探测段 token 收割）：探针**不携带 Bearer**，改带
/// `?challenge=<hex>`；服务端回应 `proof = sha256(token || challenge)`——
/// 只有掌握 token 的真控制面能给出正确证明，客户端验证通过后才发送
/// 鉴权请求。4110~4129 段的恶意监听者收不到 token，也无法伪造证明。
pub(super) async fn health(
    State(state): State<AgentState>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Json<serde_json::Value> {
    match q.get("challenge").filter(|c| !c.trim().is_empty()) {
        Some(challenge) => {
            let proof = miyo_sign::sha256_hex(
                format!("{}{}", state.token.as_str(), challenge)
                    .into_bytes()
                    .as_slice(),
            );
            Json(serde_json::json!({ "ok": true, "proof": proof }))
        }
        None => Json(serde_json::json!({ "ok": true })),
    }
}

/// 工具调用守卫（服务端权威校验，不依赖 MCP 层隐藏）：
/// ① 工具必须已注册（未知 → TOOL_NOT_FOUND）；② 未被用户停用（→
/// TOOL_DISABLED）；③ 所属权限等级已启用（→ PERMISSION_DENIED，高风险
/// 等级 network_execute / destructive 默认关闭，需用户明确确认）。
pub(super) async fn ensure_tool_allowed(
    state: &AgentState,
    name: &str,
) -> Result<(), (StatusCode, Json<ApiErrorBody>)> {
    let Some(meta) = crate::registry::tool_meta(name) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "TOOL_NOT_FOUND".into(),
                message: format!("未注册的 MCP 工具：{name}"),
            }),
        ));
    };
    if state.tool_disabled(name).await {
        return Err((
            StatusCode::FORBIDDEN,
            Json(ApiErrorBody {
                code: "TOOL_DISABLED".into(),
                message: format!("工具 {name} 已在 Miyo 设置 → MCP 服务中停用"),
            }),
        ));
    }
    if !state.permission_enabled(meta.permission).await {
        return Err((
            StatusCode::FORBIDDEN,
            Json(ApiErrorBody {
                code: "PERMISSION_DENIED".into(),
                message: format!(
                    "工具 {name} 需要「{}」权限（{}），当前未启用。请在 Miyo 设置 → MCP 服务 → 权限控制中确认启用",
                    meta.permission.label(),
                    meta.permission.as_str()
                ),
            }),
        ));
    }
    Ok(())
}

/// 非工具端点（资源 / 进度）的权限守卫：按等级校验。
pub(crate) async fn ensure_permission(
    state: &AgentState,
    level: crate::registry::PermissionLevel,
) -> Result<(), (StatusCode, Json<ApiErrorBody>)> {
    if state.permission_enabled(level).await {
        return Ok(());
    }
    Err((
        StatusCode::FORBIDDEN,
        Json(ApiErrorBody {
            code: "PERMISSION_DENIED".into(),
            message: format!(
                "该操作需要「{}」权限（{}），当前未启用",
                level.label(),
                level.as_str()
            ),
        }),
    ))
}

/// GET `/agent/tools`：MCP 工具及启停状态（miyo-mcp 的 tools/list 过滤数据源）。
pub(super) async fn list_tools_handler(
    State(state): State<AgentState>,
) -> ApiResult<Vec<McpToolState>> {
    let disabled = state.disabled_tools().await;
    Ok(Json(
        MCP_TOOLS
            .iter()
            .map(|t| McpToolState {
                name: t.name.to_string(),
                // kind 兼容旧设置页（read / write 二分）；细分等级见 permission。
                kind: if t.read_only {
                    "read".to_string()
                } else {
                    "write".to_string()
                },
                permission: t.permission.as_str().to_string(),
                module: t.module.as_str().to_string(),
                title: t.title.to_string(),
                enabled: !disabled.iter().any(|n| n == t.name),
            })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_matches_rejects_length_and_value_mismatch() {
        assert!(token_matches(Some("secret"), "secret"));
        assert!(!token_matches(Some("secre"), "secret"));
        assert!(!token_matches(Some("Secret"), "secret"));
        assert!(!token_matches(None, "secret"));
    }

    #[test]
    fn host_allowed_accepts_loopback_only() {
        assert!(host_allowed("127.0.0.1:4110"));
        assert!(host_allowed("localhost"));
        assert!(host_allowed("[::1]:4110"));
        assert!(!host_allowed("evil.example.com"));
    }
}
