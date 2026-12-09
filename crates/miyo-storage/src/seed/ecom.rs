//! 电商业务 Demo seed（仅 debug 构建编译；随 `seed_dev_data` 自动执行，
//! 亦可经 `miyo-demo seed` 手动补种 / 重置）。
//!
//! 与 `mod.rs` 的「清库全量重建」不同，本模块支持**向已有库补种**：
//! * 所有实体使用 `0xEC0DE` 前缀的固定 UUID（Demo 标识之一）+ `demo` tag；
//! * 幂等：目录 / 环境 / 套件 / 项目按固定 id upsert；
//! * 场景按「内容指纹」判定——与种子一致才覆盖更新，用户改过则跳过
//!   （重置 [`reset_ecom_demo`] 时强制重建，且只删 Demo 实体）；
//! * 指纹存 settings 表（`demo_ecom_hash:{场景id}`），跨运行稳定。
//!
//! 场景步骤全部为内联请求（自持 URL / 断言 / 提取），变量引用沿用
//! `{{name}}` 语法；跨场景传递依赖批次级 `pass_vars`（迁移 0040），
//! 电商核心流程套件（L1→L9）即为其演示。

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use chrono::Utc;
use sqlx::SqlitePool;
use uuid::Uuid;

use miyo_core::model::{
    Environment, EnvironmentVariable, Project, Scenario, ScenarioInlineRequest, ScenarioStep, Team,
    TestSuite, TestSuiteItem,
};

use miyo_core::Result;

use crate::repository as repo;

use super::{KEY_ACTIVE_ENVIRONMENT_PREFIX, KEY_ACTIVE_PROJECT};

/// Demo 实体的固定 id 前缀（128 位高 20 bit = 0xEC0DE，其余为序号）。
fn demo_id(n: u64) -> Uuid {
    Uuid::from_u128((0xEC0DE_u128 << 64) | n as u128)
}

const ID_PROJECT: u64 = 1;
const ID_TEAM: u64 = 2;
// 目录：10 = 根「电商业务」，11..=18 = 01..08 子目录。
const ID_FOLDER_ROOT: u64 = 10;
const FOLDER_IDS: [u64; 8] = [11, 12, 13, 14, 15, 16, 17, 18];
// 环境 / 套件。
const ID_ENV: u64 = 20;
const SUITE_IDS: [u64; 4] = [30, 31, 32, 33];
// 场景：100..=133。
const SCENARIO_BASE: u64 = 100;

const DEMO_PORT_ENV: &str = "MIYO_DEMO_PORT";
pub const DEFAULT_DEMO_PORT: u16 = 4050;

/// Demo 固定数据（与 Demo API 服务种子一致；禁止真实用户信息 / 支付凭证）。
pub const DEMO_USER: &str = "demo_user";
pub const DEMO_PASSWORD: &str = "Demo@123456";

/// Seed 结果回执（日志 / 测试断言用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcomSeedReport {
    pub project_id: Uuid,
    pub environment_id: Uuid,
    pub folders: usize,
    pub scenarios_created: usize,
    pub scenarios_updated: usize,
    /// 用户改过、未覆盖的场景数（仅 `seed_ecom_demo`；重置时恒为 0）。
    pub scenarios_skipped_user_modified: usize,
    pub suites: usize,
    pub reset: bool,
}

/// 演示服务实际监听地址（seed 读环境变量与 Demo API 保持一致）。
fn demo_base_url() -> String {
    let port = std::env::var(DEMO_PORT_ENV)
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(DEFAULT_DEMO_PORT);
    format!("http://127.0.0.1:{port}")
}

/* ------------------------------------------------------------------ */
/* 场景 / 步骤构造辅助                                                  */
/* ------------------------------------------------------------------ */

fn step(
    name: &str,
    method: &str,
    url: &str,
    body: Option<&str>,
    auth_header: bool,
    extract: serde_json::Value,
    assertions: serde_json::Value,
) -> ScenarioStep {
    let mut headers = Vec::new();
    if auth_header {
        headers.push(serde_json::json!({
            "key": "Authorization",
            "value": "Bearer {{token}}",
            "enabled": true
        }));
    }
    let spec = serde_json::json!({
        "params": [],
        "headers": headers,
        "path_variables": [],
        "auth": {"type": "none"},
        "body": match body {
            Some(raw) => serde_json::json!({"mode": "json", "raw": raw}),
            None => serde_json::json!({"mode": "none"}),
        },
        "timeout_ms": null,
        "follow_redirects": true,
    });
    ScenarioStep {
        name: Some(name.into()),
        request: Some(ScenarioInlineRequest {
            method: method.into(),
            url: url.into(),
            spec: serde_json::from_value(spec).expect("步骤 spec 形状"),
        }),
        extract,
        assertions,
        ..Default::default()
    }
}

