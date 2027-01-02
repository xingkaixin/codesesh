# CodeSesh 运行时架构

后端由 Rust 实现：`crates/codesesh-core` 负责解析、查询、定价与持久化，`crates/codesesh-cli` 负责 CLI 参数、HTTP/SSE、本地只读查询、stdio MCP、安全边界、Worker 同步与系统服务生命周期。Web UI 与产品站使用 TypeScript；npm 主包仅按平台启动原生可执行文件，无旧后端回退。

## 运行模式

1. **默认单机 Web 模式**：启动时从 SQLite 恢复快照并立即提供 HTTP/SSE，后台检查官方价格并分批核对历史费用；`AgentScanner` 按“同 Agent 串行、跨 Agent 有界并发”扫描来源，经唯一 SQLite writer 事务提交会话/消息/FTS/checkpoint 后再发布不可变内存快照与 SSE；`notify` 文件事件归并后触发刷新。原生发布二进制内嵌 Web 静态资源。
2. **一次性 `--json` 模式**：在 blocking 任务中扫描所选 Agent、写入持久或临时缓存、输出 JSON 后退出，不启动 HTTP 或监听；扫描故障输出诊断并以非零码退出。
3. **Hub / Worker 模式**：Worker 复用 `AgentScanner` 采集本机并写入持久化 outbox（`crates/codesesh-core/src/sync/worker_store.rs`），主动向 Hub 心跳与分批上传；Hub 不采集，经同一 SQLite writer 按 `(source_node_id, agent, session_id)` 提交并与单机共用查询、统计、定价与 UI。同一数据目录的单机与 Hub/Worker 互斥（由 `crates/codesesh-cli/src/node_identity.rs` 模式锁约束）。
4. **本地只读查询与 stdio MCP 模式**：`codesesh search`、`codesesh show`、`codesesh usage` 与 `codesesh mcp`（`crates/codesesh-cli/src/query.rs`、`crates/codesesh-cli/src/usage.rs`、`crates/codesesh-cli/src/mcp.rs`）复用 `codesesh-core` 的 SQLite 缓存、FTS/CJK 搜索、用量统计、会话读取与文件活动查询。单机空闲时只读加载已有的 `state.db` 价格覆盖并增量刷新缓存，再以只读连接查询；已有实例持锁或处于 Hub/Worker 目录时，若存在现存缓存则直接只读打开，无缓存时扫描可用本机来源到临时缓存（无本机来源时查询空临时缓存：列表/搜索返回空列表，`show` 与 `get_session` 返回 `Session not found`），不触碰 Hub/Worker 状态；`--no-cache` 扫描本机来源到临时缓存，只读加载已有 `state.db` 价格覆盖，不写入持久缓存，也不创建或迁移 `state.db`。

<!-- repo-fact:agent-source-kinds:start -->
- 文件系统: Claude Code · Qoder · Qoder CN · Codex · Droid · DSH · Gemini CLI · Grok · Kimi-Cli · Kimi-Code · Pi · oh-my-pi
- SQLite: OpenCode · Cursor · ZCode · DeepChat · Cherry Studio · MiniMax Code · Antigravity Desktop · Antigravity CLI · Pi Roam · Dim
<!-- repo-fact:agent-source-kinds:end -->

## 职责与一致性边界

- **解析、投影与定价分工**：`crates/codesesh-core/src/agents/` 负责只读解析源格式并产出消息与计价输入（解析期可规范化来源路径并估算初值）；`complete_projections` 统一补全 `ProjectIdentity`、智能标签、中断工具结算与文件活动；服务发布时由 writer 持有定价读锁并按最新价格重算批次费用，再提交数据库并发布快照与 SSE。
- **服务写入与读写隔离**：运行中服务的会话缓存持久化统一经 `crates/codesesh-core/src/runtime/writer.rs` 单写者事务，先提交数据库再发布内存快照与 SSE；HTTP 查询使用独立只读连接和读取事务。一次性 `--json`、用户状态库（`state.db`）和 Worker outbox 各有独立存储职责。
- **单一契约与目录来源**：公开 wire DTO 定义在 `crates/codesesh-core/src/wire.rs` 并导出到 `packages/contract/src/generated/`；Agent 元数据与能力声明单一来源为 `crates/codesesh-core/src/agents/catalog.json`，前端不手写重复定义。
- **未知如实表达与失败保留**：缺失用量、成本、工具结果保持未知，不补 0 或推测；扫描失败或来源消失保留已提交数据，删除必须有明确扫描证据；被拒绝或取消的批次不推进 checkpoint。

子系统细节见 [design/scanning-and-caching.md](./design/scanning-and-caching.md)、[design/sqlite-storage.md](./design/sqlite-storage.md) 与 [design/hub-worker.md](./design/hub-worker.md)。
