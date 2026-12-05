# MiniMax Code 兼容证据与边界

- **Agent 身份**：`minimax-code`（显示名 `MiniMax Code`，恢复命令 `mcode --session <sessionId>`）。
- **上游核对基线**：CLI `@minimax-ai/code@0.4.12`，提交 [`81b666a10bb1bd097633b373679dbf399278b8d3`](https://github.com/MiniMax-AI/minimax-code/commit/81b666a10bb1bd097633b373679dbf399278b8d3)（静态核对发布包路径与表结构，测试采用按协议构造的合成 SQLite 样本，不代表 Desktop 或全历史版本认证）。
- **范围边界**：仅只读已落盘 SQLite，不读旧 ledger，不触发上游迁移，不拼接 `messages.jsonl` 模型上下文或 display 副本（避免压缩上下文覆盖完整历史或消息重复），不读取上游剥离的本地媒体。

## 目录优先级与监听实测

数据根目录按优先级选择单一目录（不合并双目录防重复，显式指定不存在时不回退）：
1. 程序/测试显式 `sourceRoot`
2. `MINIMAX_DATA_DIR`
3. `MAVIS_DATA_DIR`
4. 默认候选 `~/.minimax` → `~/.minimax-code`（选择存在 `v2/sqlite/runtime-state.sqlite` 的首个目录）

- 在只读事务内快照读取后关闭连接。
- **macOS WAL 实测**：目录事件不会稳定报告持续打开的 WAL 写入，因此监听需配合轮询主库、WAL 和 journal（排除 `-shm` 防止只读副作用触发自刷新）。

## 上游表结构陷阱与语义

- **`local_runtime_sessions`（columnar v3 优先）**：必须读取 columnar 列，**不得依赖 `record_json`**（可能是旧运行时兼容占位符，会给出错误标题、归档或隐藏状态）。`agent_name` 是内部子代理名，不作为 CodeSesh Agent 身份；`extra_data_json` 的 `effectiveModel` 不倒填到历史消息。
- **过滤与树结构**：保留归档会话；隐藏根会话和内部 peek/cron/channel 不进入列表；关联子任务即使为 `hidden` 仍随父会话展示；时间窗先选根会话再带入后代，孤立子会话按自身时间选择；无消息会话不展示。
- **`local_runtime_message_rows`**：按 `(session_id, id)` 排序，`msg_id` 为稳定身份。工具状态 `Preparing`/`Prepared`/`Start` → `running`，`Finished` → `completed`，`Failed`（或结果 `isError`/显式错误）→ `error`。工具参数/结果 JSON 损坏时保留原文不丢会话；外层消息 `data_json` 或 schema 损坏必须使扫描失败并保留已有缓存。仅当单个消息唯一确定 `details.sub_session_id` / `details.session_id` 时写入 `subagent_id`。
- **`local_runtime_token_usage`（唯一用量来源）**：每行计入一次，不叠加展示消息 usage 或 context window。`cost_usd > 0` 保留为记录费用，缺失或为 0 则估算。仅当存在明确 `turn_id`、该 turn 单一模型且有普通助手消息时，将 turn 用量附着到该 turn 最后一条普通助手消息；多模型或无法关联时只留在会话汇总，不伪造消息归属。表存在但无行时视为用量未知。
- **内容指纹**：必须覆盖源行内容与 `parser_version`（不能只用 `MAX(id)`、`COUNT` 或更新时间），以捕获原地状态更新与等长修改。