fn sget(
    name: &str,
    url: &str,
    auth: bool,
    extract: serde_json::Value,
    assertions: serde_json::Value,
) -> ScenarioStep {
    step(name, "GET", url, None, auth, extract, assertions)
}

fn spost(
    name: &str,
    url: &str,
    body: &str,
    auth: bool,
    extract: serde_json::Value,
    assertions: serde_json::Value,
) -> ScenarioStep {
    step(name, "POST", url, Some(body), auth, extract, assertions)
}

fn sput(
    name: &str,
    url: &str,
    body: &str,
    auth: bool,
    extract: serde_json::Value,
    assertions: serde_json::Value,
) -> ScenarioStep {
    step(name, "PUT", url, Some(body), auth, extract, assertions)
}

fn sdel(
    name: &str,
    url: &str,
    auth: bool,
    extract: serde_json::Value,
    assertions: serde_json::Value,
) -> ScenarioStep {
    step(name, "DELETE", url, None, auth, extract, assertions)
}

/// 登录步骤（body 走环境变量 {{demo_user}} / {{demo_password}}；提取 token / userId）。
fn login_step() -> ScenarioStep {
    spost(
        "登录",
        "{{base_url}}/api/users/login",
        "{\"username\":\"{{demo_user}}\",\"password\":\"{{demo_password}}\"}",
        false,
        serde_json::json!([
            {"name": "token", "from": "body", "path": "$.token"},
            {"name": "userId", "from": "body", "path": "$.userId"}
        ]),
        serde_json::json!([
            {"type": "status", "op": "eq", "expected": 200},
            {"type": "jsonpath", "path": "$.userId", "op": "exists"}
        ]),
    )
}

/// 登录 + 加购（返回加购步骤；提取 cartItemId）。
fn add_cart_step(product_id: i64, quantity: i64) -> ScenarioStep {
    spost(
        &format!("添加商品 {product_id} ×{quantity} 到购物车"),
        "{{base_url}}/api/cart/items",
        &format!("{{\"productId\":{product_id},\"quantity\":{quantity}}}"),
        true,
        serde_json::json!([{"name": "cartItemId", "from": "body", "path": "$.cartItemId"}]),
        serde_json::json!([
            {"type": "status", "op": "eq", "expected": 201},
            {"type": "jsonpath", "path": "$.cartItemId", "op": "exists"}
        ]),
    )
}

