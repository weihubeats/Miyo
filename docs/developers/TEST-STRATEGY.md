# 测试策略

Miyo 的验证分为后端 workspace、独立 Tauri workspace 与前端三层，另有人工冒烟和前端 E2E 回归。

## 本地与 CI 门禁

```bash
# 后端根 workspace
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 独立 Tauri workspace
cd crates/miyo-tauri
cargo fmt --all -- --check
cargo check
cargo test

# 前端
bash scripts/ensure-mcp-bin.sh
cd frontend
npm run lint
npm test
npm run build
```

## 人工与端到端验证

- 手动验收流程：[SMOKE_TEST.md](../SMOKE_TEST.md)
- 前端 E2E 回归：[E2E_TESTING.md](../E2E_TESTING.md)
- 插件测试与性能记录：[plugin/TESTING.md](../plugin/TESTING.md)

## 契约测试

- Rust 模型 / IPC 响应字段使用 `snake_case`，新增字段需确认序列化契约测试。
- 新增 Tauri 命令需同步登记 `generate_handler!`、`build.rs` 命令清单与 `permissions/default.toml`。
- 修改 miyo-tauri 命令层 DTO 时，需要重新生成并提交 `frontend/src/types/generated/` 产物。
