//! Demo 业务状态：固定种子数据 + SQLite 持久化（单表 JSON 快照）。
//!
//! 数据模型刻意保持简单（购物车 / 订单 / 支付均为扁平记录），语义按真实
//! 电商设计：登录发 token、下单扣库存、取消回滚、重复提交 / 重复支付拒绝、
//! 支付令牌一次一用。禁止使用真实用户信息与支付凭证。

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Demo 用户（种子：demo_user / Demo@123456）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoUser {
    pub user_id: i64,
    pub username: String,
    pub password: String,
    pub email: String,
}

/// 商品（固定 3 件；10003 库存 0 用于「库存不足」异常演示）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Product {
    pub product_id: i64,
    pub name: String,
    pub price: f64,
    /// 种子库存（重置时恢复到该值）。
    pub stock: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartItem {
    pub id: i64,
    pub user_id: i64,
    pub product_id: i64,
    pub quantity: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: i64,
    pub no: String,
    pub user_id: i64,
    pub cart_item_id: i64,
    pub product_id: i64,
    pub quantity: i64,
    pub total_amount: f64,
    pub status: String,
    pub payment_status: String,
    pub payment_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payment {
    pub id: i64,
    pub order_id: i64,
    pub status: String,
    pub amount: f64,
}

/// Demo 全量业务状态（cart / orders / payments 持久化到 SQLite；
/// tokens 内存态即可——服务重启后重新登录）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DemoState {
    pub users: Vec<DemoUser>,
    pub products: Vec<Product>,
    pub inventory: HashMap<i64, i64>,
    pub cart: Vec<CartItem>,
    pub orders: Vec<Order>,
    pub payments: Vec<Payment>,
    /// token → user_id。
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub tokens: HashMap<String, i64>,
    /// 购物车项 / 订单 / 支付共用的自增序号。
    #[serde(default)]
    pub seq: i64,
}

impl DemoState {
    /// 固定种子（与 seed/ecom.rs 的固定测试数据一致）。
    pub fn seed() -> Self {
        let users = vec![DemoUser {
            user_id: 1,
            username: "demo_user".into(),
            password: "Demo@123456".into(),
            email: "demo@example.com".into(),
        }];
        let products = vec![
            Product {
                product_id: 10001,
                name: "无线蓝牙耳机".into(),
                price: 199.00,
                stock: 100,
            },
            Product {
                product_id: 10002,
                name: "机械键盘".into(),
                price: 399.00,
                stock: 50,
            },
            Product {
                product_id: 10003,
                name: "显示器".into(),
                price: 1299.00,
                stock: 0,
            },
        ];
        let inventory = products
            .iter()
            .map(|p| (p.product_id, p.stock))
            .collect::<HashMap<_, _>>();
        DemoState {
            users,
            products,
            inventory,
            cart: Vec::new(),
            orders: Vec::new(),
            payments: Vec::new(),
            tokens: HashMap::new(),
            seq: 1000,
        }
    }

    /// 运行时序号起点（cart / order / payment 共用自增）。
    pub fn seq_base(&self) -> i64 {
        self.seq.max(1000)
    }

    pub fn next_seq(&mut self) -> i64 {
        self.seq += 1;
        self.seq
    }
}

/// Demo API 独立库文件（与应用库隔离；dev 数据目录下）。
pub fn demo_db_path() -> PathBuf {
    miyo_storage::db::data_dir().join("demo-api.db")
}