fn place_order_step(extract_order: bool) -> ScenarioStep {
    spost(
        "创建订单",
        "{{base_url}}/api/orders",
        "{\"cartItemId\":{{cartItemId}}}",
        true,
        if extract_order {
            serde_json::json!([
                {"name": "orderId", "from": "body", "path": "$.orderId"},
                {"name": "orderNo", "from": "body", "path": "$.orderNo"},
                {"name": "totalAmount", "from": "body", "path": "$.totalAmount"}
            ])
        } else {
            serde_json::json!([])
        },
        serde_json::json!([
            {"type": "status", "op": "eq", "expected": 201},
            {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PENDING"}
        ]),
    )
}

const NULL: serde_json::Value = serde_json::Value::Null;

fn scenario(
    id: u64,
    project_id: Uuid,
    folder_id: Uuid,
    sort: i64,
    name: &str,
    description: &str,
    steps: Vec<ScenarioStep>,
) -> Scenario {
    Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: demo_id(id),
        project_id,
        name: format!("[Demo] {name}"),
        description: format!("[Demo v1] {description}"),
        category: "电商".into(),
        folder_id: Some(folder_id),
        sort_order: sort,
        steps,
        script: None,
        tags: vec!["demo".into()],
        favorite: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

/* ------------------------------------------------------------------ */
/* 场景定义（34 个）                                                    */
/* ------------------------------------------------------------------ */

#[allow(clippy::too_many_lines)]
fn demo_scenarios(project_id: Uuid, folders: &[Uuid]) -> Vec<Scenario> {
    let [f_user, f_product, f_cart, f_order, f_pay, f_stock, f_flow, f_error] = folders else {
        unreachable!("8 个业务目录");
    };
    let base = "{{base_url}}";
    let mut sort = 0i64;
    let mut sort_next = || {
        sort += 1;
        sort
    };
    let mut out = Vec::new();

    /* ---- 01-用户中心 ---- */
    out.push(scenario(
        100,
        project_id,
        *f_user,
        sort_next(),
        "用户注册",
        "注册随机新用户（内置变量 {{$uuid}} 保证重复执行不冲突），断言 201 与 userId。",
        vec![spost(
            "注册新用户",
            &format!("{base}/api/users/register"),
            "{\"username\":\"demo_{{$uuid}}\",\"password\":\"Demo@123456\",\"email\":\"{{$uuid}}@demo.test\"}",
            false,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 201},
                {"type": "jsonpath", "path": "$.userId", "op": "exists"}
            ]),
        )],
    ));
    out.push(scenario(
        101,
        project_id,
        *f_user,
        sort_next(),
        "用户登录",
        "使用环境变量 {{demo_user}} / {{demo_password}} 登录，提取 token 与 userId（跨场景传递的起点）。",
        vec![login_step()],
    ));
    out.push(scenario(
        102,
        project_id,
        *f_user,
        sort_next(),
        "用户信息查询",
        "登录后携带 Bearer token 查询当前用户，断言用户名等于环境变量。",
        vec![
            login_step(),
            sget(
                "查询当前用户",
                &format!("{base}/api/users/me"),
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.username", "op": "eq", "expected": "{{demo_user}}"}
                ]),
            ),
        ],
    ));

    /* ---- 02-商品中心 ---- */
    out.push(scenario(
        103,
        project_id,
        *f_product,
        sort_next(),
        "商品列表查询",
        "查询商品列表，断言至少 3 个商品（length 断言演示）。",
        vec![sget(
            "查询商品列表",
            &format!("{base}/api/products"),
            false,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "length", "path": "$.products", "op": "gte", "expected": 3}
            ]),
        )],
    ));
    out.push(scenario(
        104,
        project_id,
        *f_product,
        sort_next(),
        "商品详情查询",
        "查询商品 10001 详情，断言名称与价格（数字宽松比较）。",
        vec![sget(
            "查询商品 10001",
            &format!("{base}/api/products/10001"),
            false,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "jsonpath", "path": "$.name", "op": "eq", "expected": "无线蓝牙耳机"},
                {"type": "jsonpath", "path": "$.price", "op": "eq", "expected": 199}
            ]),
        )],
    ));
    out.push(scenario(
        105,
        project_id,
        *f_product,
        sort_next(),
        "商品库存查询",
        "查询商品 10001 库存，断言字段存在且非负（不锁定具体值，链路扣减后仍可重跑）。",
        vec![sget(
            "查询商品 10001 库存",
            &format!("{base}/api/products/10001/stock"),
            false,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "jsonpath", "path": "$.stock", "op": "exists"},
                {"type": "jsonpath", "path": "$.stock", "op": "gte", "expected": 0}
            ]),
        )],
    ));

    /* ---- 03-购物车 ---- */
    out.push(scenario(
        106,
        project_id,
        *f_cart,
        sort_next(),
        "添加商品到购物车",
        "登录 + 加购商品 10001 ×2，提取 cartItemId（场景内跨步骤传递）。",
        vec![login_step(), add_cart_step(10001, 2)],
    ));
    out.push(scenario(
        107,
        project_id,
        *f_cart,
        sort_next(),
        "修改购物车数量",
        "登录 + 加购 + 把数量改为 3，断言修改生效（{{cartItemId}} 场景内传递）。",
        vec![
            login_step(),
            add_cart_step(10001, 2),
            sput(
                "修改数量为 3",
                &format!("{base}/api/cart/items/{{{{cartItemId}}}}"),
                "{\"quantity\":3}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.quantity", "op": "eq", "expected": 3}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        108,
        project_id,
        *f_cart,
        sort_next(),
        "删除购物车商品",
        "登录 + 加购 + 删除，断言 deleted = true。",
        vec![
            login_step(),
            add_cart_step(10001, 1),
            sdel(
                "删除购物车项",
                &format!("{base}/api/cart/items/{{{{cartItemId}}}}"),
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.deleted", "op": "eq", "expected": true}
                ]),
            ),
        ],
    ));

    /* ---- 04-订单中心 ---- */
    out.push(scenario(
        109,
        project_id,
        *f_order,
        sort_next(),
        "创建订单",
        "登录 + 加购 10002 ×1 + 下单，提取 orderId / orderNo / totalAmount。",
        vec![
            login_step(),
            add_cart_step(10002, 1),
            place_order_step(true),
        ],
    ));
    out.push(scenario(
        110,
        project_id,
        *f_order,
        sort_next(),
        "查询订单详情",
        "登录 + 加购 + 下单 + 查单，断言金额等于下单时提取的 {{totalAmount}}。",
        vec![
            login_step(),
            add_cart_step(10002, 1),
            place_order_step(true),
            sget(
                "查询订单详情",
                &format!("{base}/api/orders/{{{{orderId}}}}"),
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.totalAmount", "op": "eq", "expected": "{{totalAmount}}"},
                    {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PENDING"}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        111,
        project_id,
        *f_order,
        sort_next(),
        "取消订单",
        "登录 + 查库存（提取 {{stockBefore}}）+ 加购 + 下单 + 取消 + 再查库存，断言库存回滚一致。",
        vec![
            login_step(),
            sget(
                "查询 10002 当前库存",
                &format!("{base}/api/inventory/10002"),
                false,
                serde_json::json!([{"name": "stockBefore", "from": "body", "path": "$.stock"}]),
                serde_json::json!([{"type": "status", "op": "eq", "expected": 200}]),
            ),
            add_cart_step(10002, 1),
            place_order_step(true),
            spost(
                "取消订单",
                &format!("{base}/api/orders/{{{{orderId}}}}/cancel"),
                "{}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "CANCELLED"}
                ]),
            ),
            sget(
                "库存应回滚到下单前",
                &format!("{base}/api/inventory/10002"),
                false,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.stock", "op": "eq", "expected": "{{stockBefore}}"}
                ]),
            ),
        ],
    ));

    /* ---- 05-支付中心 ---- */
    let preview_step = spost(
        "支付预览",
        &format!("{base}/api/payments/preview"),
        "{\"orderId\":{{orderId}},\"totalAmount\":{{totalAmount}}}",
        true,
        serde_json::json!([{"name": "paymentToken", "from": "body", "path": "$.paymentToken"}]),
        serde_json::json!([
            {"type": "status", "op": "eq", "expected": 200},
            {"type": "jsonpath", "path": "$.payable", "op": "eq", "expected": "{{totalAmount}}"}
        ]),
    );
    let pay_step = |token_expr: &str| {
        spost(
            "发起支付",
            &format!("{base}/api/payments"),
            // orderId 无引号：整值变量由 typed/字符串渲染还原为数字。
            &format!("{{\"orderId\":{{{{orderId}}}},\"paymentToken\":\"{token_expr}\"}}"),
            true,
            serde_json::json!([
                {"name": "paymentId", "from": "body", "path": "$.paymentId"},
                {"name": "paymentStatus", "from": "body", "path": "$.paymentStatus"}
            ]),
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 201},
                {"type": "jsonpath", "path": "$.paymentStatus", "op": "eq", "expected": "SUCCESS"}
            ]),
        )
    };
    out.push(scenario(
        112,
        project_id,
        *f_pay,
        sort_next(),
        "支付预览",
        "登录 + 加购 + 下单 + 预览，提取 paymentToken，断言应付金额等于 {{totalAmount}}。",
        vec![
            login_step(),
            add_cart_step(10001, 1),
            place_order_step(true),
            preview_step.clone(),
        ],
    ));
    out.push(scenario(
        113,
        project_id,
        *f_pay,
        sort_next(),
        "支付成功",
        "全链路支付：下单 → 预览 → 支付成功 → 查单断言 PAID / SUCCESS。",
        vec![
            login_step(),
            add_cart_step(10001, 1),
            place_order_step(true),
            preview_step.clone(),
            pay_step("{{paymentToken}}"),
            sget(
                "查询订单支付状态",
                &format!("{base}/api/orders/{{{{orderId}}}}"),
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PAID"},
                    {"type": "jsonpath", "path": "$.paymentStatus", "op": "eq", "expected": "SUCCESS"}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        114,
        project_id,
        *f_pay,
        sort_next(),
        "支付失败",
        "使用无效 paymentToken 支付，断言 409 + 错误码，订单保持 PENDING（异常即预期）。",
        vec![
            login_step(),
            add_cart_step(10001, 1),
            place_order_step(true),
            preview_step.clone(),
            spost(
                "用无效 token 支付（应被拒绝）",
                &format!("{base}/api/payments"),
                "{\"orderId\":{{orderId}},\"paymentToken\":\"invalid-token-xxx\"}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 409},
                    {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "PAYMENT_TOKEN_INVALID"}
                ]),
            ),
            sget(
                "订单应保持待支付",
                &format!("{base}/api/orders/{{{{orderId}}}}"),
                true,
                NULL,
                serde_json::json!([
                    {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PENDING"}
                ]),
            ),
        ],
    ));

    /* ---- 06-库存中心 ---- */
    out.push(scenario(
        115,
        project_id,
        *f_stock,
        sort_next(),
        "库存查询",
        "查询 10002 库存，断言存在且非负。",
        vec![sget(
            "查询库存",
            &format!("{base}/api/inventory/10002"),
            false,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "jsonpath", "path": "$.stock", "op": "exists"},
                {"type": "jsonpath", "path": "$.stock", "op": "gte", "expected": 0}
            ]),
        )],
    ));
    out.push(scenario(
        116,
        project_id,
        *f_stock,
        sort_next(),
        "库存扣减",
        "查当前库存（提取 {{stockBefore}}）→ 扣减 1 → 断言扣减接口返回扣减后库存；扣减与回滚的精确一致性由「库存回滚」场景验证。",
        vec![
            sget(
                "查询扣减前库存",
                &format!("{base}/api/inventory/10002"),
                false,
                serde_json::json!([{"name": "stockBefore", "from": "body", "path": "$.stock"}]),
                serde_json::json!([{"type": "status", "op": "eq", "expected": 200}]),
            ),
            spost(
                "扣减 1 件库存",
                &format!("{base}/api/inventory/deduct"),
                "{\"productId\":10002,\"quantity\":1}",
                false,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.stock", "op": "exists"},
                    {"type": "jsonpath", "path": "$.stock", "op": "gte", "expected": 0}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        117,
        project_id,
        *f_stock,
        sort_next(),
        "库存回滚",
        "查库存（提取 {{stockBefore}}）→ 扣 1 → 回滚 1 → 再查，断言库存与扣减前一致。",
        vec![
            sget(
                "查询扣减前库存",
                &format!("{base}/api/inventory/10002"),
                false,
                serde_json::json!([{"name": "stockBefore", "from": "body", "path": "$.stock"}]),
                serde_json::json!([{"type": "status", "op": "eq", "expected": 200}]),
            ),
            spost(
                "扣减 1 件",
                &format!("{base}/api/inventory/deduct"),
                "{\"productId\":10002,\"quantity\":1}",
                false,
                NULL,
                serde_json::json!([{"type": "status", "op": "eq", "expected": 200}]),
            ),
            spost(
                "回滚 1 件",
                &format!("{base}/api/inventory/rollback"),
                "{\"productId\":10002,\"quantity\":1}",
                false,
                NULL,
                serde_json::json!([{"type": "status", "op": "eq", "expected": 200}]),
            ),
            sget(
                "库存应与扣减前一致",
                &format!("{base}/api/inventory/10002"),
                false,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.stock", "op": "eq", "expected": "{{stockBefore}}"}
                ]),
            ),
        ],
    ));

    /* ---- 07-核心链路（套件 A 成员：批次 pass_vars 跨场景传递演示）---- */
    out.push(scenario(
        118,
        project_id,
        *f_flow,
        sort_next(),
        "链路·用户登录",
        "套件 A 第 1 步：登录并提取 token / userId，传递给后续场景。",
        vec![login_step()],
    ));
    out.push(scenario(
        119,
        project_id,
        *f_flow,
        sort_next(),
        "链路·商品列表查询",
        "套件 A 第 2 步：使用上个场景提取的 {{token}} 查询商品列表。",
        vec![sget(
            "查询商品列表（带 token）",
            &format!("{base}/api/products"),
            true,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "length", "path": "$.products", "op": "gte", "expected": 3}
            ]),
        )],
    ));
    out.push(scenario(
        120,
        project_id,
        *f_flow,
        sort_next(),
        "链路·商品详情查询",
        "套件 A 第 3 步：查询商品 10001 详情（继续复用 {{token}}）。",
        vec![sget(
            "查询商品 10001（带 token）",
            &format!("{base}/api/products/10001"),
            true,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "jsonpath", "path": "$.name", "op": "eq", "expected": "无线蓝牙耳机"}
            ]),
        )],
    ));
    out.push(scenario(
        121,
        project_id,
        *f_flow,
        sort_next(),
        "链路·添加商品到购物车",
        "套件 A 第 4 步：加购 10001 ×2，提取 cartItemId 传递给后续场景。",
        vec![add_cart_step(10001, 2)],
    ));
    out.push(scenario(
        122,
        project_id,
        *f_flow,
        sort_next(),
        "链路·修改购物车数量",
        "套件 A 第 5 步：用上一场景传递的 {{cartItemId}} 改数量为 3。",
        vec![sput(
            "修改数量为 3",
            &format!("{base}/api/cart/items/{{{{cartItemId}}}}"),
            "{\"quantity\":3}",
            true,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "jsonpath", "path": "$.quantity", "op": "eq", "expected": 3}
            ]),
        )],
    ));
    out.push(scenario(
        123,
        project_id,
        *f_flow,
        sort_next(),
        "链路·创建订单",
        "套件 A 第 6 步：用 {{cartItemId}} 与 {{userId}} 下单，提取 orderId / orderNo / totalAmount。",
        vec![spost(
            "创建订单",
            &format!("{base}/api/orders"),
            "{\"cartItemId\":{{cartItemId}}}",
            true,
            serde_json::json!([
                {"name": "orderId", "from": "body", "path": "$.orderId"},
                {"name": "orderNo", "from": "body", "path": "$.orderNo"},
                {"name": "totalAmount", "from": "body", "path": "$.totalAmount"}
            ]),
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 201},
                {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PENDING"},
                {"type": "jsonpath", "path": "$.userId", "op": "eq", "expected": "{{userId}}"}
            ]),
        )],
    ));
    out.push(scenario(
        124,
        project_id,
        *f_flow,
        sort_next(),
        "链路·支付预览",
        "套件 A 第 7 步：用 {{orderId}} / {{totalAmount}} 预览，提取 paymentToken。",
        vec![preview_step.clone()],
    ));
    out.push(scenario(
        125,
        project_id,
        *f_flow,
        sort_next(),
        "链路·支付成功",
        "套件 A 第 8 步：用 {{orderId}} / {{paymentToken}} 支付成功，提取 paymentId。",
        vec![pay_step("{{paymentToken}}")],
    ));
    out.push(scenario(
        126,
        project_id,
        *f_flow,
        sort_next(),
        "链路·查询订单详情",
        "套件 A 第 9 步：查单断言 PAID / SUCCESS，金额等于 3 个场景前提取的 {{totalAmount}}。",
        vec![sget(
            "查询订单详情",
            &format!("{base}/api/orders/{{{{orderId}}}}"),
            true,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 200},
                {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PAID"},
                {"type": "jsonpath", "path": "$.paymentStatus", "op": "eq", "expected": "SUCCESS"},
                {"type": "jsonpath", "path": "$.totalAmount", "op": "eq", "expected": "{{totalAmount}}"}
            ]),
        )],
    ));

    /* ---- 08-异常场景 ---- */
    out.push(scenario(
        127,
        project_id,
        *f_error,
        sort_next(),
        "异常·用户登录失败",
        "密码错误 → 401 INVALID_CREDENTIALS（预期错误 = 场景通过）。",
        vec![spost(
            "错误密码登录（预期 401）",
            &format!("{base}/api/users/login"),
            "{\"username\":\"{{demo_user}}\",\"password\":\"WrongPassword!\"}",
            false,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 401},
                {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "INVALID_CREDENTIALS"}
            ]),
        )],
    ));
    out.push(scenario(
        128,
        project_id,
        *f_error,
        sort_next(),
        "异常·查询不存在的商品",
        "GET /api/products/99999 → 404 PRODUCT_NOT_FOUND。",
        vec![sget(
            "查询不存在的商品（预期 404）",
            &format!("{base}/api/products/99999"),
            false,
            NULL,
            serde_json::json!([
                {"type": "status", "op": "eq", "expected": 404},
                {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "PRODUCT_NOT_FOUND"}
            ]),
        )],
    ));
    out.push(scenario(
        129,
        project_id,
        *f_error,
        sort_next(),
        "异常·商品库存不足",
        "加购库存为 0 的商品 C 并下单 → 409 INSUFFICIENT_STOCK，且库存保持 0、不产生有效订单。",
        vec![
            login_step(),
            add_cart_step(10003, 1),
            spost(
                "下单（预期库存不足）",
                &format!("{base}/api/orders"),
                "{\"cartItemId\":{{cartItemId}}}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 409},
                    {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "INSUFFICIENT_STOCK"}
                ]),
            ),
            sget(
                "库存应保持 0",
                &format!("{base}/api/inventory/10003"),
                false,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 200},
                    {"type": "jsonpath", "path": "$.stock", "op": "eq", "expected": 0}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        130,
        project_id,
        *f_error,
        sort_next(),
        "异常·订单重复提交",
        "同一 cartItemId 第二次下单 → 409 DUPLICATE_ORDER。",
        vec![
            login_step(),
            add_cart_step(10002, 1),
            place_order_step(false),
            spost(
                "重复提交订单（预期 409）",
                &format!("{base}/api/orders"),
                "{\"cartItemId\":{{cartItemId}}}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 409},
                    {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "DUPLICATE_ORDER"}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        131,
        project_id,
        *f_error,
        sort_next(),
        "异常·支付失败",
        "预览拿到合法 token 后故意提交被篡改的 token → 409 PAYMENT_TOKEN_INVALID，订单保持 PENDING。",
        vec![
            login_step(),
            add_cart_step(10001, 1),
            place_order_step(true),
            preview_step.clone(),
            spost(
                "篡改 token 支付（预期 409）",
                &format!("{base}/api/payments"),
                "{\"orderId\":{{orderId}},\"paymentToken\":\"{{paymentToken}}-tampered\"}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 409},
                    {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "PAYMENT_TOKEN_INVALID"}
                ]),
            ),
            sget(
                "订单应保持待支付",
                &format!("{base}/api/orders/{{{{orderId}}}}"),
                true,
                NULL,
                serde_json::json!([
                    {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PENDING"}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        132,
        project_id,
        *f_error,
        sort_next(),
        "异常·取消已支付订单",
        "支付成功后再取消 → 409 CANNOT_CANCEL_PAID。",
        vec![
            login_step(),
            add_cart_step(10001, 1),
            place_order_step(true),
            preview_step.clone(),
            pay_step("{{paymentToken}}"),
            spost(
                "取消已支付订单（预期 409）",
                &format!("{base}/api/orders/{{{{orderId}}}}/cancel"),
                "{}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 409},
                    {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "CANNOT_CANCEL_PAID"}
                ]),
            ),
        ],
    ));
    out.push(scenario(
        133,
        project_id,
        *f_error,
        sort_next(),
        "异常·重复支付",
        "同一订单第二次支付 → 409 ALREADY_PAID。",
        vec![
            login_step(),
            add_cart_step(10001, 1),
            place_order_step(true),
            preview_step.clone(),
            pay_step("{{paymentToken}}"),
            spost(
                "重复支付（预期 409）",
                &format!("{base}/api/payments"),
                "{\"orderId\":{{orderId}},\"paymentToken\":\"{{paymentToken}}\"}",
                true,
                NULL,
                serde_json::json!([
                    {"type": "status", "op": "eq", "expected": 409},
                    {"type": "jsonpath", "path": "$.error.code", "op": "eq", "expected": "ALREADY_PAID"}
                ]),
            ),
        ],
    ));

    out
}

/* ------------------------------------------------------------------ */
/* 内容指纹（幂等 / 用户修改识别）                                       */
/* ------------------------------------------------------------------ */

/// 场景种子内容指纹（排除 created_at / updated_at / sort_order 等易变字段）。
fn scenario_fingerprint(s: &Scenario) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_string(&(
        &s.name,
        &s.description,
        &s.category,
        &s.steps,
        &s.setup,
        &s.teardown,
        &s.folder_id,
        &s.tags,
    ))
    .ok()
    .unwrap_or_default()
    .hash(&mut hasher);
    hasher.finish()
}

