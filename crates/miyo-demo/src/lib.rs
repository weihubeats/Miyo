//! 电商业务 Demo API 服务（开发环境专用，不属于产品核心业务）。
//!
//! * 本地有状态电商后端：用户 / 商品 / 购物车 / 订单 / 支付 / 库存，
//!   语义按真实电商设计（登录鉴权、下单扣库存、取消回滚、重复提交拒绝、
//!   支付令牌校验），供 Miyo 集成测试场景真实执行；
//! * 存储：本地 SQLite 单文件（单表 JSON 快照；依赖 workspace 已有 sqlx，
//!   不引入 Redis / MinIO / 第三方服务）；`POST /api/demo/reset` 一键恢复
//!   固定种子数据；
//! * 端口默认 4050（避开 Mock 4010~4029 与 Agent 4110~4129），可用
//!   `--port` / `MIYO_DEMO_PORT` 覆盖；只绑定 127.0.0.1。
//!
//! 种子数据（与 `miyo-storage/src/seed/ecom.rs` 保持一致，禁止真实用户
//! 信息 / 真实支付凭证）：用户 demo_user / Demo@123456；商品 10001
//! 无线蓝牙耳机 ¥199×100、10002 机械键盘 ¥399×50、10003 显示器 ¥1299×0
//! （库存不足演示）；购物车 / 订单 / 支付初始为空。

use std::sync::Arc;

use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub use state::{DemoState, Product};

pub mod state;

/// Demo API 默认端口（与 seed 端 `DEFAULT_DEMO_PORT` 一致）。
pub const DEFAULT_DEMO_PORT: u16 = 4050;

/// 服务句柄（dev 集成：随应用启动 / 手动 stop）。
pub struct DemoHandle {
    /// 实际监听端口（port=0 时由 OS 分配）。
    pub port: u16,
    pub base_url: String,
    shutdown: CancellationToken,
}

impl DemoHandle {
    /// 优雅停止（释放端口，可重启）。
    pub fn stop(&self) {
        self.shutdown.cancel();
    }
}

/* ------------------------------------------------------------------ */
/* 运行时状态与持久化                                                   */
/* ------------------------------------------------------------------ */

#[derive(Clone)]
pub struct AppState {
    db: sqlx::SqlitePool,
    inner: Arc<RwLock<DemoState>>,
}

async fn open_db(path: &std::path::Path) -> sqlx::SqlitePool {
    if let Some(dir) = path.parent() {
        let _ = tokio::fs::create_dir_all(dir).await;
    }
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let pool = sqlx::SqlitePool::connect(&url)
        .await
        .expect("打开 demo 库失败");
    sqlx::query("CREATE TABLE IF NOT EXISTS demo_kv (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .execute(&pool)
        .await
        .expect("建 demo 表");
    pool
}

async fn load_state(db: &sqlx::SqlitePool) -> DemoState {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM demo_kv WHERE key = 'ecom_state'")
            .fetch_optional(db)
            .await
            .expect("读 demo 状态失败");
    match row {
        Some((json,)) => serde_json::from_str(&json).unwrap_or_else(|_| DemoState::seed()),
        None => DemoState::seed(),
    }
}

async fn save_state(db: &sqlx::SqlitePool, state: &DemoState) {
    let json = serde_json::to_string(state).expect("序列化 demo 状态失败");
    sqlx::query(
        "INSERT INTO demo_kv (key, value) VALUES ('ecom_state', ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(json)
    .execute(db)
    .await
    .expect("写 demo 状态失败");
}

/* ------------------------------------------------------------------ */
/* 响应辅助（统一 {"error": {code, message}} 形状，场景按 code 断言）     */
/* ------------------------------------------------------------------ */

fn err(
    status: StatusCode,
    code: &str,
    message: impl Into<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        status,
        Json(serde_json::json!({
            "error": {"code": code, "message": message.into()}
        })),
    )
}

fn ok_json(status: StatusCode, value: serde_json::Value) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(value))
}

