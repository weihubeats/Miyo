# 电商业务 Demo（集成测试）

本文说明 Miyo 集成测试模块的电商业务 Demo：本地有状态 Demo API、
固定种子数据、34 个测试场景、4 个测试套件与跨场景变量传递演示。

打开 Miyo 开发环境（`npm run tauri dev`）即可直接使用——无需手动创建任何数据。

## 1. 组成

| 部分 | 位置 | 说明 |
| --- | --- | --- |
| Demo API 服务 | `crates/miyo-demo` | axum 本地有状态电商后端（用户 / 商品 / 购物车 / 订单 / 支付 / 库存），SQLite 单文件持久化，仅开发环境使用 |
| Demo seed | `crates/miyo-storage/src/seed/ecom.rs` | 目录 / 场景 / 套件 / 环境初始化（`#[cfg(debug_assertions)]`，release 不编译） |
| 批次级变量传递 | `crates/miyo-test/src/batch.rs` | `BatchPolicy.pass_vars`：串行执行时前一个场景提取的变量传入下一个场景（迁移 0040 持久化开关） |
| dev 自动启动 | `crates/miyo-tauri/src/lib.rs` | dev 启动时补种 Demo 数据 + 自动拉起 Demo API（127.0.0.1:4050~4069 探测） |

## 2. 快速开始

```bash
cd frontend && npm run tauri dev     # 一站式：迁移 → seed → Demo API → 桌面应用
```

启动后：项目「小奏技术 · 电商业务 Demo」自动激活；集成测试页可见
「电商业务」目录树（8 个子目录、34 个场景）与 4 个套件；
环境「电商 Demo 环境」的 `base_url` 指向本地 Demo API。

单独管理：

```bash
cargo run -p miyo-demo -- serve            # 独立启动 Demo API（默认 4050）
cargo run -p miyo-demo -- seed             # 向 dev 库补种（幂等；不覆盖用户改过的 Demo 场景）
cargo run -p miyo-demo -- seed --reset     # 重置：删除 Demo 实体重建（不动用户自建数据）
cargo run -p miyo-demo -- reset-data       # 清空 Demo API 业务数据（恢复固定种子）
npm run demo / demo:seed / demo:reset / demo:reset-data   # 等价 npm 封装（frontend 下）
POST http://127.0.0.1:4050/api/demo/reset  # 运行中一键重置
```

## 3. Demo API

Base URL：`http://127.0.0.1:4050`（`--port` / `MIYO_DEMO_PORT` 可覆盖；只绑 127.0.0.1）。

| 分组 | 接口 |
| --- | --- |
| 用户 | `POST /api/users/register`、`POST /api/users/login`、`GET /api/users/me`（Bearer） |
| 商品 | `GET /api/products`、`GET /api/products/{id}`、`GET /api/products/{id}/stock` |
| 购物车 | `POST /api/cart/items`、`PUT /api/cart/items/{id}`、`DELETE /api/cart/items/{id}`、`GET /api/cart`（Bearer） |
| 订单 | `POST /api/orders`（按 cartItemId 下单，扣库存）、`GET /api/orders/{id}`、`POST /api/orders/{id}/cancel`（回滚库存）（Bearer） |
| 支付 | `POST /api/payments/preview`（发 paymentToken）、`POST /api/payments`（令牌一次一用）、`GET /api/payments/{id}`（Bearer） |
| 库存 | `GET /api/inventory/{productId}`、`POST /api/inventory/deduct`、`POST /api/inventory/rollback` |
| 管理 | `POST /api/demo/reset`（恢复固定种子）、`GET /api/demo/health` |

错误响应统一 `{"error": {"code": "…", "message": "…"}}`，场景按 code 断言。
关键业务语义：登录发 token、下单扣库存（不足 → 409 `INSUFFICIENT_STOCK` 不建单）、
取消回滚库存、同一 cartItem 重复下单 → 409 `DUPLICATE_ORDER`、
已支付订单取消 → 409 `CANNOT_CANCEL_PAID`、重复支付 → 409 `ALREADY_PAID`、
预览令牌一次一用（不匹配 → 409 `PAYMENT_TOKEN_INVALID`）。

