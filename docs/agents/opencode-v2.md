# OpenCode V2 兼容证据与边界

- **范围与基线**：在现有 `opencode` 身份下兼容 V2（`zcode` 保持 V1 不启用 V2）。上游核对基线为 `anomalyco/opencode` `2.0.15`（提交 `88a9688`：`session/sql.ts`、`schema/session-message.ts`、`database/v1-migration.bun.ts`、`cli/database-path.ts`）。测试使用按协议构造的合成 SQLite 样本。
- **只读约束**：仅在只读事务中读取落盘 SQLite，不启动 OpenCode 或触发上游迁移。

## 路径发现

单实例只读一个数据库（避免不同渠道副本导致会话 ID 冲突）：
1. 显式 `sourceRoot` 读取 `<sourceRoot>/opencode.db`（不受环境变量覆盖）。
2. 否则使用 `OPENCODE_DB`（相对路径基于 OpenCode 数据目录解析；显式路径不存在时不回退；`:memory:` 非可读取历史）。
3. 默认数据目录遵循 `XDG_DATA_HOME/opencode`（未设时包括 Windows 均使用 `~/.local/share/opencode`），标准库不存在时才回退 `data/opencode/opencode.db`。不枚举合并自定义渠道 `opencode-*.db`。监听同样轮询主库/WAL/journal 并排除 `-shm`。

## V1 / V2 选择与迁移防复活语义

必须通过**表结构**而非会话 `version` 字符串判断（迁移会保留旧版本字符串），且所有相关查询置于同一只读事务防跨状态撕裂：

| 数据库表与 `kv` 状态 | 行为 |
| --- | --- |
| 无 `session_v2` 且无 `session_message` | 走 V1 |
| 仅有旧开发版 `session_message`、无 `session_v2` | 不支持 schema，扫描失败并保留缓存 |
| 存在 `session_v2`，且 V1 表空或 `kv['migration.v1-v2.phase'] == 'completed'` | 仅读 V2（**禁止回退 V1**，防已删会话复活或展示过期数据） |
| 存在 `session_v2` 且迁移未完成 | 读 V2，并补充**游标之前且不在 `session_v2` 中**的 V1 会话 |

上游迁移按会话 ID **降序**逐个事务复制，并将最后复制 ID 记为 `kv` cursor：因此 `id < cursor` 且不在 `session_v2` 的属于尚未复制（从 V1 读取，无 cursor 视为全未复制）；`id >= cursor` 却不在 `session_v2` 的已在 V2 删除，绝不从 V1 复活。

## 映射、用量与同步不变量

- `directory` 是 Location 根目录，`path` 是子路径，不得把 `path` 当成执行目录。`parent_id` 映射为 `parent_reference`，**`fork_session_id` 不映射为父子关系**（fork 独立展示，不重复累计）。循环父链不得死循环。
- `idle` 为内部执行边界不展示；`synthetic`/`system`/`skill` 标为自动消息且不作标题兜底；`tool.state.streaming` → `running`；`question` 按原始问题索引读 `metadata.answers`，缺答留空不猜测；未知类型保留标签与原始可序列化内容；损坏的外层消息 JSON 或 schema 必须使扫描失败并保留缓存。
- **用量与费用**：`session_v2.tokens_*` 为唯一会话用量来源（上游 `input` 不含缓存，需与 V1 一致加回 `cache_read` 与 `cache_write`；`output` 含 reasoning）。消息费用缺失/为 0 时按该消息自身模型估算；**fork 会话复制旧消息但会话用量从 0 起算，只用 `session_v2.cost`，不得把复制历史的估算计入新会话费用**。仅当消息用量合计与会话总量一致且均有明确模型时才提供 `model_usage`。
- **空基线保护**：首次遇到无会话版本信息的空基线时强制刷新一次，成功提交后再按数据库指纹跳过无变化扫描；`sourceFingerprint` 覆盖源字段、按 `seq` 排序的消息内容与 `parser_version`。