/* ------------------------------------------------------------------ */
/* 服务启动                                                            */
/* ------------------------------------------------------------------ */

/// 启动 Demo API（绑定失败向上报错；测试传 port=0 由 OS 分配）。
pub async fn serve(port: u16) -> Result<DemoHandle, String> {
    serve_with_db(port, state::demo_db_path()).await
}

/// 指定库路径启动（测试隔离用：不同测试可各用临时库）。
pub async fn serve_with_db(port: u16, db_path: std::path::PathBuf) -> Result<DemoHandle, String> {
    let db = open_db(&db_path).await;
    let demo = load_state(&db).await;
    // tokens 是内存态（重启后重新登录即可），不回放。
    let runtime = DemoState {
        tokens: Default::default(),
        ..demo
    };
    let app_state = AppState {
        db: db.clone(),
        inner: Arc::new(RwLock::new(runtime)),
    };

    let router = router().with_state(app_state);
    let shutdown = CancellationToken::new();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| format!("Demo API 绑定 127.0.0.1:{port} 失败：{e}"))?;
    let actual = listener.local_addr().map_err(|e| e.to_string())?.port();
    let handle = DemoHandle {
        port: actual,
        base_url: format!("http://127.0.0.1:{actual}"),
        shutdown: shutdown.clone(),
    };
    let shutdown_for_serve = shutdown.clone();
    let db_for_serve = db.clone();
    tokio::spawn(async move {
        let svc = axum::serve(listener, router).with_graceful_shutdown(async move {
            shutdown_for_serve.cancelled().await;
        });
        if let Err(e) = svc.await {
            eprintln!("[miyo-demo] 服务异常退出：{e}");
        }
        sqlx::SqlitePool::close(&db_for_serve).await;
    });
    Ok(handle)
}

pub fn router() -> Router<AppState> {
    Router::new()
        // 用户
        .route("/api/users/register", post(register))
        .route("/api/users/login", post(login))
        .route("/api/users/me", get(me))
        // 商品
        .route("/api/products", get(products))
        .route("/api/products/{id}", get(product_detail))
        .route("/api/products/{id}/stock", get(product_stock))
        // 购物车
        .route("/api/cart", get(cart_list))
        .route("/api/cart/items", post(cart_add))
        .route("/api/cart/items/{id}", put(cart_update))
        .route("/api/cart/items/{id}", delete(cart_remove))
        // 订单
        .route("/api/orders", post(order_create))
        .route("/api/orders/{id}", get(order_get))
        .route("/api/orders/{id}/cancel", post(order_cancel))
        // 支付
        .route("/api/payments/preview", post(pay_preview))
        .route("/api/payments", post(pay_submit))
        .route("/api/payments/{id}", get(payment_get))
        // 库存
        .route("/api/inventory/{productId}", get(inventory_get))
        .route("/api/inventory/deduct", post(inventory_deduct))
        .route("/api/inventory/rollback", post(inventory_rollback))
        // Demo 管理
        .route("/api/demo/reset", post(demo_reset))
        .route("/api/demo/health", get(demo_health))
}

/* ------------------------------------------------------------------ */
/* 请求体                                                              */
/* ------------------------------------------------------------------ */

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct RegisterBody {
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    email: String,
}

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct LoginBody {
    username: String,
    password: String,
}

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct CartAddBody {
    productId: i64,
    quantity: i64,
}

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct CartUpdateBody {
    quantity: i64,
}

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct OrderBody {
    cartItemId: i64,
}

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct PreviewBody {
    orderId: i64,
    totalAmount: f64,
}

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct PayBody {
    orderId: i64,
    paymentToken: String,
}

#[derive(Deserialize)]
#[allow(non_snake_case)] // Demo API 的 JSON 契约与前端一致用 camelCase
struct InventoryBody {
    productId: i64,
    quantity: i64,
}