fn hash_key(scenario_id: Uuid) -> String {
    format!("demo_ecom_hash:{scenario_id}")
}

/* ------------------------------------------------------------------ */
/* Seed 主流程                                                          */
/* ------------------------------------------------------------------ */

/// 向已有库补种电商 Demo（幂等；不覆盖用户修改过的 Demo 场景）。
pub async fn seed_ecom_demo(db: &SqlitePool) -> Result<EcomSeedReport> {
    seed_inner(db, false).await
}

/// 重置电商 Demo（删除全部 Demo 实体后重建；不触碰用户自建数据）。
pub async fn reset_ecom_demo(db: &SqlitePool) -> Result<EcomSeedReport> {
    seed_inner(db, true).await
}

/// 场景定义（导出给 miyo-demo 验证测试与手动补种工具）。
pub fn demo_scenario_defs(project_id: Uuid, folders: &[Uuid]) -> Vec<Scenario> {
    demo_scenarios(project_id, folders)
}

/// 套件定义（成员场景 = 固定序号）。
pub fn demo_suite_defs() -> [(&'static str, &'static str, Vec<u64>, bool); 4] {
    [
        (
            "电商核心流程回归",
            "[Demo v1] 登录 → 商品 → 购物车 → 下单 → 支付 → 查单 9 场景串联，\
             演示批次级跨场景变量传递（pass_vars）。",
            (118..=126).collect(),
            true,
        ),
        (
            "订单业务回归",
            "[Demo v1] 创建订单 → 查询详情 → 取消订单（每个场景自包含前置链路）。",
            vec![109, 110, 111],
            false,
        ),
        (
            "支付业务回归",
            "[Demo v1] 支付预览 → 支付成功 → 支付失败（异常场景断言预期错误）。",
            vec![112, 113, 114],
            false,
        ),
        (
            "异常场景测试",
            "[Demo v1] 登录失败 / 商品不存在 / 库存不足 / 重复提交 / 支付失败 / \
             取消已支付 / 重复支付——系统行为符合预期即通过。",
            (127..=133).collect(),
            false,
        ),
    ]
}

