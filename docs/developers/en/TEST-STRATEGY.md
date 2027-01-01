# Test Strategy

Miyo validation is split into the backend workspace, the independent Tauri workspace and the frontend, plus manual smoke testing and frontend E2E regression.

## Local and CI gates

```bash
# Backend root workspace
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Independent Tauri workspace
cd crates/miyo-tauri
cargo fmt --all -- --check
cargo check
cargo test

# Frontend
bash scripts/ensure-mcp-bin.sh
cd frontend
npm run lint
npm test
npm run build
```

## Manual and end-to-end verification

- Manual acceptance checklist: [SMOKE_TEST.md](../../SMOKE_TEST.md)
- Frontend E2E regression: [E2E_TESTING.md](../../E2E_TESTING.md)
- Plugin tests and performance notes: [plugin/TESTING.md](../../plugin/TESTING.md)

## Contract tests

- Rust models / IPC response fields use `snake_case`; verify serialization contract tests when adding fields.
- New Tauri commands must be registered in `generate_handler!`, the `build.rs` command list and `permissions/default.toml`.
- Changes to miyo-tauri command-layer DTOs require regenerating and committing `frontend/src/types/generated/`.
