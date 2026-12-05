# @codesesh/contract

浏览器安全契约包：公开服务 DTO 由 Rust 生成，前端共享纯逻辑保持 TypeScript。本包不得依赖 Node 运行时、SQLite 或 Agent 扫描模块（`packages/contract/src/__tests__/browser-safe.test.ts` 检查产物边界）。测试夹具仅从 `@codesesh/contract/test-fixtures` 导出。

## 单一来源约束

- `crates/codesesh-core/src/model.rs` 定义共用基础类型与内部解析模型，`crates/codesesh-core/src/wire.rs` 定义公开服务 DTO；仅当公开可选性或字段集合与内部模型不同时才定义独立 wire 类型，HTTP 边界统一使用 `wire` DTO 避免动态 JSON 绕过契约。
- `packages/contract/src/generated/` 由 `pnpm generate:rust-contract` 生成，**不要手改**；CI 会检查生成目录无任何修改或新增未跟踪漂移。`package build` 不隐式触发 Cargo。
- 因 `ts-rs` 无字段级 `readonly`，exporter 对 `SessionReference` 加 `Readonly` 包装并标记公开会话的 `reference` 为 `readonly`，以兼容既有只读身份约束。
- Agent 目录唯一来源为 `crates/codesesh-core/src/agents/catalog.json`，经 exporter 生成 `as const` 常量供前端与产品站消费。