async fn seed_inner(db: &SqlitePool, force: bool) -> Result<EcomSeedReport> {
    let mut report = EcomSeedReport {
        project_id: demo_id(ID_PROJECT),
        environment_id: demo_id(ID_ENV),
        folders: 0,
        scenarios_created: 0,
        scenarios_updated: 0,
        scenarios_skipped_user_modified: 0,
        suites: 0,
        reset: force,
    };

    // 重置：删除 Demo 实体（固定 UUID；不触碰用户自建数据）。
    if force {
        for n in SCENARIO_BASE..SCENARIO_BASE + 34 {
            let _ = repo::delete_scenario(db, demo_id(n)).await;
        }
        let suites = repo::list_test_suites(db, demo_id(ID_PROJECT)).await?;
        for suite in suites {
            let _ = repo::delete_test_suite(db, suite.id).await;
        }
        let envs = repo::list_environments(db, demo_id(ID_PROJECT)).await?;
        for env in envs {
            if env.id == demo_id(ID_ENV) {
                let _ = repo::delete_environment(db, env.id).await;
            }
        }
        // 根目录级联删除子目录与其下场景（均为 Demo 实体）。
        let _ = repo::delete_scenario_folder(
            db,
            demo_id(ID_FOLDER_ROOT),
            repo::FolderDeleteMode::Cascade,
        )
        .await;
        let _ = repo::delete_project(db, demo_id(ID_PROJECT)).await;
    }

    let now = Utc::now();

    // 团队（固定 id upsert；与 mod.rs 的业务组并列）。
    let team = Team {
        id: demo_id(ID_TEAM),
        name: "小奏技术 · 电商业务".into(),
        created_at: now,
        updated_at: now,
    };
    repo::save_team(db, &team).await?;

    // 项目。
    let project = Project {
        id: demo_id(ID_PROJECT),
        name: "小奏技术 · 电商业务 Demo".into(),
        description: "集成测试电商 Demo：18 业务场景 + 9 核心链路场景 + 7 异常场景，\
                      配套本地有状态 Demo API（miyo-demo serve）。"
            .into(),
        variables: Default::default(),
        team_id: Some(team.id),
        mock_port: None,
        created_at: now,
        updated_at: now,
    };
    repo::save_project(db, &project).await?;

    // 目录树：电商业务 / 01..08。
    let root = miyo_core::model::ScenarioFolder {
        id: demo_id(ID_FOLDER_ROOT),
        project_id: project.id,
        parent_id: None,
        name: "电商业务".into(),
        sort_order: 0,
        created_at: now,
        updated_at: now,
    };
    repo::save_scenario_folder(db, &root).await?;
    let folder_names = [
        "01-用户中心",
        "02-商品中心",
        "03-购物车",
        "04-订单中心",
        "05-支付中心",
        "06-库存中心",
        "07-核心链路",
        "08-异常场景",
    ];
    let mut folder_ids = Vec::with_capacity(8);
    for (i, name) in folder_names.iter().enumerate() {
        let folder = miyo_core::model::ScenarioFolder {
            id: demo_id(FOLDER_IDS[i]),
            project_id: project.id,
            parent_id: Some(root.id),
            name: (*name).into(),
            sort_order: i as i64,
            created_at: now,
            updated_at: now,
        };
        repo::save_scenario_folder(db, &folder).await?;
        folder_ids.push(folder.id);
    }
    report.folders = folder_ids.len() + 1;

    // 环境：电商 Demo 环境（base_url 指向本地 Demo API；变量 demo_user / demo_password）。
    let env = Environment {
        id: demo_id(ID_ENV),
        project_id: project.id,
        name: "电商 Demo 环境".into(),
        base_url: demo_base_url(),
        variables: vec![
            EnvironmentVariable {
                key: "demo_user".into(),
                remote_value: String::new(),
                local_value: DEMO_USER.into(),
                local_override: Some(true),
                sensitive: Some(false),
                enabled: true,
                description: Some("Demo 登录用户名（固定测试数据）".into()),
            },
            EnvironmentVariable {
                key: "demo_password".into(),
                remote_value: String::new(),
                local_value: DEMO_PASSWORD.into(),
                local_override: Some(true),
                sensitive: Some(true),
                enabled: true,
                description: Some("Demo 登录密码（固定测试数据，非真实凭证）".into()),
            },
        ],
        created_at: now,
        updated_at: now,
    };
    repo::save_environment(db, &env).await?;

    // 场景：按内容指纹幂等（用户改过的跳过；重置时全量重建）。
    for s in demo_scenarios(project.id, &folder_ids) {
        let fingerprint = scenario_fingerprint(&s).to_string();
        // get_scenario：不存在返回 Err（视为待创建）。
        let stored = repo::get_scenario(db, s.id).await.ok();
        match (stored, force) {
            (Some(_old), false) => {
                let stored_hash = repo::get_setting(db, &hash_key(s.id)).await?;
                if stored_hash.as_deref() == Some(fingerprint.as_str()) {
                    repo::save_scenario(db, &s).await?;
                    report.scenarios_updated += 1;
                } else {
                    report.scenarios_skipped_user_modified += 1;
                }
            }
            _ => {
                repo::save_scenario(db, &s).await?;
                repo::set_setting(db, &hash_key(s.id), &fingerprint).await?;
                report.scenarios_created += 1;
            }
        }
    }

    // 套件（固定 id upsert；成员引用固定场景 id）。
    for (i, (name, description, members, _pass_vars)) in demo_suite_defs().into_iter().enumerate() {
        let suite = TestSuite {
            id: demo_id(SUITE_IDS[i]),
            project_id: project.id,
            name: format!("[Demo] {name}"),
            description: description.into(),
            folder_id: Some(demo_id(ID_FOLDER_ROOT)),
            created_at: now,
            updated_at: now,
        };
        let items: Vec<TestSuiteItem> = members
            .iter()
            .enumerate()
            .map(|(order, n)| TestSuiteItem {
                id: Uuid::new_v4(),
                suite_id: suite.id,
                // n 即场景序号（demo_scenarios 的 id 参数），不再叠加基数。
                scenario_id: demo_id(*n),
                sort_order: order as i64,
                enabled: true,
            })
            .collect();
        repo::save_test_suite(db, &suite, &items).await?;
        report.suites += 1;
    }

    // 激活项：dev 打开即进入电商 Demo（settings 覆盖写入）。
    repo::set_setting(db, KEY_ACTIVE_PROJECT, &project.id.to_string()).await?;
    repo::set_setting(
        db,
        &format!("{KEY_ACTIVE_ENVIRONMENT_PREFIX}{}", project.id),
        &env.id.to_string(),
    )
    .await?;

    Ok(report)
}
