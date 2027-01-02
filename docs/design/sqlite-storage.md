# CodeSesh SQLite 存储与迁移

会话列表、结构化详情、搜索索引和扫描进度保存在 `~/.codesesh/codesesh.db`（Windows：`%USERPROFILE%\.codesesh\codesesh.db`），通过随二进制构建的 SQLite 以 WAL + 外键校验运行。

<!-- repo-fact:cache-schema-version:start -->
- 当前 schema：`CACHE_SCHEMA_VERSION = 44`
<!-- repo-fact:cache-schema-version:end -->

表结构、索引与具体每版迁移以 `crates/codesesh-core/src/storage/schema.sql` 与 `crates/codesesh-core/src/storage/schema.rs` 为事实源；正文混合 zstd BLOB/文本编码见 `crates/codesesh-core/src/storage/body.rs`，详情读取见 `crates/codesesh-core/src/storage/read.rs`。

## 持久化契约与检索不变量

- 会话主键为 `(source_node_id, agent_name, session_id)`（本地为 `local`），消息和文件活动通过复合外键级联清理。持久化类型 serde 形式保持兼容；schema 变更须在 `schema.rs` 写迁移并提升 `CACHE_SCHEMA_VERSION`。
- `message_fts` 与 `session_title_fts` 为无内容 FTS5 虚表，由 writer 同步维护，包含汉字逐字切分与 `code_tokens` 拆词列；搜索先用 FTS 召回候选，含汉字查询按结果顺序核对原文子串凑够即停。
- 详情消息数校验必须使用实际物化的 `session_documents.indexed_message_count`，不能用源统计 `stats.message_count`（部分 Agent 会合并多条源记录）。时间保留毫秒小数精度，不把浮点格式差异当作内容变化。
- 15 分钟用量桶（`session_usage_bucket`）对齐现行时区偏移（均为 15 分钟整数倍），Web 自然日窗口按桶归因与逐条消息一致；直接 API 传入非对齐边界误差不超过一个桶。
- 运行中服务由单一 SQLite writer 事务提交会话、消息、派生事实、FTS 与 checkpoint，再发布不可变内存快照与 SSE；HTTP 查询使用独立只读连接和读取事务。

## Schema 升级、恢复与压缩

- 打开数据库先读 `PRAGMA user_version`（兼容旧库 `cache_meta.version`）：新库直接建当前 schema；未来版本拒绝打开以防旧实现覆盖未知格式；迁移事务失败回滚。
- 不可逆大迁移（如 schema 35 及更早旧库升级，升级后不可由旧版本再打开）在升级前用 `VACUUM INTO` 创建带时间戳的备份；增量升级路径（schema 36–43 → 44）原地加列/建表，并分批可中断续做正文压缩、桶回填、FTS 重建以及一次性历史内联图片清理与 FTS 合并优化（完成后不再重复执行）。
- 缺失或旧结构 FTS 虚表通过建表与可中断分批重建恢复。
- 打开文件库时若空闲页占比 ≥ 1/4 且超过 64 MB，自动执行一次 `VACUUM`；磁盘不足等失败只报进度不阻断启动。

## 用户状态库（`state.db`）

- 书签、自定义别名与 `model_price_overrides` 存储在独立的 `~/.codesesh/state.db`（当前 schema 5，由 `crates/codesesh-core/src/state/` 管理，支持 `CODESESH_STATE_DIR` 覆盖）。
- `--clear-cache` 仅清理会话缓存，不清除用户状态；升级旧状态库前对非空用户表创建时间戳备份。模型价格覆盖保存在运行 Web 服务的实例本地，不随 Hub/Worker 协议同步。

## 数据目录迁移语义

- 默认统一存放在 `~/.codesesh/`；`CODESESH_STATE_DIR` / `CODESESH_LOG_DIR` 覆盖对应目录；`CODESESH_STATE_STORE=memory` 不迁移磁盘状态；XDG / APPDATA 环境变量仅用于定位旧默认路径。
- 发现待迁移旧数据时，CLI 列出路径并要求确认旧版本已退出（默认取消）；非交互终端不阻塞，需退出旧版本后显式传 `--migrate-data`。`--help`/`--version` 不建目录也不迁移；`--json` 提示只写 stderr。
- SQLite 通过 Backup API 复制以保留 WAL 数据，校验完整性、schema 与表内容（普通文件比对 SHA-256），正式发布并写入 `migration-v1.json` 后才删除已验证的旧文件和空目录；源文件变化或清理失败列出具体路径且不阻断已验证新数据的使用。
- 幂等边界：清理失败不重复迁移；新目标后来被删不重导旧副本；记录缺失但目标已存在时始终保留目标并补写记录，不自动合并或覆盖。`--clear-cache` 跳过旧库导入；`--no-cache` 使用临时库；`--json` 不迁移用户状态库。
