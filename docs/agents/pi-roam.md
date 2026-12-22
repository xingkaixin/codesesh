# Pi Roam 接入说明与兼容边界

`pi-roam` 适配器实现见 `crates/codesesh-core/src/agents/pi_roam.rs` 与 `crates/codesesh-core/src/agents/pi_roam/transcript.rs`。

## 存储结构与路径解析

依据上游 `earendil-works/pi`（`earendil-works/pi` 的 env 路径模块、roam 文件与 sessions 表结构、durable 对话存储）：

- 默认实例根目录（包含各个 `<name>` 实例，`^[a-z0-9][a-z0-9_-]{0,31}$`）：
  - macOS：`~/Library/Application Support/Pi/pis`（不读取 `XDG_*`）
  - Linux / POSIX：`${XDG_DATA_HOME:-~/.local/share}/pi/pis`（仅绝对路径 `XDG_DATA_HOME` 生效）
  - Windows：`%LOCALAPPDATA%\Pi\pis`（缺省 `%USERPROFILE%\AppData\Local\Pi\pis`）
- 环境变量 `PI_ROAM_DATA_DIR` 同时兼容直接指向单个 `--dir` 实例目录或包含多实例的 `pis/` 目录；未设置时保留开发回退目录 `data/pi-roam`。
- 每个实例由两层 WAL 模式 SQLite 组成：
  - `<instance>/server/store.sqlite`：会话索引、工作区标题、项目层级、目录、主对话 ID 与子代理名称（表 `pi.sessions.store:pi.sessions.agents`、`pi.sessions.store:pi.sessions.conversations`、`pi.sessions.store:pi.sessions.settings`、`pi.things.store:pi.things.workspaces`）。
  - `<instance>/workers/<session_id>/store.sqlite`：每个会话独立的 Durable 对话记录（表 `pi.harness.durable:conversations`、`pi.harness.durable:entries`）。
- 始终只读打开（`SQLITE_OPEN_READ_ONLY` + `busy_timeout` + 只读事务），不读取派生 FTS 索引 `server/search.sqlite`，监听与清单遍历均跳过 `plugin-sources/` 等无关目录。

## 解析与会话树约定

- **主会话与分支祖先**：主会话 `session_id` 为 worker 目录名，读取 `Agents.main` 对话并沿 `parent.conversationId` / `parent.at` 链补齐分支前祖先消息。
- **子代理独立子对话**：同一 worker 库中的子代理对话（`subagent = 1` 或 `owner_conversation_id != 0` / 有 `parent`）作为独立子会话输出，`session_id` 为 `<session_id>.<conversation_id>`，通过 `parent_reference` 挂载到主会话（嵌套子代理挂载到其非空父子代理）。
- **Fork 子代理去重**：Fork 出的子代理仅读取自身 `conversation_id` 的 entries，不重复计入主对话前缀消息与 Token/费用统计。
- **父子消息关联**：`pi__subagents__tools__{spawn,send,answer,update,stop}` 直接调用及 `codemode` 展开调用解析目标子代理，单目标助手轮次回填 `message.subagent_id`；子代理回报主对话的 `pi.harness.input`（`author.kind == "subagent"`）保留 `subagent_id`、`nickname` 并标记 `automated = true`。
- **正文清洗与用量**：`pi.harness.input` 剥离 `<sender/>`、可选 chat digest 和尾部 mention 文本展开块（保留 mention 展开中的图片块）；`pi.html-widgets.send` 解析为结构化 `widget · send` 工具卡片（剥离 `<widget-send>` XML 壳）；`pi__html_widgets__widget__*` 与 `pi__things__workspace__open` 从 `server/store.sqlite` 回填 Widget 名称、版本号与未截断 HTML（单版本上限 256 KiB）并在 Web UI 中按 HTML/状态变更结构化展示；`pi.tool-result` 存在 `data.diagnostics` 时剥离尾部渲染诊断文本块并映射 `interrupted`/`aborted`/`abandoned` 状态，同时展开 `codemode` 的 `details.calls`；`pi.compaction` 剥离 `<summary>` 包装壳；跳过无消息空会话与 `pi.system`；归档会话默认保留。Token 与费用复用 `pi` 的拆分口径（`usage.output` 已含 `usage.reasoning`，非零记录费用优先，零值或缺失按模型价估算）。
- **删除与保留边界**：已有 `server/store.sqlite` 或 worker 库打开/读取失败时报错并保留缓存；实例目录或 `workers/` 目录整体消失时保留缓存；仅当 `workers/` 目录存在且单个会话目录被移除时确认删除。暂不支持原生恢复命令。