/* ------------------------------------------------------------------ */
/* 鉴权辅助                                                            */
/* ------------------------------------------------------------------ */

async fn bearer_user(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<i64, (StatusCode, Json<serde_json::Value>)> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| {
            err(
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                "缺少 Bearer token",
            )
        })?;
    state
        .inner
        .read()
        .await
        .tokens
        .get(token)
        .copied()
        .ok_or_else(|| {
            err(
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                "token 无效或已过期",
            )
        })
}

fn product_of(state: &DemoState, id: i64) -> Option<Product> {
    state.products.iter().find(|p| p.product_id == id).cloned()
}

/* ------------------------------------------------------------------ */
/* Handlers：用户                                                      */
/* ------------------------------------------------------------------ */

async fn register(
    State(state): State<AppState>,
    Json(body): Json<RegisterBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    if body.username.trim().is_empty() || body.password.is_empty() {
        return err(
            StatusCode::BAD_REQUEST,
            "INVALID_ARGUMENT",
            "用户名或密码为空",
        );
    }
    let mut guard = state.inner.write().await;
    if guard.users.iter().any(|u| u.username == body.username) {
        return err(StatusCode::CONFLICT, "USERNAME_TAKEN", "用户名已存在");
    }
    let user_id = guard.next_seq();
    guard.users.push(state::DemoUser {
        user_id,
        username: body.username.clone(),
        password: body.password.clone(),
        email: body.email.clone(),
    });
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::CREATED,
        serde_json::json!({"userId": user_id, "username": body.username}),
    )
}

async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    let mut guard = state.inner.write().await;
    let Some(user) = guard
        .users
        .iter()
        .find(|u| u.username == body.username && u.password == body.password)
        .cloned()
    else {
        return err(
            StatusCode::UNAUTHORIZED,
            "INVALID_CREDENTIALS",
            "用户名或密码错误",
        );
    };
    let token = format!("tok_{}", Uuid::new_v4().simple());
    guard.tokens.insert(token.clone(), user.user_id);
    ok_json(
        StatusCode::OK,
        serde_json::json!({
            "token": token,
            "userId": user.user_id,
            "username": user.username,
        }),
    )
}

async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let guard = state.inner.read().await;
    let Some(user) = guard.users.iter().find(|u| u.user_id == user_id) else {
        return err(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "用户不存在");
    };
    ok_json(
        StatusCode::OK,
        serde_json::json!({
            "userId": user.user_id,
            "username": user.username,
            "email": user.email,
        }),
    )
}

/* ------------------------------------------------------------------ */
/* Handlers：商品（只读，固定种子数据）                                  */
/* ------------------------------------------------------------------ */

async fn products(State(state): State<AppState>) -> (StatusCode, Json<serde_json::Value>) {
    let guard = state.inner.read().await;
    let items: Vec<serde_json::Value> = guard
        .products
        .iter()
        .map(|p| {
            serde_json::json!({
                "productId": p.product_id,
                "name": p.name,
                "price": p.price,
                "stock": guard.inventory.get(&p.product_id).copied().unwrap_or(p.stock),
            })
        })
        .collect();
    ok_json(StatusCode::OK, serde_json::json!({ "products": items }))
}

async fn product_detail(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
) -> (StatusCode, Json<serde_json::Value>) {
    let guard = state.inner.read().await;
    let Some(p) = product_of(&guard, id) else {
        return err(
            StatusCode::NOT_FOUND,
            "PRODUCT_NOT_FOUND",
            format!("商品 {id} 不存在"),
        );
    };
    ok_json(
        StatusCode::OK,
        serde_json::json!({
            "productId": p.product_id,
            "name": p.name,
            "price": p.price,
            "stock": guard.inventory.get(&p.product_id).copied().unwrap_or(p.stock),
        }),
    )
}