## 4. 固定测试数据（禁止真实用户信息 / 支付凭证）

- 用户：`demo_user` / `Demo@123456` / `demo@example.com`（环境变量 `demo_user` / `demo_password` 注入场景）；
- 商品：10001 无线蓝牙耳机 ¥199×100、10002 机械键盘 ¥399×50、10003 显示器 ¥1299×**0**（库存不足演示）；
- 购物车 / 订单 / 支付初始为空；`/api/demo/reset` 一键恢复。

## 5. 场景与套件

34 个场景全部内联请求（`{{base_url}}` + 环境变量 + `{{提取变量}}` 引用语法）：

| 目录 | 场景 |
| --- | --- |
| 01-用户中心 | 注册（`{{$uuid}}` 幂等）/ 登录（提取 token、userId）/ 信息查询 |
| 02-商品中心 | 列表（length 断言）/ 详情（价格断言）/ 库存查询 |
| 03-购物车 | 添加（提取 cartItemId）/ 修改数量 / 删除 |
| 04-订单中心 | 创建订单（提取 orderId/orderNo/totalAmount）/ 查询详情（金额断言）/ 取消（库存回滚断言） |
| 05-支付中心 | 预览（提取 paymentToken）/ 支付成功（查单断言 PAID）/ 支付失败（无效令牌，订单保持 PENDING） |
| 06-库存中心 | 库存查询 / 库存扣减 / 库存回滚（前后一致断言） |
| 07-核心链路 | 9 个套件 A 专用单步场景（见下） |
| 08-异常场景 | 登录失败 / 商品不存在 / 库存不足 / 重复提交 / 支付失败 / 取消已支付 / 重复支付——**预期错误被断言捕获即通过** |

| 套件 | 成员 | 说明 |
| --- | --- | --- |
| A 电商核心流程回归 | 07 目录 9 场景串行 + **pass_vars** | 登录 → 列表 → 详情 → 加购 → 改数量 → 下单 → 预览 → 支付 → 查单；token / userId / cartItemId / orderId / totalAmount 逐级传递，查单断言金额等于 3 个场景前提取的 `{{totalAmount}}`（199×3=597） |
| B 订单业务回归 | 创建订单 → 查询详情 → 取消 | 每场景自包含前置链路 |
| C 支付业务回归 | 预览 → 支付成功 → 支付失败 | 同上 |
| D 异常场景测试 | 08 目录 7 场景 | 失败策略 continue，全部通过（异常即预期） |

跨场景传递机制：批次 `pass_vars`（迁移 0040，随批次持久化）。串行执行时，
前一个场景的最终变量池回灌批次上下文并合并进下一个场景的初始变量；
并行模式无顺序语义，不传递。桌面端执行套件时默认开启（`RunTestBatchArgs.pass_vars`）。

## 6. 幂等与数据保护

- seed 以 **固定 UUID（0xEC0DE 前缀）** + 场景内容指纹（settings `demo_ecom_hash:{id}`）识别：
  - 场景与种子一致 → 按种子重写（升级种子定义）；用户改过 → **跳过不覆盖**；
  - 重复执行不产生重复目录 / 场景 / 套件；
- `seed --reset` 只删除 Demo 实体（固定 UUID），不触碰用户自建数据；
- dev 每次启动：`reset_dev_database` 清库 → 全量 seed（含电商 Demo）→ 激活项指向电商 Demo 项目；
- release 构建：seed 模块与 demo 启动分支均不编译，Demo API 不会启动。

## 7. 无头验证

`cargo test -p miyo-demo`：真实引擎（`execute_batch` 调度 + `run_scenario_lifecycle`）
执行 4 个套件全部 25 次场景运行，断言套件 A 的跨场景变量链完整（含 597 金额）；
另有直连 API 的健康检查 / 固定种子 / 数据重置测试。
