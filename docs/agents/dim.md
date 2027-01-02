# Dim 接入说明与兼容边界

`dim` 适配器实现见 `crates/codesesh-core/src/agents/dim.rs`，工具展示策略见 `apps/web/src/components/session-detail/tool-strategy/dim.ts`。

## 存储结构与路径解析

依据上游 `arcships/dim`（`dim-cli` 渠道路径解析、`dim-app-server` SQLite timeline 存储与 `dim-agent-types` 事件契约）：

- 默认同时发现全部三个 Rust 渠道数据目录中的 `rust/dimcode.sqlite`：
  - `~/.dimcode/rust/dimcode.sqlite`（stable / beta）
  - `~/.dimcode-alpha/rust/dimcode.sqlite`（alpha，`dima`）
  - `~/.dimcode-nightly/rust/dimcode.sqlite`（nightly）
- 设置环境变量 `DIMCODE_HOME` 时，仅读取 `$DIMCODE_HOME/rust/dimcode.sqlite`，不扫描其他渠道目录。
- 始终以只读模式打开（`SQLITE_OPEN_READ_ONLY` + 5 秒 `busy_timeout` + 只读事务），兼容不同存储格式版本（如 schema v68 与 v75），不依赖可选列（如 `archived_at_ms`），默认保留归档会话。

## 解析、用量与会话树约定

- **时间线事件解码**：同时支持 `timeline_events.body` 的 `encoding: "event"`（单条事件）与 `encoding: "output"`（流式 `step/text`、`step/thinking` 增量批次），默认读取 `main` 分支（无 `main` 时回退首个分支）。
- **正文与标题清洗**：跳过仅含运行时 `blocks`（无 `user` 字段）的 `input/message`，剥离用户消息末尾的 Dim 运行时标记块（`<dim-hooks>`、`<dim-thread>` 等）与 T3 Code ACP 包装标签；自动标题若被截断在包装标签处，优先回退到清洗后的首条用户消息。
- **消息与工具归并**：按 `request_id` 组织助手消息；`step/tool-use` 与 `step/tool-call` 按 `call_id` 去重，`step/model-content` 仅在无流式输出时作为回退；`step/tool-result` 将 `structuredContent`、`effects` 与 `backgroundTask` 写入工具 `metadata`，供 Web UI 渲染命令退出码/耗时、文件 diff、`ask_user` 问答、`run_js` 代码执行和子代理详情；`providers` 表仅读取 `displayName` 用于展示，不读取凭据。
- **用量与费用**：Dim（Aimux）上报的 `promptTokens` 包含缓存读写，`completionTokens` 包含 `reasoningTokens`；适配器将 `output` 拆分为 `completionTokens - reasoningTokens` 以匹配 CodeSesh 计价口径。存在正值 USD `usage.cost` 时标记为记录费用，否则按模型价格估算。
- **会话树与删除边界**：`agent_sessions.leader_session_id` 映射为 `parent_reference`，单目标 `agent` 工具结果回填 `message.subagent_id`。当候选库均不存在时保留已有缓存；已有库读取失败时返回错误以保留缓存，仅在成功扫描且记录已移出时确认删除。因不同渠道 CLI 命令不同（`dimcode` / `dima` / `dim-nightly`），暂不提供固定恢复命令前缀。