async fn product_stock(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
) -> (StatusCode, Json<serde_json::Value>) {
    let guard = state.inner.read().await;
    if product_of(&guard, id).is_none() {
        return err(StatusCode::NOT_FOUND, "PRODUCT_NOT_FOUND", "商品不存在");
    }
    ok_json(
        StatusCode::OK,
        serde_json::json!({"productId": id, "stock": guard.inventory.get(&id).copied().unwrap_or(0)}),
    )
}

/* ------------------------------------------------------------------ */
/* Handlers：购物车（Bearer 鉴权）                                      */
/* ------------------------------------------------------------------ */

async fn cart_list(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let guard = state.inner.read().await;
    let items: Vec<serde_json::Value> = guard
        .cart
        .iter()
        .filter(|c| c.user_id == user_id)
        .map(|c| {
            let p = product_of(&guard, c.product_id);
            serde_json::json!({
                "cartItemId": c.id,
                "productId": c.product_id,
                "name": p.as_ref().map(|p| p.name.clone()).unwrap_or_default(),
                "price": p.as_ref().map(|p| p.price).unwrap_or(0.0),
                "quantity": c.quantity,
                "subtotal": p.map(|p| p.price * c.quantity as f64).unwrap_or(0.0),
            })
        })
        .collect();
    let subtotal: f64 = items
        .iter()
        .filter_map(|v| v.get("subtotal").and_then(|s| s.as_f64()))
        .sum();
    let count: i64 = items
        .iter()
        .filter_map(|v| v.get("quantity").and_then(|q| q.as_i64()))
        .sum();
    ok_json(
        StatusCode::OK,
        serde_json::json!({"items": items, "summary": {"count": count, "subtotal": subtotal}}),
    )
}

async fn cart_add(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CartAddBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    if body.quantity <= 0 {
        return err(
            StatusCode::BAD_REQUEST,
            "INVALID_QUANTITY",
            "数量必须大于 0",
        );
    }
    let mut guard = state.inner.write().await;
    let Some(p) = product_of(&guard, body.productId) else {
        return err(StatusCode::NOT_FOUND, "PRODUCT_NOT_FOUND", "商品不存在");
    };
    let cart_item_id = guard.next_seq();
    guard.cart.push(state::CartItem {
        id: cart_item_id,
        user_id,
        product_id: body.productId,
        quantity: body.quantity,
    });
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::CREATED,
        serde_json::json!({
            "cartItemId": cart_item_id,
            "productId": p.product_id,
            "name": p.name,
            "quantity": body.quantity,
            "price": p.price,
        }),
    )
}

async fn cart_update(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
    Json(body): Json<CartUpdateBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    if body.quantity <= 0 {
        return err(
            StatusCode::BAD_REQUEST,
            "INVALID_QUANTITY",
            "数量必须大于 0",
        );
    }
    let mut guard = state.inner.write().await;
    let Some(item) = guard
        .cart
        .iter_mut()
        .find(|c| c.id == id && c.user_id == user_id)
    else {
        return err(
            StatusCode::NOT_FOUND,
            "CART_ITEM_NOT_FOUND",
            "购物车项不存在",
        );
    };
    item.quantity = body.quantity;
    let (product_id, quantity) = (item.product_id, item.quantity);
    save_state(&state.db, &guard).await;
    let name = product_of(&guard, product_id)
        .map(|p| p.name)
        .unwrap_or_default();
    ok_json(
        StatusCode::OK,
        serde_json::json!({"cartItemId": id, "productId": product_id, "name": name, "quantity": quantity}),
    )
}

async fn cart_remove(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let mut guard = state.inner.write().await;
    let before = guard.cart.len();
    guard.cart.retain(|c| !(c.id == id && c.user_id == user_id));
    if guard.cart.len() == before {
        return err(
            StatusCode::NOT_FOUND,
            "CART_ITEM_NOT_FOUND",
            "购物车项不存在",
        );
    }
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::OK,
        serde_json::json!({"deleted": true, "cartItemId": id}),
    )
}

/* ------------------------------------------------------------------ */
/* Handlers：订单（下单扣库存；取消回滚；重复提交拒绝）                  */
/* ------------------------------------------------------------------ */

async fn order_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<OrderBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let mut guard = state.inner.write().await;
    let Some(item) = guard
        .cart
        .iter()
        .find(|c| c.id == body.cartItemId && c.user_id == user_id)
        .cloned()
    else {
        return err(
            StatusCode::NOT_FOUND,
            "CART_ITEM_NOT_FOUND",
            "购物车项不存在",
        );
    };
    // 重复提交：该购物车项已属于一个未取消的订单。
    if guard
        .orders
        .iter()
        .any(|o| o.cart_item_id == item.id && o.status != "CANCELLED")
    {
        return err(
            StatusCode::CONFLICT,
            "DUPLICATE_ORDER",
            "该购物车项已提交过订单，请勿重复提交",
        );
    }
    // 库存校验：不足则拒绝——不建单、不扣库存、不产生支付记录。
    let stock = guard.inventory.get(&item.product_id).copied().unwrap_or(0);
    if stock < item.quantity {
        return err(
            StatusCode::CONFLICT,
            "INSUFFICIENT_STOCK",
            format!("库存不足：剩余 {stock}，需要 {}", item.quantity),
        );
    }
    let Some(p) = product_of(&guard, item.product_id) else {
        return err(StatusCode::NOT_FOUND, "PRODUCT_NOT_FOUND", "商品不存在");
    };
    let total = p.price * item.quantity as f64;
    // 下单成功：扣库存。
    guard
        .inventory
        .entry(item.product_id)
        .and_modify(|s| *s -= item.quantity);
    let order_id = guard.next_seq();
    let order_no = format!("SO{order_id:06}");
    guard.orders.push(state::Order {
        id: order_id,
        no: order_no.clone(),
        user_id,
        cart_item_id: item.id,
        product_id: item.product_id,
        quantity: item.quantity,
        total_amount: total,
        status: "PENDING".into(),
        payment_status: "UNPAID".into(),
        payment_token: None,
    });
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::CREATED,
        serde_json::json!({
            "orderId": order_id,
            "orderNo": order_no,
            "userId": user_id,
            "productId": item.product_id,
            "quantity": item.quantity,
            "totalAmount": total,
            "status": "PENDING",
            "paymentStatus": "UNPAID",
        }),
    )
}

async fn order_get(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let guard = state.inner.read().await;
    let Some(o) = guard
        .orders
        .iter()
        .find(|o| o.id == id && o.user_id == user_id)
    else {
        return err(StatusCode::NOT_FOUND, "ORDER_NOT_FOUND", "订单不存在");
    };
    ok_json(
        StatusCode::OK,
        serde_json::json!({
            "orderId": o.id,
            "orderNo": o.no,
            "userId": o.user_id,
            "productId": o.product_id,
            "quantity": o.quantity,
            "totalAmount": o.total_amount,
            "status": o.status,
            "paymentStatus": o.payment_status,
        }),
    )
}

async fn order_cancel(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let mut guard = state.inner.write().await;
    // 借用收窄：状态检查与标记完成后立即释放 orders 借用再动库存。
    let (order_id, product_id, quantity) = {
        let Some(o) = guard
            .orders
            .iter_mut()
            .find(|o| o.id == id && o.user_id == user_id)
        else {
            return err(StatusCode::NOT_FOUND, "ORDER_NOT_FOUND", "订单不存在");
        };
        if o.status == "PAID" {
            return err(
                StatusCode::CONFLICT,
                "CANNOT_CANCEL_PAID",
                "订单已支付，不能取消",
            );
        }
        if o.status == "CANCELLED" {
            return err(
                StatusCode::CONFLICT,
                "ORDER_ALREADY_CANCELLED",
                "订单已取消",
            );
        }
        o.status = "CANCELLED".into();
        (o.id, o.product_id, o.quantity)
    };
    // 回滚库存（购物车项保持占用标记由订单状态体现，可再次下单）。
    guard
        .inventory
        .entry(product_id)
        .and_modify(|s| *s += quantity);
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::OK,
        serde_json::json!({"orderId": order_id, "status": "CANCELLED", "inventoryRestored": true}),
    )
}

/* ------------------------------------------------------------------ */
/* Handlers：支付（预览发令牌；令牌一次一用；重复支付拒绝）              */
/* ------------------------------------------------------------------ */

async fn pay_preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PreviewBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let mut guard = state.inner.write().await;
    let (token, payable) = {
        let Some(o) = guard
            .orders
            .iter_mut()
            .find(|o| o.id == body.orderId && o.user_id == user_id)
        else {
            return err(StatusCode::NOT_FOUND, "ORDER_NOT_FOUND", "订单不存在");
        };
        if (o.total_amount - body.totalAmount).abs() > f64::EPSILON {
            return err(
                StatusCode::BAD_REQUEST,
                "AMOUNT_MISMATCH",
                format!(
                    "金额不一致：应付 {}，提交 {}",
                    o.total_amount, body.totalAmount
                ),
            );
        }
        if o.status == "PAID" {
            return err(StatusCode::CONFLICT, "ALREADY_PAID", "订单已支付");
        }
        let token = format!("pay_{}", Uuid::new_v4().simple());
        o.payment_token = Some(token.clone());
        (token, o.total_amount)
    };
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::OK,
        serde_json::json!({
            "orderId": body.orderId,
            "paymentToken": token,
            "payable": payable,
        }),
    )
}

async fn pay_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PayBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let mut guard = state.inner.write().await;
    let (order_id, amount) = {
        let Some(o) = guard
            .orders
            .iter_mut()
            .find(|o| o.id == body.orderId && o.user_id == user_id)
        else {
            return err(StatusCode::NOT_FOUND, "ORDER_NOT_FOUND", "订单不存在");
        };
        if o.status == "PAID" {
            return err(
                StatusCode::CONFLICT,
                "ALREADY_PAID",
                "订单已支付，请勿重复支付",
            );
        }
        if o.status == "CANCELLED" {
            return err(
                StatusCode::CONFLICT,
                "ORDER_CANCELLED",
                "订单已取消，无法支付",
            );
        }
        let Some(expected) = o.payment_token.clone() else {
            return err(
                StatusCode::CONFLICT,
                "PAYMENT_TOKEN_INVALID",
                "请先调用支付预览获取 paymentToken",
            );
        };
        if expected != body.paymentToken {
            return err(
                StatusCode::CONFLICT,
                "PAYMENT_TOKEN_INVALID",
                "paymentToken 无效（与预览下发的不一致）",
            );
        }
        o.status = "PAID".into();
        o.payment_status = "SUCCESS".into();
        (o.id, o.total_amount)
    };
    let payment_id = guard.next_seq();
    guard.payments.push(state::Payment {
        id: payment_id,
        order_id,
        status: "SUCCESS".into(),
        amount,
    });
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::CREATED,
        serde_json::json!({
            "paymentId": payment_id,
            "orderId": order_id,
            "paymentStatus": "SUCCESS",
            "paidAmount": amount,
        }),
    )
}

async fn payment_get(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> (StatusCode, Json<serde_json::Value>) {
    let Ok(_user_id) = bearer_user(&state, &headers).await else {
        return err(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "token 无效或已过期",
        );
    };
    let guard = state.inner.read().await;
    let Some(p) = guard.payments.iter().find(|p| p.id == id) else {
        return err(StatusCode::NOT_FOUND, "PAYMENT_NOT_FOUND", "支付记录不存在");
    };
    ok_json(
        StatusCode::OK,
        serde_json::json!({"paymentId": p.id, "orderId": p.order_id, "paymentStatus": p.status, "amount": p.amount}),
    )
}

/* ------------------------------------------------------------------ */
/* Handlers：库存（演示直扣 / 回滚）                                    */
/* ------------------------------------------------------------------ */

async fn inventory_get(
    State(state): State<AppState>,
    AxumPath(product_id): AxumPath<i64>,
) -> (StatusCode, Json<serde_json::Value>) {
    let guard = state.inner.read().await;
    if product_of(&guard, product_id).is_none() {
        return err(StatusCode::NOT_FOUND, "PRODUCT_NOT_FOUND", "商品不存在");
    }
    ok_json(
        StatusCode::OK,
        serde_json::json!({"productId": product_id, "stock": guard.inventory.get(&product_id).copied().unwrap_or(0)}),
    )
}

async fn inventory_deduct(
    State(state): State<AppState>,
    Json(body): Json<InventoryBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    if body.quantity <= 0 {
        return err(
            StatusCode::BAD_REQUEST,
            "INVALID_QUANTITY",
            "数量必须大于 0",
        );
    }
    let mut guard = state.inner.write().await;
    let Some(stock) = guard.inventory.get_mut(&body.productId) else {
        return err(StatusCode::NOT_FOUND, "PRODUCT_NOT_FOUND", "商品不存在");
    };
    if *stock < body.quantity {
        return err(
            StatusCode::CONFLICT,
            "INSUFFICIENT_STOCK",
            format!("库存不足：剩余 {stock}，需要 {}", body.quantity),
        );
    }
    *stock -= body.quantity;
    let remaining = *stock;
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::OK,
        serde_json::json!({"productId": body.productId, "stock": remaining, "deducted": body.quantity}),
    )
}

async fn inventory_rollback(
    State(state): State<AppState>,
    Json(body): Json<InventoryBody>,
) -> (StatusCode, Json<serde_json::Value>) {
    if body.quantity <= 0 {
        return err(
            StatusCode::BAD_REQUEST,
            "INVALID_QUANTITY",
            "数量必须大于 0",
        );
    }
    let mut guard = state.inner.write().await;
    let Some(stock) = guard.inventory.get_mut(&body.productId) else {
        return err(StatusCode::NOT_FOUND, "PRODUCT_NOT_FOUND", "商品不存在");
    };
    *stock += body.quantity;
    let remaining = *stock;
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::OK,
        serde_json::json!({"productId": body.productId, "stock": remaining, "rolledBack": body.quantity}),
    )
}

/* ------------------------------------------------------------------ */
/* Demo 管理                                                           */
/* ------------------------------------------------------------------ */

async fn demo_reset(State(state): State<AppState>) -> (StatusCode, Json<serde_json::Value>) {
    let mut guard = state.inner.write().await;
    // 恢复固定种子：业务数据（购物车 / 订单 / 支付 / token）清空，
    // 商品 / 库存 / 用户恢复初始值。
    let seed = DemoState::seed();
    *guard = DemoState {
        tokens: Default::default(),
        ..seed
    };
    save_state(&state.db, &guard).await;
    ok_json(
        StatusCode::OK,
        serde_json::json!({"reset": true, "message": "Demo 数据已恢复固定种子"}),
    )
}

/// CLI（`miyo-demo reset-data`）专用：打开 demo 库。
pub async fn open_db_for_cli(path: &std::path::Path) -> sqlx::SqlitePool {
    open_db(path).await
}

/// CLI 专用：写种子状态快照。
pub async fn save_state_for_cli(db: &sqlx::SqlitePool, state: &DemoState) {
    save_state(db, state).await
}

async fn demo_health() -> (StatusCode, Json<serde_json::Value>) {
    ok_json(
        StatusCode::OK,
        serde_json::json!({"status": "ok", "service": "miyo-demo", "version": 1}),
    )
}
