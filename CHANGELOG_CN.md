# Changelog

## [1.6.5] - 2027-01-02

本版新增只读的 **Dim**（`arcships/dim` / `dimcode`）多渠道 Rust SQLite 会话接入与 Web 端专属工具可视化，受支持 Agent 增至 22 款。（#1101）

### 功能

- 新增 **Dim**（`dim`）多渠道 Rust SQLite 发现与解析：默认同时发现 `~/.dimcode/rust/dimcode.sqlite`、`~/.dimcode-alpha/rust/dimcode.sqlite` 与 `~/.dimcode-nightly/rust/dimcode.sqlite`（支持 `DIMCODE_HOME` 指定单目录并在后台服务中透传）；严格只读兼容多版本 schema（如 v68 / v75，不依赖 `archived_at_ms` 等可选列），同时解码 `encoding: "event"` 与流式 `encoding: "output"` 时间线记录，剥离 `<dim-*>` 运行时注入块与 T3 Code ACP 包装标签（含截断自动标题），按 `request_id` 聚合推理、正文与去重工具调用，拆分 `output = completionTokens - reasoningTokens` 避免重复计费，保留正值 USD 记录费用或按模型单价估算，并关联 `leader_session_id` 与单目标 `agent` 子代理会话树。（#1101）
- 在 `apps/web` 与 `apps/www` 新增 Dim 图标，并实现 Web 端专属工具可视化策略（`tool-strategy/dim.ts`），支持 `exec`/`exec_stop`（命令、非默认工作目录、退出码、信号、耗时与后台任务 ID）、`read`/`write`/`edit`（去行号、语法高亮与基于 `structuredContent` hunks / `edits[]` 的结构化 diff）、`grep`/`glob`、`ask_user`（兼容数组/对象答案及超时/拒绝状态）、`run_js`、`agent`/`member_approval_*`、`todo_write`、`skill`、`web_search`/`web_fetch`、`branch`、`goal_update`、`recall`、`wait`、`request_resource_access`、`browser` 与 `generate_image` 等工具展示。（#1101）

### 文档

- 在 `docs/agents/dim.md`、`docs/README.md`、`docs/architecture.md`、`README.md`、`README_CN.md`、`crates/codesesh-cli/README.md` 与 `apps/www/public/{index.md,llms.txt,llms-full.txt}` 中同步补充 Dim 接入说明、多渠道存储路径、`DIMCODE_HOME` 与兼容边界。（#1101）

## [1.6.4] - 2027-01-02

本版为紧急修复版本，修复了索引包含 `data:` 与多字节 UTF-8 字符的消息时 `search_text::scrub_blobs()` 触发 UTF-8 字符边界 panic、导致 SQLite 写入线程退出及 Hub 写接口（含 Worker `/api/worker/hello`）持续返回 HTTP 503 的问题。（#1099）

### 修复

- 将 `storage/search_text.rs::scrub_blobs()` 中对 `;base64,` 的窗口查找改为在字节切片 `bytes[i + 5..bytes.len().min(i.saturating_add(70))]` 上使用 `.windows(8)` 匹配，避免直接按字节下标切片 `&str` 在 `data:` 附近出现中文、省略号等非 ASCII 字符时 panic，并补充覆盖全字节对齐偏移、末尾 `data:` 与混合 UTF-8 `data:image/png;base64,...` 的回归测试。（#1099）

## [1.6.3] - 2027-01-02

本版扩展了 Claude Code、Factory Droid、Kimi-Code、Pi 与 DSH 的多目录发现与解析准确度，覆盖增量扫描、Solid 2 界面渲染、SQLite schema v43/v44 存储与检索、CLI/MCP 与 `codesesh usage` 冷启动、流式 Zstd HTTP/SSE 传输及 Worker-Hub 上传的全链路性能优化，并在采集与写入阶段剥离内联 Base64 图片载荷、配合一次性可断点续跑的 schema v44 清理回收历史缓存空间。（#1075、#1077、#1079–#1097）

### 功能

- 扩展 Claude Code 多目录发现与用量统计：支持 `CLAUDE_CONFIG_DIRS`（兼容以 `/projects` 结尾的路径，避免拼出 `projects/projects`），显式配置 `CLAUDE_CONFIG_DIR` 或 `CLAUDE_CONFIG_DIRS` 时保持路径隔离，未配置时自动发现 `~/.claude*/projects` 同级目录、`$XDG_CONFIG_HOME/claude/projects` 与 macOS Claude Desktop `local-agent-mode-sessions`（结合 `local_<id>.json` 读取标题并忽略 `journal.jsonl`）；在缺失顶层 `cache_creation_input_tokens` 时回退累加 `ephemeral_5m_input_tokens + ephemeral_1h_input_tokens`，并按各自模型独立计价 `usage.iterations` 中的 `advisor_message`（`rust-parser-v8`）。（#1090）
- 增强 Factory Droid 支持：当 `.settings.json` 缺失或不含有效用量时，解析 Droid 1.38.0+ `agent_turn_figures`（优先 `figures.tokenUsage.byModel` 并解析自定义模型，回退顶层 `figures.tokenUsage` 且排除 `childTokenUsage`）；在 `~/.factory/sessions` 之外同步发现与监听 `~/.factory/projects`；兼容 `workingDirectory`/`working_directory`、`type: "system"` 会话头、顶层 `tool_call`/`tool_result` 记录、大小写无关角色名及显式 `isError` / 非零 `exitCode` 标记（`rust-parser-v7`）。（#1089）
- 支持 Kimi-Code 子代理会话、`forkedFrom` 父子谱系与注入消息识别：自动发现并跟踪会话目录下全部 `agents/<agent_id>/wire.jsonl` 子代理记录（以 `<session>:<agent_id>` 挂接至 `main` 并优先从 `state.json` 读取标题），将 `state.json` 中的 `forkedFrom` 解析为 `parent_reference`，把 `origin.kind == "injection"` 的用户消息标记为自动注入以避免污染兜底标题，并在 Agent 目录中启用 `sessionTree`（`rust-parser-v8`）。（#1088）

### 修复

- 遵循 Pi 1.5.0+ 的费用来源语义：当 `usage.cost.totalFromProvider` 为 `false` 时忽略本地目录估算值，使 CodeSesh 定价表、用户覆写与未匹配模型统计准确生效，同时保留提供商上报费用与旧版 Pi 记录；要求 Pi 记录首条非空行必须为 `type="session"` 会话头以直接过滤非会话扩展日志，并保持 OMP 可选首行标题记录兼容（Pi `rust-parser-v11`、oh-my-pi `rust-parser-v8`、Pi Roam `rust-parser-v7`）。（#1087）
- DSH 优先读取并校验 `parentSessionId` 再回退至 `parentSession`（去除空白与自引用），按 `(version, !compressed, mtime)` 选择日志以确保同代明文稳定优先于 `.zstd`（`rust-parser-v7`）。（#1086）

### 性能

- **增量扫描、Worker 回填与 SQLite Agent**：跨页回填保持 baseline-only 模式以彻底消除冷会话重复解析，在 `read_dirty()` 中启用 `targeted_items()`，升级到分页扫描时复用 `read_live()` 盘点结果，并在瞬时扫描出错时保留预热的 `AgentScanner` 状态；Worker 实时增量改为按主键点查 `WorkerStore::load_sessions_by_ids()` 并跳过无变化 `worker_sessions` 写入；为 Pi 和 Grok 补齐定向增量发现，将 Antigravity 父子指纹收窄至存在工作区依赖的子孙会话；以 B-tree 范围查询替代 Cursor `LIKE` 全表扫描，对 DeepChat 图片指纹做 SHA-256 摘要，通过 `dbstat` 页探测快速跳过无关 OpenCode/DeepChat WAL 写入，并消除 Codex `exec` 的 `O(N^2)` 扫描与 `smart_tags` 中的大块 Base64 扫描。（#1092）
- **Solid 2 前端渲染、内存上限与首屏加载**：为会话内查找增加短路判断并将 Prism 高亮由内联样式切换为 CSS 类；将 `ExpandedItemsRegistry` 展开状态收窄至按条目的细粒度信号；缓存 `Intl` 日期与数字格式化器并分批执行 `ScrollArea` 读写以消除布局抖动；在 `@codesesh/contract` 为 `applySessionWindowChanges` 增加增量快路径并减少 SSE 冗余树/索引重建与费用过滤扫描；会话详情追加改为增量更新视图模型、高度索引、目录与文件变更，按画布像素分桶绘制时间轴缩略图，并为非活跃会话详情缓存加上 48 MiB 估算内存上限；移除 `SmartMiddleText` 同步 `Range` 重排，按需懒加载 WAV 音效块，解除详情直达链接的串行请求瀑布，并记忆化 `solid-query` 属性读取。（#1093）
- **SQLite schema v43 存储、FTS/CJK 检索、会话内查找与详情流式输出**：新增 `idx_sessions_pricing_state`、局部索引 `idx_sessions_agent_activity_order`、`idx_file_activity_non_ascii_latest` 与 `WITHOUT ROWID` 的 `session_unreconciled_model_usage` 表，将 `session_file_activity_path_au` 触发器收窄为 `AFTER UPDATE OF path`，移除冗余索引，将只读连接 `cache_size` 提升至 `-32768` 并启用 `temp_store=MEMORY`，将 `invalidate_other_generation` 提至批外；详情接口在流式发送前释放信号量许可避免慢客户端引发 HTTP 503 饥饿，使用 SWAR 顶层图片检测替代子串误判，并以零克隆方式流式输出未分页 `/api/sessions`；优化 `file_activity` 三元组探测与短 CJK 路径检索、`cjk.rs` 折叠直扫与窄集 `AND` 查询、FTS 写入阶段剥离 Base64/Hex 并限制单条 128 KiB 索引长度、`session_find` 的 UTF-16 转义预过滤与 `parts_json` 长度门控，以及 `show --no-tools` 基于 `has_tools`/`has_non_tool_parts` 的无解压跳过。（#1094）
- **启动速度、定价缓存、CLI/MCP 冷启动与 `codesesh usage`**：流式反序列化 `models-dev-pricing.json` 避免构造大型 DOM，并持久化代际与校验和元数据使未变更的官方定价目录启动免完整解码；以 `INDEXED BY idx_sessions_heads` 覆盖 `json_index` 会话头与身份查询；独立 CLI 与 MCP 命令优先以只读方式打开 `QueryCache`，无变更时不再打开可写库或解码定价目录；`codesesh usage` 按时间窗与过滤条件直接查询所需会话层级与用量桶；单次 CLI 命令跳过 macOS `MallocSpaceEfficient=1` 自重启与多线程 Tokio 初始化，服务启动避免重复开关 SQLite。（#1095、#1097）
- **HTTP 压缩、SSE 抗堆积、Hub 读路径与 Worker 打包**：复用 1 级 Zstd 压缩器池、将 `>=128 KiB` 压缩移入 `spawn_blocking` 并为分块与 `>8 MiB` 响应启用流式 Zstd；在 `sessions-updated` 中携带 `revision`、将 `projectionRelatedSessionHeads` 收窄至层级关联会话，并在滞后时把堆积 SSE 缓冲折叠为单帧 `connected` 重同步信号而非断开慢连接；将 `GET /api/nodes` 移至只读连接并支持弱 ETag/304，为 `/api/dashboard` 补齐无锁缓存快路径，隐藏标签页时暂停节点轮询；引入自适应 `BatchSizer` 打包与队列清空后立即 `hello` 心跳，Hub 上传先鉴权与拿许可再解压、改用流式 `Visitor` 解析载荷、将校验/解压/解析预处理下沉至 `spawn_blocking`，并以事务级 `ChunkLedger` 消除 `O(chunks^2)` 分片查询。（#1096）
- **采集期剥离内联 Base64 图片与一次性 schema v44 清理**：在契约中新增 `WireImageOmittedPart` 并在采集与本地/Hub 写入阶段剥离各 Agent 数 MB 的内联 Base64 图片载荷（保留 `https://`/`file://` 远端或文件链接、`mime_type` 与正文内 `<1024` 字符的微小 data URI），同时避免 DeepChat 与 DSH 不必要的图片磁盘读取与 Base64 编码；升级至 schema v44 时执行一次性、可中断可续跑的清理任务（`inline_images_cleanup_v1`），回收历史内联 Base64 图片与废弃 `tool_metadata_json`（保留 `has_tools`），执行一次 `message_fts` 优化与 `VACUUM` 物理收缩。（#1097）

### 构建

- 在不删减检查的前提下提速 CI 与 Vitest：为无 mock 的 Web 单测启用共享 worker 并保持隔离集合独立运行，在 `CODESESH_SKIP_WEB_ASSETS=1` 下避免 `build.rs` 反复重跑，统一工作区 `tokio/process` 特性，CI E2E 复用预装 Chrome 并通过 `CODESESH_E2E_TARGET` 拆分 `web`/`www` 流程，Linux/macOS Rust CI 缓存切回 `Swatinem/rust-cache`，临时 CI 发布构建使用 `opt-level=0`，收窄路径过滤并移除 `mise.toml` 中的项目级 `mbx` 配置。（#1083、#1091）
- 更新 Rust、npm 与 GitHub Actions 依赖：升级 `zstd` 至 0.14.6、`tokio` 至 1.55.1、`uuid` 至 1.30.0、`async-compression` 至 0.4.56、`flate2` 至 1.2.0、`astro` 至 7.5.3、`@hugeicons/core-free-icons` 至 4.5.2、`vite` 至 8.4.6、`@fontsource/ibm-plex-mono` 至 6.0.1、`@fontsource-variable/montserrat` 至 6.0.1、`diff` 至 10.0.1、`oxlint` 与 `@oxlint/plugins` 至 1.100.0、`oxfmt` 至 0.85.0、`turbo` 至 2.11.18、`@astrojs/markdown-satteri` 至 0.5.1、`typescript-eslint` 至 8.79.0 与 `softprops/action-gh-release` 至 v3.1.1。（#1075、#1077、#1079–#1081、#1084、#1085）

### 文档

- 在 `README.md`、`README_CN.md`、`crates/codesesh-cli/README.md`、`docs/agents/antigravity-cli.md` 以及中、英、日三语 Antigravity 指南中明确说明云端会话限制（云端会话仅在 `backend/cloudproxy` 内存中运行且不落盘到本地 SQLite，只读本地扫描不会导入）。（#1082）
- 在 `README.md`、`README_CN.md` 与 `crates/codesesh-cli/README.md` 中将 Factory Droid 存储目录说明同步更新为包含 `~/.factory/projects`。

### 兼容性

- `cache.db` 支持从 schema `36..=43` 原地升级至 schema `44`：先无重建安装 schema v43 列与索引，随后执行一次性可断点续跑的清理任务（`inline_images_cleanup_v1`），剥离历史内联 Base64 图片、清空旧 `tool_metadata_json`、优化 `message_fts` 并执行一次 `VACUUM`；若中途退出，重启后会从已保存游标无缝续跑且不丢数据，完成后后续启动不再重复执行。（#1094、#1097）
- 已缓存的 Claude Code（`rust-parser-v8`）、Droid（`rust-parser-v7`）、Kimi-Code（`rust-parser-v8`）、Pi（`rust-parser-v11`）、oh-my-pi（`rust-parser-v8`）、Pi Roam（`rust-parser-v7`）与 DSH（`rust-parser-v7`）会话将在刷新时自动重新解析以应用新版解析器。（#1086–#1090）
- Hub v1.6.3 保持向后兼容旧版 Worker，并在接收旧版 Worker 上传时主动剥离内联 Base64 图片载荷，同时保留远端图片链接。（#1097）

## [1.6.2] - 2026-12-30

本版重构了 Hub/Worker 配对体验（新增内联拓扑图、默认遮罩一次性令牌、刷新旧令牌自动撤销、失效配对文件清理与已撤销空节点移除），完成 Web 应用从 React 到 Solid 2 的完整迁移，修复瞬时空白来源误报“来源缺失”告警的问题并保持 Worker 留存跟踪，同时在产品站新增 Antigravity、Pi、Factory Droid 与 Kimi CLI 三语指南、分语言/分指南 OG 预览图、移动端首屏加载优化及静态 `301` 重定向。（#1069–#1073）

### 功能

- 重构 Worker 配对弹窗（`NodePairing` / `PairingTopology`）：将连接方式与运行模式下拉框替换为全宽分段切换栏（`SegmentedControl`），为「本机」「局域网 / 私网」与「公网 HTTPS」提供内联网络拓扑图，取消编辑 Hub 地址时的人为范围锁定（留空时以高亮占位符继续展示命令），默认遮罩一次性配对令牌（支持行内显隐、遮罩状态下直接复制完整令牌与手动刷新），并在 `POST /api/nodes/pairing-token` 中支持可选的 `replaceToken` 字段，在刷新时原子撤销前一个未消费的普通配对令牌。（#1073）
- 支持移除已撤销且无归档历史的远端空 Worker 节点：新增 `Cache::remove_worker` 与 `DELETE /api/nodes/{node}`（活跃节点、`local` 与保留历史的已撤销节点均受 `409 Conflict` 保护）；在 Web 端「来源节点」中将已撤销节点独立分组展示并提供二次确认的「移除节点」操作，同时在 `SourceFilter` 中隐藏无会话的已撤销节点，并在配对弹窗与 `docs/guides/hub-worker.md` 中明确局域网与 Tailscale 私网 HTTP 配对说明。（#1069）

### 修复

- 在 `codesesh worker stop`、无令牌 `codesesh worker start` 以及前台/后台 Worker 配对成功后清理遗留的 `~/.codesesh/services/worker.pairing` 文件（`codesesh worker restart` 仍保留待消费令牌直到绑定完成），避免此前失败的后台启动残留未消费令牌导致后续静默创建重复节点。（#1069）
- 修复瞬时空白来源在零留存会话消失时误报 `Missing` 告警的问题：在单机运行时与 Worker 扫描状态中直接采用扫描器的留存会话结果，并在 Worker 模式中将 `WorkerStore` 已上传留存会话与活跃扫描基线分开跟踪，确保删除最后一个已采集会话文件后在 `reset()` 前后均立即报告 `Missing`，来源恢复后回归 `Available`。（#1072）

### 重构

- 完成 `apps/web` 从 React 到 Solid 2（`solid-js`、`@solidjs/web`、`@solidjs/router`、`@solidjs/vite-plugin`）的全面迁移并移除所有 React 生态依赖：基于 `@tanstack/query-core` 实现 `solid-query.tsx` 适配层，提供自维护 `Dialog` 原语、直接 SVG 图标渲染、HAST-to-Solid `MarkdownContent` 与 `refractor` 代码高亮（`PrismHighlighter`）；在 Solid `render()` 前清理预水合 `#root` 启动壳层，缓存 `SessionDetail` 会话切片以避免分页加载重建视图模型，并刷新 `useTranscriptScroll` 的钳位滚动锚点。（#1070）

### 文档与产品站

- 在产品站新增 **Antigravity**、**Pi**、**Factory Droid** 与 **Kimi CLI** 的英/中/日三语指南（含 `GuidePreview`、页脚与总览互链、`index.md`、`llms.txt` 与 `llms-full.txt`，站点地图从 51 页扩展至 63 页）；深化 **OpenCode** 与 **Codex** 指南，将 `/guides/session-history/` 收敛为跨 Agent 路径总览，为 `/guides/usage-and-costs/` 补充 `codesesh usage`、Agent 遥测与成本对比表及 `FAQPage` 结构化数据，并在 `README.md` 与 `README_CN.md` 补充指南直达链接。（#1071）
- 优化移动端落地页首屏加载：在窄视口（`<= 760px`）跳过桌面 WebGL 与遮罩资源直接渲染静态图；将 `GuidePreview` 提前至速查块下方，在页脚保留多语言路由，通过 `assets/_redirects` 为 Cloudflare Workers Static Assets 生成静态 `301` 尾部斜杠重定向，并新增 `scripts/www-og.mjs` 与 28 张优化后的英/中/日 OG 预览卡片（同步 `/og-image.png` 至 21 款 Agent）。（#1071）
- 在 `README.md`、`README_CN.md`、`apps/www/public/llms-full.txt` 与 `docs/engineering/performance.md` 中将 Web UI 技术栈说明由 React 更新为 Solid。（#1070）

## [1.6.1] - 2026-12-26

本版新增 Pi Roam 会话接入与 Widget 可视化（受支持 Agent 增至 21 款），从 SQLite 查询与检索、CLI/MCP 增量发现、文件监听启动、Zstd 压缩批量 Worker-Hub 同步、HTTP ETag/深链分页到 Web 界面查找与滚动全链路大幅提速；同时带来克制的数值过渡动效、带搜索命中标记的自定义悬浮滚动条和纸张/回形针触感音效，将远程定价目录解析移出 Tokio 工作线程，并精简产品站资源体积、新增 Claude Code 回放与成本指南。（#1053–#1057、#1059–#1067）

### 功能

- 新增 Pi Roam（`pi-roam`）SQLite 发现、解析与 Web 界面可视化：在 macOS、Linux、Windows 上只读解析多实例 `server/store.sqlite` 与单会话 `workers/<id>/store.sqlite` WAL 数据库（支持 `PI_ROAM_DATA_DIR`），关联子代理会话且不重复计入 Fork 前缀，解析结构化 `widget · send` 事件、从服务端目录补全 Widget 名称与 HTML、保留 mention 图片块并在 macOS 轮询 `.sqlite` WAL 变化；Web 端新增 Pi Roam 图标、HTML/Chord Delta Widget 卡片与可读插件工具标签。（#1053）
- 为 Web 端 KPI 指标、微计数以及产品站 `ProductShowcase` 新增克制的数值过渡动效（`AnimatedNumber`），并引入自定义悬浮滚动条（`ScrollArea`）、吸底横向滚动条（`StickyHorizontalScroll`）与带搜索命中刻度、标记和气泡预览的会话滚动轨道叠加层（`SessionScrollTrackOverlay`）。（#1054）
- 在 `@codesesh/sound` 与 Web 端中为小票走纸和收藏添加/取消升级专属纸张与回形针采样音效（`receipt-feed.wav`、`bookmark-add.wav`、`bookmark-remove.wav`）。（#1061）

### 修复

- 异步拉取 `models.dev` 远程定价目录原始字节，并在获取定价写锁前通过 `tokio::task::spawn_blocking` 解析数 MB 的 JSON，避免后台刷新阻塞 Tokio 工作线程；同时在 `hub_worker` 与 `pricing_overrides` CLI 集成测试中预置本地定价缓存（并配置 `no_proxy` 与 15 秒回环超时），避免 Windows CI 超时。（#1066）
- 增强 Worker 上传抗断连能力（可在请求体传输中途断开后安全恢复并替代固定超时）、修正 Windows 下 Pi Roam 定向路径归一化、补齐非 Unix 平台 MCP `DbIdentity` 创建时间戳，并在虚拟列表 `MessageList` 捕获阅读锚点前缓冲行高更新以消除滚动跳动。（#1053、#1063、#1064、#1065）

### 性能

- **SQLite 查询、搜索与 CLI 分页**：为 `session_file_activity` 详情查询强制主键查找，原地升级 `idx_message_tools_filter`（补充 `source_node_id`）与 `idx_file_activity_kind`（`latest_time DESC, count DESC, path`）；在 `EXISTS` 前先探测稀疏/空工具，以小会话主键查找、三元组 FTS 快速路径和有序索引遍历替换 `search_files` 双重连接；按选择性重排多词 FTS `AND` 分组，`/api/search` 不再整份克隆会话快照，详情接口在流式发送前释放并发许可；以纯汉字 FTS 收窄与有界并行扫描加速会话内查找，并将 `codesesh show` 的角色/偏移/条数窗口下推至 SQL（`load_session_window`）。（#1062）
- **Worker-Hub 同步与存储**：对会话快照启用 Zstd 压缩并协商 Worker 到 Hub 的 Zstd 压缩批量上传（单批最多 128 条，Hub 侧有界解压），在入队前拦截超限快照；新增 `worker_outbox_meta` 与 `worker_queue_stats` 实现 `O(1)` 队列统计，非 DSH Agent 跳过内联附件引用提取；Hub 快照改为增量更新并保留数据版本号，且在已计价追加写入时增量更新费用事实表。（#1063）
- **增量发现、文件监听、MCP 与定价刷新**：为 `Cache::reprice` 增加全局与按 Agent 的 `repriced_generation` 守卫和 256 会话批处理；CLI/MCP 增量 `json_scan` 跟踪分 Agent 数据库戳并复用 Web/Hub 的 `source_fingerprints` 与 `database_stamp`，仅重解析变更来源；`codesesh mcp` 在连续工具调用间复用只读 `QueryCache` 与 `Pricing`；将 macOS 首次监听 `metadata_snapshot` 移入后台任务、限制 Cursor `workspaceStorage`（深度 2）与 Gemini `tmp` `chats/`（深度 4）遍历、按受影响根目录局部重置监听并在实时刷新后释放 `SessionHead` 内存；移除定价刷新后多余的 `runtime.refresh_all()` 重扫风暴，并以流式方式检查 `PricingManager::needs_refresh`。（#1064）
- **HTTP 与 Web 端大规模交互**：为分页 `/api/projects` 发出 ETag 并在获取 SQLite 读槽前按 `analytics_revision` 校验 `If-None-Match` 与目录缓存；支持无界 `days=0` 时间窗、按范围投影会话列表与 `messageTarget` 定向深链窗口加载（保持 `x-codesesh-message-offset` 与游标一致）；通过 `useDeferredValue`、高亮正则缓存、单遍原始文本扫描、折叠工具 JSON 懒格式化与独立展开状态订阅提升会话内查找响应速度；消除 `ScrollArea`、`SessionScrollTrackOverlay`、`StickyHorizontalScroll` 与 `MessageList` 的滚动抖动和 DOM 冗余；跟踪 SSE 快照版本跳过无变化重连全量同步并限制后台标签页增量累积。（#1065）
- **产品站性能**：压缩 `og-image.png`（`775 KB` -> `92 KB`），并改用外部样式表（`inlineStylesheets: "auto"`）与共享 `/icons.svg` 图标雪碧图缩减 HTML 体积。（#1067）

### 构建

- 更新 Rust、npm 与 GitHub Actions 依赖：升级 `icu_locale` 至 2.4.1、`libc` 至 0.2.192、`@base-ui/react` 至 1.10.0、`@tanstack/react-query` 至 5.108.9、`react-router-dom` 至 7.18.8、`astro` 至 7.5.2、`vite` 至 8.4.4、`playwright` 至 1.66.1、`turbo` 至 2.11.17、`softprops/action-gh-release` 至 v3.1.0 与 `jdx/mr-boxington-action` 至 v1.10.2。（#1055、#1056、#1057、#1059、#1060）

### 文档

- 在产品站新增英/中/日三语 **Claude Code 会话回放** 与 **Claude Code Token 与成本** 指南，并在页脚、关联指南、`index.md`、`llms.txt` 与 `llms-full.txt` 中完成互链。（#1067）
- 在 `docs/agents/pi-roam.md`、`README.md`、`README_CN.md`、`crates/codesesh-cli/README.md`、`docs/architecture.md` 与产品站补充 Pi Roam 接入说明和兼容边界。（#1053）

### 兼容性

- `cache.db` 保持 schema 42，启动时原地重建 `idx_message_tools_filter` 与 `idx_file_activity_kind` 索引，无需重建数据表或重新扫描历史。（#1062）
- `worker.db` 从 schema 3 原地升级至 schema 4，自动将已有待发队列迁入 `worker_outbox_meta` 与 `worker_queue_stats`，实现 `O(1)` 队列状态查询。（#1063）
- Hub v1.6.1 保持向后兼容旧版 Worker（>= 1.1.1）；v1.6.1 Worker 会入队 Zstd 压缩快照载荷（`compression: "zstd"`），需配合 v1.6.1 及以上版本 Hub 使用（建议先升级 Hub 再升级 Worker）。（#1063）

## [1.6.0] - 2026-12-21

本版新增 `codesesh usage` CLI 用量报表命令，全面补强 Codex、Antigravity、Grok、Pi、OpenCode V2、DeepChat 与 Claude Code 七款 Agent 的历史解析，从扫描解析、FTS/CJK 搜索、模型统计到 Hub 增量提交与 HTTP 状态读取全链路提速，加固 Zstd 解压与 Hub 上传配额边界，并为 Web 界面与产品站带来更清爽的布局、微动效图标、轻量 Web Audio 触感音效及 WCAG 2.2 无障碍升级。（#1005–#1027、#1029–#1030、#1032–#1039、#1042、#1044–#1048）

### 功能

- 新增 `codesesh usage` CLI 子命令（支持 `daily`、`weekly`、`monthly` 与 `session` 四种视图），输出对齐的终端表格或 `--json` 数据，支持 `--breakdown` 分模型明细、`--timezone`、`--agent`、`--cwd`、`--limit` 与 `--days`/`--from`/`--to` 时间过滤，底层复用 `codesesh-core` 统计逻辑，与 Web Dashboard 口径一致。（#1046）
- 增强 Codex 解析：将 `event_msg.item_completed` 工具事件（`CommandExecution`、`FileChange`、`McpToolCall`、`ImageView`、`Extension`、`SubAgentActivity` 与 `CollabAgentToolCall`）与 V8 `exec` 占位、后台 PTY PID 池及异步 `cell_id`/`wait` 作用域原地对齐，并提取明文多 Agent 同级消息而不重复计入父会话 Token/费用（`rust-parser-v12`）。（#1010）
- 增强 Antigravity 解析：提取规划推理（step 15）、自动通知（step 101）与 API 错误提示（step 17），将 `pending`（1）映射为 `running`、`canceled`（6）映射为 `error`，拦截 Go 零值摘要时间，并在 Agent 目录与文档中标记支持推理展示（`rust-parser-v14` -> `rust-parser-v15`）。（#1006）
- 为 Web 应用与产品站新增零资源依赖的 Web Audio 交互音效系统（`@codesesh/sound`），默认开启，在偏好设置与产品站顶栏提供持久化开关，并自动遵循 `prefers-reduced-motion`。（#1036、#1039）
- 优化 Web 界面与产品站的交互细节和视觉层级：抽屉头部吸顶并带滚动分隔线、自动避让视口边界的 `PopupMenu` 与 `SessionTreeSidebar`、区分用户 Toast 与系统提示、`Popconfirm` 轻量确认、分层 `EmptyState` 与可折叠错误详情；精简定价、节点、搜索与会话详情面板的嵌套边框，在空状态、搜索快捷贴纸与产品站区块加入微动效图标，并移除多余的每日 Token 缓存筛选项。（#1011、#1012、#1019、#1020）

### 无障碍

- 在 Web 偏好设置与快捷键帮助弹窗（`ShortcutHelpDialog`）中新增持久化的**单键快捷键**开关（开启/关闭），满足 WCAG 2.2 SC 2.1.4 字符键快捷键要求。（#1044）
- 抽离基于 Base UI 的共享 `MobileDockTray` 对话框组件（`modal="trap-focus"`）统一包裹五个移动端底部托盘（项目、快捷导航、收藏、筛选、文件），避免托盘重叠并满足 WCAG 2.2 焦点顺序与 ARIA 命名要求。（#1048）
- 更新 `apps/web` 与 `apps/www` 的浅色模式共享 CSS Token 以满足 WCAG 2.2 AA（>= 4.5:1）对比度，引入高对比 `--focus-ring` 与通用焦点样式工具（含 `TriStateCheckbox`），并使侧边栏、页脚与产品站导览标签的可访问名称与可见文本一致。（#1030、#1033、#1035、#1047）

### 修复

- OpenCode V2 支持读取 `session_part` 表（兼容回退至旧库的 `session_message.data.content`）并纳入 V2 指纹，跳过 `model-switched` 记录以避免将原始 JSON 渲染为助手消息，同时过滤仅来自 `api/t3-code` 的系统指令提示（`rust-parser-v9`）。（#1005、#1009）
- 修复 Pi 活跃分支 `context_edit` 删除与内容替换，将 `usage.reasoning` 从输出 Token 中拆分避免重复计费，将用户与工具结果中的图片保留为 `MessagePart::Image`，把 `codemode` 嵌套调用展开为结构化工具记录，保留未裁剪错误正文并跳过零用量计价（`rust-parser-v10`）。（#1007）
- Grok 在全量与增量扫描中从父会话 `subagent_spawned` 事件反向关联子会话（含父会话删除后重解析），归一化 `x_search` / `web_search` 工具名与标题，按回退后存活记录计算会话摘要统计，忽略无 `summary.json` 的孤立 `updates.jsonl`，并在缺失毫秒时间戳时回退微秒时间戳（`rust-parser-v13`）。（#1008）
- 在 Antigravity、Grok、Claude Code 与 OpenCode V2 中统一剥离 T3 Code 提示词包装标签（`<t3_code_instructions>`、`<runtime_info>`、`<user_request>`）；Claude Code 跳过 `<synthetic>` 与全零用量的误报计价（`rust-parser-v7`）；DeepChat 安全解析 `imgcache://` 本地图片并纳入文件监听/指纹，同时通过 `live_delegations` 关联子 Agent 会话（`rust-parser-v7`）。（#1009）

### 性能

- 在 `session_usage_bucket` 上新增部分覆盖索引 `idx_session_usage_bucket_model`，以定向模型查询和按需根会话汇总替代全表扫描，显著加速 `model:` 搜索与总览模型下钻；窄范围 SQLite 统计查询改为分块 `VALUES` 批处理。（#1023、#1045）
- 消除 `search/cjk.rs` 中重复的全量历史 FTS5 扫描，新增高频前缀自适应直接扫描路径与窄时间窗口 rowid 边界，并为会话内查找启用 UTF-8 / CJK 字节预过滤。（#1013）
- 将 Codex 与 Claude Code 解析改为单遍强类型反序列化并快速跳过内部记录，通过有界工作池并行化多文件批扫描与扫描后投影，并减少智能标签和文件活动统计热路径的内存分配。（#1014）
- 为 Hub `SnapshotCommit` 新增 `O(Δ)` 增量提交路径（`Cache::write_delta_session` 与 `reprice_delta_tail`），零 DOM 流式写出 JSON 与游标链哈希，并将 Worker 上传的鉴权、认领与写入合并为单次 SQLite 写入线程往返并配合有界并发许可。（#1015）
- 将 HTTP 层同步 SQLite `StateStore` 读取迁移至 `tokio::task::spawn_blocking`，并稳定 Web 侧边栏回调与 memo 依赖以减少无效重渲染。（#1021、#1034）

### 安全

- 在 DSH 与 Codex 解析器中强制使用有界流式 Zstd 解压（单帧上限 `64 MiB`、单会话上限 `256 MiB`）与单行 JSONL 字节上限，防范解压炸弹耗尽内存。（#1029）
- 在 Hub 接收路径中为快照分片存储和提交分配加入明确的单分片（解码后 `256 KiB`）、单次传输与单节点配额上限。（#1032）

### 重构

- 将 Rust Agent 公共逻辑收敛至 `agents/parallel.rs`、`agents/jsonl.rs` 与 `agents/message_text.rs`；统一使用 `getSessionReferenceKey` 作为会话键；将 `SearchControls` 迁移至 React 19 `ref` prop；清理已无引用的契约、Rust 与 Web UI 代码。（#1022、#1024–#1027、#1037、#1038、#1042）

### 构建

- 更新 Rust、pnpm、npm 与 GitHub Actions 依赖：升级 `rusqlite` 至 0.44.0、`walkdir` 至 3.1、`pnpm` 至 12.29.0、`astro` 至 7.5.1、`vite` 至 8.4.3、`@tanstack/react-query` 至 5.108.7、`@hugeicons/core-free-icons` 至 4.5.0、`oxlint` 至 1.98.0、`oxfmt` 至 0.83.0、`playwright` 至 1.66.0、`eslint` 至 10.17.0、`typescript-eslint` 至 8.76.0、`jdx/mr-boxington-action` 至 v1.10.1 与 `softprops/action-gh-release` 至 v3.0.6。（#1016）
- 精简 CI 中 macOS runner，仅保留平台相关 Rust 检查，Release 工作流继续负责全部四个原生目标的完整构建、安装验收与校验。（#1017）

### 文档

- 优化产品站英/中/日三语指南的 SEO 元数据，收敛 `session-history` 总览页以减少关键词同类竞争，并在单 Agent 指南顶部补充紧凑速查块与转化埋点。（#1018）
- 在 `README.md`、`README_CN.md`、`crates/codesesh-cli/README.md`、`docs/architecture.md` 与 `docs/product.md` 中同步 `codesesh usage` 用法说明。（#1046）

### 兼容性

- `cache.db` 保持 schema 42，启动时原地创建 `idx_session_usage_bucket_model` 索引，无需重建数据表或重新扫描历史。（#1045）
- 已缓存的 Antigravity（`rust-parser-v15`）、Grok（`rust-parser-v13`）、Codex（`rust-parser-v12`）、Pi（`rust-parser-v10`）、OpenCode（`rust-parser-v9`）、Claude Code（`rust-parser-v7`）与 DeepChat（`rust-parser-v7`）会话将在刷新时自动重新解析以应用新版解析器。（#1005–#1010）

## [1.5.5] - 2026-12-11

本版新增只读 CLI 查询命令（`codesesh search`、`codesesh show`）与本地 stdio MCP 服务（`codesesh mcp`），将 Web 界面全局搜索升级为悬浮即时命令面板，在首页总览补充「最近会话」与「工作类型」分布卡片，将会话详情顶部统计压缩为紧凑信息条并全面优化文本溢出体验；同时限制了 SQLite WAL 文件残留体积、补齐 Hub/Worker 状态 `--json` 输出，并减少了项目识别阶段多余的 `git` 子进程调用。（#983、#985–#992、#994–#1003）

### 功能

- 新增本地只读 CLI 查询子命令（`codesesh search`、`codesesh show`）与本地 stdio MCP 服务（`codesesh mcp`，提供 `search_sessions`、`get_session`、`list_projects` 与 `file_history` 工具）；以只读方式读取本地缓存与 `state.db` 定价覆盖，空闲单机环境下支持安全增量刷新，同时不触碰 Hub/Worker 数据目录与 Agent 原始历史。（#1001）
- 将 `⌘K` / `Ctrl+K` 与侧边栏搜索入口升级为悬浮即时命令面板（`CommandPalette`），支持防抖实时 `/api/search`、空输入展示最近会话/收藏/快捷导航、异步刷新保持键盘选中项、桌面端实时预览面板，以及一键进入完整搜索页。（#1000）
- 在 `DashboardAggregate` 中新增 `smartTagDistribution`（`DashboardSmartTagStat`），在全局总览页新增「最近会话」与支持点击下钻搜索的「工作类型」分布面板，并将 `SidebarFooter` 与 `MobileUtilityMenu` 中的定价入口拆分为独立按钮。（#1002）
- 将会话详情页顶部 4 张统计卡片与 Markdown 复制/下载栏合并为紧凑 Meta Ribbon 信息条，对齐加载骨架屏，并为触屏设备补充点击展开/收起的指标说明提示（`openOnPress`）。（#999）
- 优化 Web 界面各处的文本与组件溢出处理：新增中间省略路径与模型 ID 的 `SmartMiddleText`、仅在溢出时显示的条件提示 `OverflowTooltip` / `OverflowTooltipGroup`、带边缘渐隐与滚动箭头的 `ScrollFadeStrip` 标签条、可折叠中间层级的面包屑（`···`）、紧凑 KPI 数值悬停提示以及项目多 Agent 的 `+N` 弹层。（#987）

### 修复

- 为 `codesesh hub status --json` 与 `codesesh worker status --json` 补齐合法的机器可读 JSON 输出（即使服务管理器探测失败也完整输出 `not-responding` JSON 状态），并拒绝 `--json` 与非 `status` 子命令或 `--watch` 的无效组合。（#998）
- 为所有可写 SQLite WAL 连接（`codesesh.db`、`worker.db`、`state.db` 与内存索引连接）设置 `PRAGMA journal_size_limit = 8388608`（8 MiB），并保留退出时的被动 checkpoint，使检查点后超大的 `-wal` 文件及时截断而不阻塞活跃读连接。（#997）

### 性能

- 避免项目身份探测时多余的 `git` 子进程派生：当 `.git/config` 解析正常但无 `remote.origin.url`，或启用了 `extensions.worktreeConfig` 但不存在 `config.worktree` 时不再回退调用 `git`，并按 `.git` 祖先根目录缓存探测结果。（#996）

### 构建

- 更新 Rust、npm 与 GitHub Actions 依赖：随 `rustls` 0.23.48 将 `codesesh-cli` 的加密后端从弃用的 `ring` 切换至 `aws_lc_rs`，升级 `icu_collator` 至 2.4.1、`sha2` 至 0.11.3、`windows-sys` 至 0.101.0、`@tanstack/react-query` 至 5.108.6、`tailwind-merge` 至 3.7.3、`astro` 至 7.4.14、`vite` 至 8.4.1，以及工作区开发与 CI 工具链（`oxlint`、`oxfmt`、`playwright`、`turbo`、`prettier`、`mbx`、`actions/setup-node`、`softprops/action-gh-release`）。（#983、#988–#992、#994、#995）

### 文档

- 同步 `README.md`、`README_CN.md`、`crates/codesesh-cli/README.md`、`docs/architecture.md` 与 `docs/product.md`，补齐命令面板、总览工作类型与最近会话、CLI `search`/`show` 查询以及 `codesesh mcp` 服务说明。（#1003）
- 完善产品站指南内链轮转（`GuideLayout.astro`、`Footer.astro`、`llms.txt`、`llms-full.txt`、`index.md`），优化中英日三语 Claude Code、Codex、Cursor 与 OpenCode 指南的 SEO 元数据与归档路径说明。（#986）
- 精简与审计 Agent 和工程文档，并在 CI 中加入文档索引与生成契约的自动校验。（#985）

## [1.5.4] - 2026-12-04

本版为 Web 界面带来移动端适配与可安装的 PWA 外壳，新增多地址 `--host` 绑定、Tailscale 远程访问支持与显式 `--no-auth` 开关，大幅降低后端查询延迟、网络传输体积与前端打包大小，并消除了控制台与产品站的布局偏移问题。（#972–#981）

### 功能

- `--host` 支持传入逗号分隔的多个绑定地址或主机名（保留 IPv6 作用域 ID 并在同一端口去重监听），同时在 Worker HTTP Hub 地址校验中放行 RFC 6598 共享地址段（`100.64.0.0/10`）以适配 Tailscale 网络。（#972）
- 新增显式 `--no-auth` 参数（与 `--auth` 互斥），支持在 Tailscale 等可信私网或前置鉴权反向代理后关闭浏览器与 API 的 `access_token` 校验；与 `--remote-access` 组合使用时向 stderr 输出警告，同时保持跨域校验、`--trust-proxy` HTTPS 约束、Worker 凭证以及已有 `services/hub.json` 配置兼容。（#974）
- 针对 `< 1025px` 移动端视口适配单机与 Hub 模式 Web 界面：新增 PWA 外壳（`manifest.webmanifest`、应用图标、动态 `theme-color` 与安全区触控基线）、随滚动折叠为胶囊的悬浮底部导航栏（`Search`、`Dashboard`、合并的 `Projects`/`Recent projects` 托盘、`Bookmarks` 托盘）、右上角 `MobileUtilityMenu` 工具菜单、文档级移动端滚动位置恢复（`useMobileScrollRestoration`）、响应式项目与时间线卡片，以及会话详情底部 `SessionMobileDock`（导航、筛选、文件与原位查找）。（#975）

### 修复

- 消除 Web 控制台与产品站的布局偏移：启用 `scrollbar-gutter: stable`、补充字体回退度量覆盖与核心字体预加载、对齐骨架屏与水合前壳层、将异步状态提示浮出文档流（`AppToasts`）、锁定切换/加载/复制按钮宽度并预留表单报错槽位、同步解析内联 `data:image/*` 图片固有尺寸（含 JPEG EXIF 方向 5–8）、在实时更新时锚定 `SessionTreeSidebar` 滚动位置，并在产品站暂停离屏轮播及用共享网格单元堆叠展示与安装标签面板。（#979）
- 将 `OverviewDailyTokens` 的顶部内边距移入 `overflow-x-auto` 容器并收紧柱顶数值间距，修复每日 Token 图表 Y 轴刻度与接近上限柱条数值被顶部裁切的问题。（#981）

### 性能

- 降低 `/api/dashboard`、`/api/projects`、`/api/pricing/unmatched`、`/api/search` 与会话详情接口的延迟和内存分配：未计价查询强制走 `idx_session_usage_bucket_unpriced` 并复用预编译语句；引入紧凑 `CompactCostFacts`、模型名驻留与跨接口共享的 `all_facts_cache`；在快照中用 `OnceLock` 缓存 `SessionTreeIndex` 并使用夏令时安全的 `DateCache` 与精确 2 小时本地 `SlotCache`；单关键词 FTS 快速路径支持弱 ETag `304`；会话详情合并至单只读事务并支持预读 ETag `304` 与零拷贝 `parts_json` `RawValue` 流式输出；分页响应借用零拷贝序列化，并在 `200`/`304` 响应附带 `x-codesesh-revision`。（#980）
- 缩减 Web 端传输字节与 JS 包体积：首页与项目页不再预拉全量 `/api/sessions`（搜索与详情页改为非阻塞后台加载）；在 `ScanStatusNotice` 与 `MobileUtilityMenu` 中以轻量无障碍弹窗（`usePopoverDialog`）替代 `@base-ui/react/popover`；按需懒加载移动端导航；为图标工厂标记纯函数并剔除 `remark-gfm` 未使用的 stringify 代码；预加载会话详情路由分片，并将 SSE 延后至首屏稳定后连接且结合 `x-codesesh-revision` 补齐错过的更新。（#980）

### 构建

- 更新 Rust 与 npm 依赖：升级 `anyhow` 至 1.0.105、`zstd` 至 0.14.5、`ryu-js` 至 1.0.4、`async-compression` 至 0.4.54、`@tanstack/react-query` 至 5.108.4、`react-router-dom` 至 7.18.7、`vite` 至 8.4.0、`@types/node` 至 22.20.7，以及工作区 lint、格式化与测试工具链（`oxlint`、`oxfmt`、`vitest`、`eslint`、`typescript-eslint`）。（#976、#977、#978）

### 文档

- 新增中英日三语 Tailscale 远程访问指南（涵盖多 `--host` 直连 MagicDNS、`tailscale serve` HTTPS 反向代理、用户态代理回环绑定与 `--no-auth`），并同步更新 CLI README 与 `docs/guides/hub-worker.md`。（#972、#973、#974）

## [1.5.3] - 2026-11-29

本补丁降低了 macOS 文件监听、增量来源指纹持久化、SQLite 会话库发现、本地 Git 身份解析和活跃会话增量解析中的后台 CPU 与 I/O 开销。同时将逐来源指纹迁入独立 SQLite 表以支持增量更新，并在产品站新增 Cursor、OpenCode 与 Gemini CLI 会话历史指南。（#963–#970）

### 性能

- 在 `ObservedState` 中为 macOS 活跃轮询集合（`hot_files` 与 `sqlite_files`）建立独立索引，不再每 2 秒全量扫描监听快照表；将冷 SQLite 目录巡检周期放缓至 30 秒，通过 `WatchHandle::promote_paths` 将指纹发生变化的 Antigravity 数据库及其 `-wal`/`-journal` 伴随文件立即提升至 2 秒热轮询，并将全量目录轮询周期延长至 10 分钟。（#968、#970）
- 缓存归一化监听根目录（规范路径、字面链接路径与符号链接祖先），避免每次文件事件重复执行路径规范化系统调用；在运行时对账报错时安全恢复而不丢失活跃监听或中断 macOS FSEvents；将单机后台扫描并发上限设为 `concurrency.min(3)`（SQLite 读连接并发仍保持 8），并将非测试环境变更防抖提高至 1000 ms。（#968）
- 将逐文件、逐数据库会话和空来源指纹从整块 `sourceState` JSON 中拆出，迁入独立 SQLite 表（`cache.db` schema 42 的 `source_fingerprints` 与 `worker.db` schema 3 的 `worker_source_fingerprints`），支持原地迁移、按键增量写入（`SourceStateDelta`），并与 `adopt_local_history` 和 `resume_local_worker` 保持行为一致。（#969）
- 在 `AgentScanner` 中缓存 Antigravity 的 `conversation_summaries.db` 指纹，在实时 WAL 更新时按差异定位具体 `.db` 路径而不再回退全目录遍历；在定向实时刷新中按 store 批量复用 `conversation_summaries.db` 与 `history.jsonl` 读取。（#965、#969）
- 在 `sourceState` 中持久化经校验的 `databaseStamp`，使热重启与无变化实时刷新跳过打开大体积 SQLite 数据库，并在扫描中途防范 OpenCode/ZCode 数据库消失；将 `deepchat`、`cherrystudio`、`minimax-code`、`opencode` 与 `zcode` 的 SQLite 行指纹直接流式送入 SHA-256；按目录戳记缓存 Cursor `workspace_paths` 并借用 KV 文本减少拷贝。（#967）
- 从 Unix `file_stamp()` 中移除易变的 `st_dev` 与 `ctime`，避免系统重启或仅修改权限/扩展属性导致缓存指纹失效；为 `claudecode`、`qoder` 与 `qoder-cn` 改为按会话哈希 `sessions-index.json` 摘要，避免单条摘要更新触发同项目其他会话重解析；扩大内存中活跃会话检查点容量（`codex` 阈值降至 1 MiB、上限提至 6；`claudecode` 上限提至 6）。（#966、#968）
- 为 `RealFs::git` 新增本地文件系统快速路径，直接读取标准 `.git` 目录、worktree `gitdir:`/`commondir` 指针和 `[remote "origin"]` URL，遇到环境变量覆盖、符号链接、include、`config.worktree` 或多行配置时回退调用 `git` 子进程。（#965）

### 文档

- 在产品站新增英文、中文、日文的 Cursor、OpenCode 与 Gemini CLI 会话历史指南（含 `FAQPage` JSON-LD），与跨 Agent 会话历史总览互链（`sitemap.xml` 扩至 42 个页面），并补充首屏快速开始栏、轻量 Agent 指南预览卡片以及配套工具 Agent Dump 链接。（#963、#964）
- 优化产品站首页 SEO 标题、标题结构、转化入口以及 Umami 转化漏斗事件追踪（`install-copy`、`guide-copy`、`install-tab`、`tour-interact`、`open-demo`、`ecosystem-click`）。（#963、#964）
- 更新 `docs/design/sqlite-storage.md`，同步 schema 42 与 `source_fingerprints` 说明。（#969）

### 兼容性

- `cache.db` 从 schema 41 原地升级至 42，`worker.db` 原地升级至 schema 3，自动将原有内联 `sourceState` 指纹迁入 `source_fingerprints` 与 `worker_source_fingerprints`，无需重建数据表或重新扫描历史。（#969）

## [1.5.2] - 2026-11-27

本补丁补全了 Antigravity 的工具执行状态映射与 Web UI 结构化输入输出展示，支持关联 `invoke_subagent` 子会话，并收窄 Antigravity profile 文件监听范围以降低后台扫描开销。同时重构了产品站首页首屏与页脚并加入 WebGL 地形渐显动效，更新了 Rust 与 JavaScript 依赖。（#954–#956、#958–#961）

### 修复

- 映射 Antigravity 数值型工具状态（`running`、`completed`、`error`），未确认状态保持 `unknown`，显式错误详情保持 `error`；补齐原生工具输出兜底提取（如触发的 `schedule` 定时器）；与 `swarm add` 一并关联 `invoke_subagent` 子会话；将 `view_file`、`replace_file_content` 和 `write_to_file` 纳入文件活动统计；当会话不存在未支持步骤时不再显示部分导入提示。Antigravity 解析器版本提升至 `rust-parser-v13`。（#961）
- 在 Web UI 中为 Antigravity 内置工具与 MCP 工具调用提供结构化输入输出展示与时间戳/包装层解包，保留原生报错，并在失败或未确认的编辑/写入操作中区分执行结果与请求变更。（#961）

### 性能

- 不再递归监听整个 Antigravity profiles 目录（避开高频变动的 `brain/` 与 `log/` 目录），改为按 profile 动态监听 `conversations/`、`conversation_summaries.db` 与 `history.jsonl`，过滤目录元数据与 `-shm` 监听噪音，并在无关非 `.db` 文件变动时保持增量定向扫描走快速路径。（#960）

### 构建

- 更新 Rust 与 npm 依赖，升级 `clap` 至 4.6.9、`url` 至 2.5.9、`regex` 至 1.13.2、`walkdir` 至 2.5.1、`@tanstack/react-query` 至 5.108.2、`react-router-dom` 至 7.18.6、`tailwind-merge` 至 3.7.1、`astro` 至 7.4.13，以及工作区 lint、格式化、测试与构建工具链。（#956、#958、#959）

### 文档

- 重构产品站首页首屏与单体页脚，加入 AVIF/WebP 地形视觉、WebGL 首屏渐显动效、全视口尺寸适配、更新的字体子集以及同步后的快速开始指南。（#954、#955）
- 更新 Antigravity 解析文档，补充已验证的工具状态映射与原生输出覆盖范围。（#961）

### 兼容性

- 已缓存的 Antigravity Desktop、CLI 与 T3 ACP 会话将在刷新时重新解析（`rust-parser-v13`），以应用工具状态映射、原生输出、文件活动记录与 `invoke_subagent` 子会话关联。（#961）

## [1.5.1] - 2026-11-24

本补丁从 SQLite 存储、HTTP 传输到 Web 前端全链路降低了接口延迟、服务端 CPU 与内存开销以及浏览器传输体积。同时使用 zstd 压缩已缓存的消息正文，减少 Worker 到 Hub 的同步开销与后台服务日志噪音，修复 Kimi 会话消息数显示为零的问题，并在产品站补充 Claude Code 与 Codex 会话历史指南。（#946–#952）

### 修复

- 保留 Kimi 会话头中的解析消息数而不再归零，并将 Kimi 解析器版本提升至 `rust-parser-v7`，使已缓存的 Kimi 会话重新解析。（#946）
- 将耗时低于 200 ms 的 `2xx` `/api/worker/hello` 和 `/api/worker/upload` 请求日志降至 `debug` 级别，慢请求、非 2xx、版本不兼容及其他路由仍保留在 `info`。按 Agent 将相同的重复 Worker 扫描错误节流为每 10 分钟记录一次，直到报错变化或完整扫描恢复；启动托管后台服务时，超过 5 MiB 的 `services/{hub,worker}.log` 自动轮转为 `.log.1`。（#947）

### 性能

- 以可中断续做的分批方式使用 zstd 压缩可压缩的 `messages.content_text` 内容，并新增 `sessions.has_unmatched_pricing_meta` 字段与局部索引，使未匹配定价检查不再全表扫描 `sessions.meta_json`（schema v40）。（#948）
- 将不超过 256 KiB 的单分片 Worker 快照直接内联到 `SnapshotCommit` 中，使小更新的 HTTP 往返和 Hub 写事务减半，同时向后兼容旧版 Worker（v1.1.1–v1.5.0）。跳过 Worker 上传与确认路径中的冗余 JSON 重序列化、复用摘要缓冲区，并避免 Antigravity 适配器提前解析 `history.jsonl` 及复制 SQLite 二进制块。（#949）
- 新增 `message_locator` 查找表以及文件活动与未计价用量桶覆盖索引（schema v41）；在 SQLite 侧过滤 FTS 命中并为 `/matches` 加入安全的 ASCII 预过滤；分析查询改用时间窗口优先的范围费用查找与零克隆会话引用；运行时读连接共享 `Arc<SessionHead>` 快照并在 CLI 侧配置 8 读连接池；缓存 `state.db` 别名、未匹配定价检查结果与分页会话游标。（#952）
- 打包内嵌预压缩的 Brotli/gzip 前端资源和预构建的 zstd/gzip HTML（内联 `AppConfig` 引导数据，消除未鉴权首次打开时的 `/api/config` 往返）；统一 GET、HEAD 和 304 的内容协商与按编码区分的强 ETag；新增动态接口 zstd 压缩；按需加载非英语语言包，以轻量可访问的 `PopupMenu` 替换入口路径菜单，并避免定价状态初始化时的重复请求。（#952）

### 文档

- 在产品站新增英文、中文、日文的 Claude Code 与 Codex 会话历史指南，扩展跨 Agent 会话历史总览，为指南补充 FAQ 与 `FAQPage` JSON-LD，并加入作者博客链接、JSON-LD 人物归属和中文延伸阅读链接。（#950、#951）

### 兼容性

- 缓存 schema 从 39 原地升级到 41（无需全库备份或重建数据表）：以可中断续做的分批方式压缩已有 `messages.content_text`、回填 `sessions.has_unmatched_pricing_meta`，并创建 `message_locator` 及覆盖索引；大历史首次启动可能耗时更长。（#948、#952）
- 升级后刷新会重新解析已缓存的 Kimi 会话以恢复其消息计数。（#946）
- Hub 继续向后兼容发送独立 `SnapshotChunk` 与 `SnapshotCommit` 操作的旧版 Worker（v1.1.1–v1.5.0）。（#949）

## [1.5.0] - 2026-11-20

本版新增会话内查找、父子会话跳转、写入 URL 的全局搜索、Markdown 下载、项目排序和 Dashboard 图表下钻。搜索可按前缀以及 camelCase、snake_case 片段匹配代码标识符。会话详情滚动、增量发现、搜索和长时间运行的 Hub、Worker 减少了重复处理，Web 界面资源体积缩小约 31%。（#922–#930、#932、#933、#935、#937、#939–#944）

### 功能

- 按 `f` 在当前会话内查找文本，范围包括折叠的工具输入输出、推理、计划和尚未加载的消息。用 `Enter` 和 `Shift+Enter` 逐个跳转，命中的卡片自动展开。（#940）
- 从子会话标题栏或按 `Esc` 返回父会话；父会话列出全部子会话，包括没有内联链接的子会话。（#940）
- 全局搜索的关键词、筛选和模式写入 URL，打开会话后按浏览器返回即可恢复结果。行内代码、代码块和工具输出中的命中也会高亮，包含命中的折叠卡片自动展开，并可在会话工具栏清除高亮。（#935）
- 代码标识符支持前缀匹配，并按 camelCase、缩写、数字和 snake_case 拆分匹配，`auth` 可找到 `useAuth` 和 `auth_token`。带引号的短语仍精确匹配，中文子串搜索不变。（#932）
- 可将单条消息复制为 Markdown，将会话下载为 `.md` 文件；代码块标题显示语言并提供复制按钮。明确的 `http`、`https` 链接在新标签页打开，其他协议和远程图片仍被拦截。（#939）
- 项目列表在分页前按最近活动、会话数或成本对全部项目排序，排序、来源节点和页码写入 URL。Hub 模式下，项目 Dashboard 和时间线可按来源节点筛选。（#927）
- Dashboard 图表支持鼠标和键盘下钻：点击某天将时间范围缩小到当天，点击 Agent 行切换 Agent 筛选，点击模型行打开限定范围的搜索。（#927）
- 定价抽屉可随时更新模型和价格，即使 24 小时缓存仍有效。抽屉会说明目录未变化、下载失败或仍在重算历史费用，手动单价和映射仍优先。（#924）
- 长会话滚动时保留已展开的工具、推理和计划卡片，并可在会话工具栏一键全部展开或收起。（#929）

### 修复

- Hub 关闭打断 Worker 请求时返回可重试的 503。Worker 不再把这种中断当作凭据被拒而停止采集；无效或已撤销的凭据仍返回 401。（#923）
- 单机模式扫描失败后按 5 秒到 60 秒退避重试，关闭、手动刷新和新的文件变化会取消等待。状态中报告部分扫描失败，恢复后清除回填失败记录。保存或删除定价规则立即返回，后台重算历史费用。（#928）
- Dsh、Grok、Kimi-Cli 和 Kimi-Code 的来源文件暂时损坏或仍在写入时，保留已缓存会话，确认文件删除后才移除。外部 SQLite 来源被锁定时最多等待 5 秒；Claude Code 和 Codex 检查点末尾为无效 UTF-8 时保留原始字节。（#925）
- 焦点在按钮、链接等交互控件上时，`Enter` 交给控件本身而不触发全局快捷键。Agent 页面列出全部会话，Pi 编辑差异不再出现重复的增删标记，窄屏和平板上可打开会话收据。（#926）
- 侧栏状态点显示离线或降级的 Hub 节点，侧栏收起时在主视图提示；本地扫描错误在所有页面可见，定价加载失败不再显示为零。非 Hub 模式下停止节点轮询。（#926）
- Pi 的 `run-N/session.jsonl` 子 Agent 会话使用文件头 ID 标识，文件头缺少父会话时按目录结构解析父会话。Agent 目录声明 Pi 支持会话树。（#925、#941）

### 性能

- 合并滚动锚点计算，滚动时避免布局查询，工具卡片展开后才格式化差异和输出。（#929）
- Cursor 会话按主键查询并持久化逐会话指纹；Antigravity 摘要按对话计算指纹；实时刷新只扫描变化的会话文件；一次查询恢复缓存会话；只有被监听的根目录变化时才重置文件监听。（#930）
- 搜索先从 FTS 结果取候选再排序，不再对整张会话表排序；生成结果时复用消息命中，生成摘要时不转换整条消息正文。修正摘要匹配中 `OR` 的优先级。（#932）
- 用原生会话树替换 `@pierre/trees`，实时更新时保留展开状态和滚动位置。只打包 Latin `.woff2` 字体，按需加载不常用的对话框，Web 资源从 2.26 MB 降至 1.56 MB。（#933）
- 快照之间共享未变化的会话头，批量刷新快照，搜索复用已发布的快照。合并会话写入语句，只读取需要的消息列，慢速客户端接收数据前释放 SQLite 读连接，合并并发的目录缓存未命中，未变化的目录请求返回 `304 Not Modified`。（#937）
- Hub 处理上传后回收堆内存，SQLite 读连接缓存设为 4 MiB，Worker 租约续期不再写 SQLite。Dashboard 和项目数据在一个事务中读取，未匹配定价响应使用 ETag 重新验证，跳过无关的收藏刷新。（#942、#943）
- Worker 增量扫描使用监听到的变化路径，释放空闲的解析检查点，跳过未变化的来源状态，去掉 10 Hz 空闲发件箱轮询。无变化时限制扫描成功记录的写入频率，大批扫描后回收内存。（#944）
- 启动时先下载定价目录再重算历史费用，只重算一次；重算每 32 个会话提交一批，不阻塞 Worker 握手和上传。（#924）

### 构建

- 产品站改写 Cloudflare Build Output v1，兼容 cf 1.0 部署。（#922）
- 移除不再使用的 `@pierre/trees` 和 `date-fns` 依赖。（#933）

### 文档

- 补充 schema 39 搜索存储、Pi 会话树能力，并在 README 中加入新的搜索、导出和导航功能。（#925、#932）

### 兼容性

- 缓存 schema 升级到 39。升级时删除两个冗余索引，并以可中断续做的方式分批重建消息和标题搜索索引，不重建数据表；大历史首次启动可能耗时更长。（#932）
- 升级后按需重新解析已缓存的 Pi、Cursor、Antigravity Desktop 和 Antigravity CLI 会话，大历史首次刷新可能耗时更长。（#930、#941）

## [1.4.7] - 2026-11-17

本版新增模型定价规则，可为模型别名和未收录模型配置价格；支持采集 Antigravity Desktop SQLite 历史，并在 worktree 消失后按已记录的仓库信息保留项目归属。定价规则独立于未匹配模型统计加载，大历史定价查询减少重复处理，会话时间也显示完整日期和时分秒。（#911–#920）

### 功能

- 单机与 Hub 模式均支持模型定价规则：将别名映射到目录模型，或按每百万 Token 设置美元单价，支持零单价。直接重算本地和 Worker 上传会话的缓存估算，无需重新扫描来源历史；清理缓存保留规则，目录收录对应价格后会提示用户。（#911、#914）
- 自动发现 `~/.gemini/antigravity/conversations/*.db` 中的 Antigravity Desktop 会话，前台运行和后台服务均支持 `ANTIGRAVITY_CONVERSATIONS_DIR`。Desktop 与 CLI 保持独立身份，共用 SQLite 解析和工具展示。（#917）
- 消息头、会话更新时间、线程读取中的轮次和导出收据显示本地完整日期与时分秒，保留相对更新时间，来源未记录的时间仍为未知。（#920）

### 修复

- 应用 fast/flex 倍率时保留价格映射目标，按手动单价计算一小时缓存写入，并区分缺失用量与实际零费用。使用已保存的计价输入修正缓存估算；按已记录的消息时间和模型核对未匹配用量，保留 Grok 合并消息中的各模型用量。（#912）
- 后台统计未匹配模型时，已配置的定价规则可独立加载。明确显示待统计、更新中、失败和已确认零结果，并提供时间范围与统计依据，不再把未完成的统计显示为零。（#914）
- T3 的共享附件目录出现在工作区列表首位时，Antigravity 会话仍归入实际项目。（#915）
- Codex 和 Grok 的工作目录消失后，可从已记录的 Git remote 恢复项目身份，保留已确认的仓库身份和名称，并统一 Dashboard、会话树与搜索中的项目名称。（#916）

### 性能

- 避免未匹配定价查询反复扫描会话元数据，在校验前合并用量桶，跳过不影响结果的元数据；快照读取按固定列位置取值，减少重复查找列名。（#913、#918）

### 构建

- 更新 npm 与 Cargo 依赖，将 pnpm 升级至 12.21.0、`@pierre/trees` 至 1.0.0、`reqwest` 至 0.13.5、`rusqlite` 至 0.43.0，保留 Rust 1.90 与 Node 22 支持。（#919）

### 文档

- 补充模型定价规则、Antigravity Desktop 支持、项目身份恢复与 API 测量流程说明。（#911、#912、#916–#919）

### 兼容性

- 升级后按需重新解析已缓存的 Pi、oh-my-pi、Antigravity CLI、Codex 和 Grok 会话，以应用修正后的计价输入与项目信息。大历史首次刷新可能耗时更长。Antigravity Desktop 支持新 SQLite 格式，暂不支持旧 `.pb` 历史与恢复命令，缺失信息仍保持未知。（#912、#915–#917）

## [1.4.6] - 2026-11-14

本补丁在 AI 编码会话回放中保留更多已记录的工具输入、结果、错误和任务上下文。同时采集 T3 Code 隔离的 Antigravity ACP 历史，修正 Antigravity 项目选择和 Pi 会话来源关系。 (#898–#903, #905–#908)

### 功能

- 发现 T3 Code 隔离的 Antigravity ACP profile，与 CLI 历史统一归入已有 Antigravity Agent。支持 `T3CODE_HOME`，保留 `AGY_CONVERSATIONS_DIR` 的单目录覆盖行为，摘要数据缺失时从原生记录补全工作区和模型信息。 (#898)

### 问题修复

- 保留源码、diff、补丁和终端输出中的字面转义序列。展示已记录的读取、编辑和补丁失败信息，避免被空输出或拟议修改遮蔽；工具调用完成与计划审批成功分别标注。 (#901)
- 保留 Claude Code 和 ZCode 的完整委派请求，并在协作视图中识别 Codex `agents.*` 调用。 (#901)
- 恢复 Cursor 规范化工具名对应的读取、编辑、命令和搜索视图，同时兼容原生名称，保留错误与编辑回执。展示 DSH 读取范围、文件匹配截断状态和已知总数。 (#900)
- 识别 Kimi-Code 兼容格式中的明确错误，恢复原生待办完成状态、替换 diff 和读取范围。Kimi 委派与网页搜索使用已有任务和搜索视图。 (#902)
- 分开展示 Grok 后台启动回执与任务结果，解析已知任务和 MCP 结果结构，展示已记录的文件修改、搜索结果、目录和待办。保留退出码、标准错误和截断信息。 (#903)
- 展示 DeepChat 文件、搜索、命令、进程、计划和问答结果及其上下文。展开已知子 Agent 结果结构，呈现请求、身份、状态、事件和分页回复，并保留原始数据入口。 (#905)
- 保留 Pi 写入内容、Agent 请求与结果、编辑失败和已记录的执行信息。解析原生 fork/clone 父会话头；父记录恢复、重命名或不再匹配时刷新缓存关系，不将来源关系视为子 Agent 执行。 (#906)
- 根据已记录的任务元数据恢复 OpenCode V2 行内子会话链接。展示问答答案、待办状态、委派请求与结果、抓取地址和截断信息，并识别明确的无效输入错误。 (#907)
- 根据历史记录和来源上下文选择 Antigravity 当前工作区，以父会话和原生元数据作为回退。保留已确认的文本结果、明确错误和原生子 Agent 名称，新增文件、命令、编辑和 swarm 专用视图。含义未确认的数值工具状态继续显示为未知。 (#899, #908)

### 构建

- 将 `axum-server` 升级到 0.9，更新 Rust、前端和开发依赖，以及 pnpm 安装和 GitHub Release Actions。 (#892–#897)

### 文档

- 更新 Antigravity 和 OpenCode 兼容说明，记录 Pi 关系缓存失效条件，并明确图片内容不在支持范围内。 (#898, #899, #906–#908)

### 兼容性

- 升级后重新解析已缓存的 Antigravity、Kimi-Code、OpenCode 和 Pi 会话。历史记录较多时，首次刷新可能更久。缺失结果和未确认的状态保持未知；不会自动打开输出中引用的文件。 (#899, #902, #906–#908)

## [1.4.5] - 2026-11-11

本补丁修正工具结果和计划审批状态，后台刷新失败时保留已加载的会话内容，并改善搜索退出和子会话导航。同时修复 Hub/Worker 采集状态，减少扫描数据的长期内存占用。 (#873–#890)

### 功能

- 会话树显示子会话数量和缩进引导线，父会话标题与同级会话对齐，会话菜单按钮在各语言下保持一致样式。 (#888)
- 新增可点击的 Esc 按钮，用于退出搜索模式。 (#887)

### 问题修复

- 各适配器通过统一规则配对工具结果：第一个结果结束最近一次同 ID 调用，空结果也能完成调用，后续重复结果被忽略。后续用户轮次之前仍未结束的调用标记为未知，最后一轮中的调用可继续保持运行中。Codex exec 脚本中的调用随脚本输出结束，Kimi 失败结果不再一律显示为已完成。 (#880)
- 来源未记录审批决定时，计划显示为待审批。Codex 计划保留在提出计划的轮次，包括只有计划的消息，并且只在后续出现实施请求时标记为已批准。 (#881)
- 后台刷新失败时继续显示已加载的会话详情，消息分页与刷新分别跟踪，加载全部消息遇到分页失败时停止。 (#877)
- 允许取消已下发的重新扫描任务，撤销 Worker 时取消其活跃任务，避免失联任务一直保持活跃并阻止同范围的新请求。 (#878)
- 保持回填完成与待处理列表一致，跨扫描轮次保留此前的失败状态；接管仍在回填的本地历史时不再提前标记采集完成。Worker 在 Hub 应答前显示连接中，恢复结束前显示恢复中。 (#879, #890)
- 完整会话列表在后台刷新时不再提示结果尚未完整；别名已保存但视图刷新失败时不再提示保存失败；重试节点操作时清除旧错误。 (#890)
- 侧栏折叠后保留内容左侧间距，修复节点对话框关闭图标被压缩的问题。 (#885, #886)

### 性能

- 扫描基线记录不再保留不会使用的逐请求费用输入，减少长期运行的 Worker 在完整重解析后持有的内存。 (#889)

### 设计

- 更新 Claude Code、Codex、Kimi 和 MiniMax Code 图标，使用对应产品或品牌标识。 (#884)

### 重构

- 使用 Rust 枚举定义重新扫描、扫描、工具、Worker 和会话详情状态，并从中生成前端契约，保留已有序列化取值。存储的搜索文本变化时重置搜索索引游标。 (#878–#880, #890)

### 构建

- 将 `rusqlite` 升级到 0.41.1，并更新前端和开发依赖。 (#874–#876)
- 保留验证产品行为、逻辑假设和发布制品的测试，移除重复的展示与工具测试、覆盖率阈值，以及包体积和增长率门禁。 (#873)

### 文档

- 在 `AGENTS.md` 中记录项目原则与约束，更新测试指南，删除过时的包体积测试和来源访问术语。 (#873, #883)

### 兼容性

- 升级后会重新解析已缓存会话，应用修正后的工具和计划状态。历史记录较多时，首次刷新可能更久。 (#880, #881)

## [1.4.4] - 2026-11-03

本补丁让 Web UI 在实时事件流重连后更快完成同步，会话刷新不再记作会话打开，并减少产品站的字体下载量。`main` 上的 CI 不再取消排队中的运行，同时更新了依赖。 (#853–#871)

### 性能

- 实时事件流重连后，会话重新加载与其余缓存查询的刷新并行执行，当前 Agent 目录和 Dashboard 不再重复请求。本地测量中，“正在同步”提示消失前的中位耗时减少 14–33%。 (#870)
- 产品站字体按页面实际渲染的字符做子集化，每种字体拆为预加载的核心文件和按需加载的扩展文件。每个页面的字体字节数减少约 44%。 (#867)

### 问题修复

- 实时更新引发的会话详情重新请求改用 `trigger: "refresh"` 记录，不再记为 `"route"`，会话打开次数和打开耗时不再混入增量刷新。 (#871)

### 构建

- `main` 的每个提交使用独立的 CI 并发组，推送不再取消排队中的运行；仅改文档时跳过代码任务；新增汇总检查 `CI OK`；Rust 构建缓存改用 `Swatinem/rust-cache`。Release 构建不变。 (#868)
- 将 `rusqlite` 升级到 0.41，并更新其他 Rust、前端和开发依赖。 (#853, #854, #856, #857, #861, #863–#866)

### 文档

- 删除项目文档中的 AI 写作痕迹，修正存储、Hub/Worker、打包、契约和 README 文档中的过时事实。`README_CN.md` 补充 TLS 与公开地址相关选项。 (#862)

## [1.4.3] - 2026-10-25

本补丁修复 Pi 会话目录中存在子代理转录文件时 Pi 与 oh-my-pi 采集持续失败的问题，并删除 Web UI 和产品站中与布局重复的标签和说明。 (#858, #859)

### 问题修复

- Pi 与 oh-my-pi 增量扫描跳过没有 Pi 会话头的新文件，例如 pi-subagents 扩展写入的 `subagent-artifacts/*_delegate_transcript.jsonl`。此前只要存在一个这样的文件，每次增量刷新和回填分页都会以 `missing Pi session header` 失败。已记录的会话变为无效时仍会报错，不会被当作已删除。 (#859)
- 费用为零且没有 token 用量的消息下方不再显示多余的 `0`，并修复工具筛选快捷操作中括号不匹配的问题。 (#858)

### 设计

- 删除概览、项目、会话、搜索、内容筛选、错误页和对话框中与布局重复的次级标签和说明，产品站同步精简。工具数量只在部分选中时显示，筛选摘要只在筛选隐藏了内容时显示，搜索数量上限提示只在达到 50 条结果时显示。 (#858)

## [1.4.2] - 2026-10-21

本补丁不再信任私钥已泄露的 8 个 eMudhra 中间证书，并清理 `--no-cache` 运行遗留的临时数据库。其余改动只整理内部模块，不改变行为。 (#827–#851)

### 安全

- 更新内置 TLS 信任数据（`rustls-webpki` 0.103.16、`webpki-roots` 1.0.10），不再信任私钥已公开的 8 个 eMudhra 中间 CA。从 `models.dev` 刷新定价，以及通过 `https://` 进行的 Worker 到 Hub 同步，都会拒绝这些 CA 签发的证书。旧版二进制在升级前仍受影响。 (#851)

### 问题修复

- `--no-cache` 创建的临时数据库目录和回退缓存目录，会在所有正常展开的退出路径上删除，包括端口被占用等启动错误、启动被取消、关闭失败和 panic。删除失败时改为输出警告，不再让命令失败，`--json` 仍会输出结果。进程被 SIGKILL 结束时仍可能遗留目录。 (#827)

### 重构

- HTTP 响应直接通过生成 TypeScript 契约的 Rust wire 类型序列化，响应字段和取值不变。搜索、书签和 Dashboard 响应中的会话对象改用与 `/api/sessions` 相同的键顺序，会话详情中的文件活动计数改为整数输出。 (#840)
- 按职责整理 core 与 CLI 模块：强制使用具名模块文件，将模块重命名为 `storage::hub`、`model` 和 `wire`，把 JSON 扫描、书签物化和 Codex 适配器移到所属模块，把 CLI 启动与服务分发拆成具名阶段，并将 `codesesh-core` 的可见范围限制为 CLI 实际使用的部分。 (#832, #835, #837, #838, #843–#847, #849)
- Web 端只从 `@codesesh/contract` 导入契约类型，`apps/web/src` 统一文件命名规则，并删除无用文件和无调用的函数。 (#830, #831, #833)

### 构建

- 性能基准测试改用与 CLI 一致的启动地址，不再每轮超时；基准测试和 e2e 改用 SIGTERM 结束 CLI，使其能完成清理；基准脚本归入 `scripts/bench`。 (#827, #828, #842)

### 测试

- 按主题拆分最大的 Rust 测试文件。 (#848)

### 文档

- 精简 `AGENTS.md`，只保留面向 Agent 的规则，并让新增 Agent 的说明指向共享的来源规则。 (#829, #841)

## [1.4.1] - 2026-10-17

本补丁减少空闲内存占用、Worker 重复扫描与定价刷新开销，加快中文会话搜索，并补全 DeepChat 会话引用。 (#812–#825)

### 性能

- 中文搜索只为填满结果数量所需的会话确认原文，不再读取所有命中消息，同时保留精确子串匹配与结果顺序。 (#825)
- Worker 改为监听文件变化后扫描对应 Agent，不再每五秒轮询全部来源。未完成的历史继续分页，扫描失败后重试，监听启动失败时退回轮询。收到文件系统重新扫描通知后执行全量扫描，补查已报告丢失事件涉及的来源。来源空闲时，最近成功扫描时间不再推进。 (#823)
- 当前定价代际已应用时跳过重新定价；新价格表未改变费用时，不重写对应会话。价格仍有效的常规定价刷新不再排队占用 SQLite writer。 (#821, #822)
- 释放闲置的 Codex 和 Claude Code 解析检查点，单机模式即使没有新的文件变化也会清理。服务空闲时清理过期分页快照，并丢弃旧数据修订的 Dashboard 和项目缓存结果。 (#812, #814, #815, #817)

### 问题修复

- 慢速实时更新期间收到的事件合并为一次后续更新，避免会话详情请求不断积压。重新获取详情失败并保留旧记录时，仍限制未打开会话的缓存数量。 (#813, #818)
- 将 DeepChat 用户消息中的会话引用显示为文本，包含引用时保存的标题与会话 ID，不重复显示文件附件。 (#824)

### 构建

- 更新前端、Rust、开发工具与 GitHub Actions 依赖，并避免产品站测试跳转到外部 GitHub 页面。 (#799–#804, #819, #820)

## [1.4.0] - 2026-10-15

本版更新 Web UI 与产品站，提供以 token 用量为核心的 Dashboard、搜索预览，以及更清晰的项目和会话布局。 (#805, #807, #808)

### 新功能

- Dashboard 围绕 token 总量、API 价值和会话数重新组织，展示周期对比、token 构成、每日用量、模型与 Agent 占比和活跃时段，并明确标注估算的 API 价值。 (#805)
- 宽屏搜索增加随键盘选择切换的预览面板；项目表格支持按最近活动、会话数或费用排序，排序范围为当前已加载的项目页。 (#805)
- 将搜索、最近项目、书签、来源状态和偏好设置集中到侧边栏。项目会话按日期分组，子会话以缩进行展示。 (#807)
- 会话回放采用统一消息轨道、可展开工具卡片和右侧检查面板，整理会话统计与恢复操作。消息数和工具数会注明是否仅基于部分已加载内容。 (#805, #807)

### 设计

- 在应用中统一采用保留 CodeSesh 橙色品牌的 Forest 设计，更新字体、明暗主题表面、控件、对话框和空状态。 (#805, #807)
- 产品站增加交互式产品预览，改进指南导航、可复制命令块与版本时间线，并按 Hub 界面更新多机配置步骤。 (#808)
- 清理产品站未使用的资源，更新网站和 GitHub 分享图片。 (#810, f3882e9a)

## [1.3.4] - 2026-10-13

本版将支持范围扩展至 19 个 Agent，补全会话回放与 token 用量，并改进模型版本、缓存写入和请求档位的费用估算。 (#775–#797)

### 新功能

- 新增 Qoder、Qoder CN、Gemini CLI、Factory Droid 和 oh-my-pi 会话，支持工具调用、推理、用量和会话树。Droid 提供会话级用量；oh-my-pi 目前读取默认 profile。 (#783, #788, #789, #792)
- 读取 Antigravity CLI 的逐请求 token 用量、模型名和步骤时间，估算费用并将用量计入步骤发生当天。仍不支持工具结果和 IDE `.pb` 历史。 (#787)
- 长上下文请求使用可用的上下文档位价格，Claude Code 一小时缓存写入使用对应费率，已记录的 Codex priority/flex 和 Claude Code fast 请求使用服务档位倍率。汇总用量不会触发长上下文定价。 (#780, #790, #794)

### 问题修复

- Codex 分叉会话不再重复计算可识别的父会话回放用量，补计远程压缩用量，并保留子 Agent 昵称。在时间线中显示内置网页搜索、工具搜索和图片生成调用。 (#791, #795)
- 读取 Claude Code workflow 子 Agent，采用用户自定义或 AI 生成的会话标题，并支持增量更新中追加的标题。 (#784, #785)
- 补计 Kimi-Cli 子 Agent 用量，正确解析配置中的模型，并按每次请求日期区分 `kimi-for-coding` 在 K2.5/K2.6 切换前后的价格。 (#776, #782, #797)
- 价格查找保留模型版本边界，修正 Claude Opus 4 与 GPT-5.1 Codex 别名。OpenCode V2、Grok、MiniMax Code 和 Cherry Studio 缺失或为零的费用改用估算，保留已记录的正数费用。OpenCode V2 输入总量包含缓存 token，使每日用量与消息合计一致。 (#778, #793)
- OpenCode 向 V2 迁移期间仍可读取尚未复制的 V1 会话，支持新版 DSH 带版本号的记录文件，并避免单个无效 DSH 会话导致整个来源不可见。 (#779, #781)
- 按 `PI_CODING_AGENT_DIR`、`PI_CODING_AGENT_SESSION_DIR` 和绝对路径 `sessionDir` 设置发现 Pi 会话。容忍 JSONL 记录中的无效 UTF-8，避免一行损坏导致整个来源扫描失败。 (#777, #786)

### 性能

- 不再为闲置的 Codex 和 Claude Code 记录保留解析检查点；git 查询超时后复用上次项目身份，避免整个项目反复解析和 Worker 重复上传。 (#775)

### 文档

- 更新支持的 Agent 列表、能力说明和产品站数量，覆盖全部 19 个 Agent。 (#783, #787, #788, #789, #792, #796)

### 兼容性

- 升级后会重新解析已缓存会话，以应用标题、用量、工具调用和定价输入的修正。历史较多时，首次刷新可能更久。 (#776, #780, #782, #785, #787, #790, #791, #793, #795)
- Droid 用量（含子 Agent）计入根会话的最后活跃日。oh-my-pi 暂不包含命名 profile 和对话之外的 `model_usage` 记录。 (#789, #792)

## [1.3.3] - 2026-10-11

本补丁修复 Worker 上传阻塞、Agent 历史与用量解析不完整、搜索边界情况，以及跨时区的 Dashboard 日期统计。 (#752–#773)

### 问题修复

- Worker 按 Hub 使用的序列化方式计算上传校验值，避免含可空字段的负载反复校验失败并阻塞队列。增量上传丢失基线时，将对应会话记录为缺失，直到完整快照恢复。 (#771, #773)
- Codex 推理 token 不再重复计数；读取 Kimi 的字符串回复和记录用量；补全 OpenCode V1 的推理与缓存 token；将 Claude Code 失败的工具结果标记为错误。 (#753, #763, #768, #770)
- 重建缺失的消息搜索索引，保留搜索结果中的父会话引用，按字符计算文件查询长度限制，并让文件系统根路径作用域匹配其后代路径。 (#754, #762, #764, #767)
- Dashboard 的每日统计、迷你图、窗口日期与对比周期统一使用请求指定的时区。 (#772)
- 按完整 Agent 目录解析链接，没有近期会话时仍可访问；允许展开深层工具 JSON；复制 Markdown 后清理缓存的会话详情。 (#757, #758, #761)
- 代理写入请求按配置的公开 URL 校验，使受信任反向代理后的 HTTPS 写入正常工作。加载已保存的服务配置时过滤 PATH 中的不安全项。 (#755, #759)
- 价格缓存写入失败后重试发布已下载的价格；仅在开发版回退数据库存在时切换 OpenCode 路径；将特殊的文件创建事件队列限制在 macOS。 (#765, #766, #769)

### 开发工具

- 冷启动基准测试不再移动用户真实缓存，后端基准测试兼容原生 CLI 的版本输出格式。 (#752, #756)

### 文档

- 修正缓存 schema、价格刷新与 Hub 上传说明，并将产品落地页支持的 Agent 数量更新为 14。 (#760)

## [1.3.2] - 2026-10-10

本补丁避免数据库无关写入引起的重复扫描，并让 Worker 暂停、恢复和失败更容易排查。 (#749, #750)

### 问题修复

- DeepChat、Cherry Studio、MiniMax Code、OpenCode 和 ZCode 按会话内容识别数据库中的会话变更，不再使用整个数据库的时间戳。无关写入不再触发所有会话重新解析和 Worker 连续扫描；OpenCode 与 ZCode 的子会话变化仍会刷新所属根会话。 (#750)

### 诊断

- 为 Worker 连接、暂停、恢复、请求及扫描失败、租约未释放增加带时间戳的结构化事件。记录 Hub 错误码，并识别目录中的所有 Agent 名称，包括 Antigravity CLI；其他错误文本继续使用指纹处理。 (#749)

## [1.3.1] - 2026-10-09

本版缩小本地缓存，降低大体量历史下实时刷新、Dashboard 与项目统计以及 Hub 同步的开销，并修复跨节点的文件筛选和 Agent 写入期间的 `--json` 扫描。 (#730–#747)

### 性能

- 消息内容使用 zstd 压缩存储。在一份 11.1 GB 的真实缓存上，结果为 7.8 GB。现有缓存按可续做的批次原地压缩，不再重建。 (#736)
- Dashboard 与项目统计改为从每个会话的 15 分钟用量桶汇总，不再逐条读取消息。在真实缓存上，实时更新期间未命中响应缓存的请求中，7 天 Dashboard 从 208 ms 降至 108 ms，全部时间从 1.36 s 降至 0.33 s；首批请求的峰值内存从 234 MB 降至 70 MB。直接调用 API 且 `from`/`to` 未按 15 分钟对齐时，窗口边界最多偏移 15 分钟。 (#744, #745, #747)
- Claude Code 会话追加内容时从检查点继续解析，不再重新解析整个文件。 (#743)
- 智能标签每个会话只计算一次，负载标签规则单次匹配，Codex 子代理摘要在子会话文件变化前直接复用。一个包含 7 个子代理的进行中 Codex 会话样本，刷新耗时从约 440 ms 降至 130 ms。 (#740)
- Worker 只上传未变前缀之后的消息。Hub 基于自身副本重建完整会话，基线不一致时排队重新扫描。一个 8.6 MB 的会话样本，每次变更上传约 16 KB，此前约 5.3 MB。 (#746)
- 降低 Worker 空闲轮次的开销：轮次之间保留扫描基线，来源状态仅在变化时写入，每个来源文件只 stat 一次，数据库未变化时复用其清单。空闲轮次写入约 4 KB（此前 2.5 MB），CPU 约减半。 (#734, #735)
- Web 资源启用压缩，带指纹的文件按不可变内容缓存。首次访问下载约 320 KB（此前 1 MB），再次访问约 5 KB。 (#737)
- 侧边栏会话树按需加载，首屏 JavaScript 从约 300 KB 降至 225 KB（gzip）。 (#738)
- 页面隐藏时暂存实时更新，恢复可见后统一应用一次，后台标签页不再刷新 Dashboard 和项目。 (#739)

### 问题修复

- `file:` 和 `kind:` 筛选按会话所在的来源节点匹配，会话不再命中其他 Worker 记录的文件活动。这两类筛选改用主键；在真实缓存上从 5–15 s 降至 0.5 s 以内。 (#733)
- 写入后台服务定义的 `PATH` 去掉空项、相对路径和临时目录。已有服务在下次启动时清理。 (#741)
- Agent 在扫描期间写入历史时，`--json` 不再失败：返回已扫描的会话，下次运行重新扫描该来源。 (#742)

### 构建

- 更新 React Query、Vite、Tokio、uuid、libc、async-compression 及开发依赖。 (#730, #731, #732)

### 兼容性

- 缓存升级到 schema 38。升级后首次启动会压缩现有消息并生成用量桶。大型缓存可能需要数分钟，随后的压缩整理期间需要足够的磁盘空间存放缓存副本。旧版本无法打开升级后的缓存。 (#736, #747)
- Worker 状态升级到 schema 2。请先升级 Hub，再升级 Worker；Hub 仍会拒绝版本高于自身的 Worker。 (#746)

## [1.3.0] - 2026-10-07

本版大幅降低大体量历史下搜索与实时刷新的开销，在 Hub 模式中展示每个来源所属的机器与 Agent，并声明每个 Agent 适配器实际能读取的内容。 (#713–#728)

### 新功能

- 为每个 Agent 声明支持分级与能力矩阵：用量、记录成本、工具结果、推理过程和会话树。README 中的矩阵按 Agent 目录校验，`/api/agents` 响应保持不变。 (#715)
- 改进来源节点面板中的 Worker 详情。Worker 上报主机名、操作系统和架构，未指定 `--name` 配对时默认使用短主机名。每个 Agent 来源展示会话数和最近活动。缺失的来源可以忽略，Worker 再次发现后自动取消忽略；工具栏只统计未忽略的缺失来源。项目页新增来源节点筛选，侧边栏会话在列表跨多个节点时显示节点名称。 (#717)
- 简化侧边栏项目导航：展示最近活跃的 8 个项目及当前选中项目，链接到完整项目列表，侧边栏整体滚动。 (#713)

### 性能

- 搜索文本不再包含内联 base64 和 data URI 内容，每个工具状态文本只保留首尾各 64 KB。在一组大型 Codex 会话样本上，冷扫描耗时减半以上，缓存体积缩小一半以上。单个工具输出中超过 64 KB 深处的内容不再可搜索。 (#720)
- 搜索文本按消息而非按会话建立索引，追加消息不再重建整个会话的索引。中文检索使用索引，不再逐个扫描文档；标题匹配仍优先排序。 (#721)
- 正在写入的大型 Codex 会话从检查点继续解析，不再在每次变更时重读整个文件。 (#722)
- 打开会话缓存和 Worker 队列文件时，若空闲页至少占四分之一且不少于 64 MB，则执行压缩。压缩失败会报告，但不阻塞启动。 (#723, #724)
- 文件活动查询只读取所需的会话列，降低大体量历史下 Dashboard 缓存未命中时的耗时。 (#725)
- macOS 上两次全量轮询之间只检查最近变更和新创建的文件，全量轮询每分钟一次。闲置超过 10 分钟后重新开始写入的文件，会在下一次全量轮询时被发现。 (#726)

### 文档

- 围绕产品范围与架构重新组织文档，README 功能按查找、查看、复用会话三类工作整理。 (#714, #716)
- 重新设计产品落地页，新增动态搜索首屏、可交互的产品导览，以及数据边界与 Hub/Worker 章节。 (#719)

### 构建

- 缩短原生 Rust CI 关键路径：Web 资源只构建一次，clippy 与平台测试只在 macOS arm64 运行，并缩小 Rust 缓存。修复两个对时序敏感的测试。 (#718, #727, #728)

### 兼容性

- 升级后首次启动会重建搜索索引，并可能压缩缓存。大型缓存可能需要数分钟，压缩期间需要足够的磁盘空间存放缓存副本。 (#720, #721, #723)

## [1.2.9] - 2026-10-06

本版展示本机与 Worker 的来源采集状态，恢复 Codex 归档及压缩历史的读取，并新增 Antigravity CLI 会话的部分支持。 (#709–#711)

### 新功能

- 按 Agent 展示来源发现、采集进度、完成、来源缺失及失败状态。单机模式新增顶部状态浮层，Hub 模式在 Worker 详情中展示来源；旧版 Worker 显示详情不可用，不推断来源缺失。 (#709)
- 读取 Antigravity CLI SQLite 会话，包括用户输入、助手消息、标题、工作区信息、父子关系及工具调用，支持 `AGY_CONVERSATIONS_DIR` 路径覆盖。工具结果与模型/token 用量仍标记为未知；消息时间使用会话更新时间，暂不支持 IDE `.pb` 历史。 (#711)

### 问题修复

- 同时发现 Codex `sessions/` 和 `archived_sessions/` 中的历史，支持 `.jsonl.zst` 会话与压缩的子 Agent 摘要。压缩及恢复会话后保留会话与消息标识，两种格式并存时优先读取普通 JSONL，压缩文件损坏时保留已缓存历史。 (#710)

### 构建

- 产品站从 Cloudflare Pages 迁移到 Workers，仅缓存存在的资源，并仅通过自定义域名提供服务，关闭公开 Worker 预览入口。 (#706–#708)

## [1.2.8] - 2026-10-05

本补丁减少 Dashboard 活动统计的无关读取，让 Worker 在 Hub 重启后及时恢复同步，并通过更细的耗时日志帮助排查启动和 Dashboard 请求缓慢的问题。 (#703, #704)

### 问题修复

- Hub 重启后在接受请求前清理旧 Worker 租约；实例冲突时，Worker 按 Hub 提示的较短间隔重试，不再固定等待一分钟。保留 Worker 凭据、同步流标识、已确认进度和待上传队列，Hub 运行期间仍防止重复实例同时同步。 (#704)

### 性能

- Dashboard 活跃时段查询使用已有的用户活动覆盖索引与明确日期边界，避免扫描无关历史和读取消息正文，同时保留来源、项目、发布状态、父会话及自动消息筛选。 (#703)

### 诊断

- 分别记录 Dashboard 聚合、活跃时段和文件活动耗时，并增加启动准备、定价与数据库阶段耗时，便于定位延迟。 (#703)

## [1.2.7] - 2026-10-04

本补丁让 Hub 在本机未安装对应 Agent 时仍能查询已归档及远程会话，并让默认日期范围随当天日期滚动。产品站新增三语使用指南，重新整理安装、会话搜索和多机工作流的介绍。 (#696–#701)

### 问题修复

- 根据支持的 Agent 目录与显式 `--agent` 选择构建 Hub 查询范围，不再依赖本地来源目录。恢复项目与 Dashboard 中已归档及远程 Agent 的可见性，同时恢复已有的全范围统计查询路径。 (#696)
- 未配置明确结束日期时，按当前本地日期解析默认的 7/14/30/90 天范围。长期运行的服务器不再让界面停留在启动时的旧范围，显式固定日期范围保持不变。 (#700)

### 文档

- 新增英文、中文、日文使用指南，覆盖安装、会话搜索、局域网访问、Hub/Worker 配置、后台服务和 token/费用解读，并提供导航与相关文章。 (#697)
- 重新设计产品落地页，提供更清楚的产品导览、交互预览、统一的明暗主题和响应式导航。完善历史存储说明与搜索元数据，记录安装命令复制及外链访问事件。 (#698, #699)

### 构建

- 移除已完成迁移的对照测试与重复断言。Linux 运行完整 Rust 测试，macOS/Windows 运行平台相关子集，四个目标均保留原生构建、进程契约、打包和安装检查。 (#701)

## [1.2.6] - 2026-10-03

本补丁减少 Worker 采集与上传历史时的空等，展示重采集任务的触发原因和扫描进度，并保留上传确认、失败退避与持久化队列。 (#694)

### 性能

- 收到匹配的上传确认后立即发送下一条，不再在每次请求之间固定等待 100 毫秒。保留单个上传在途、心跳、正常退出与失败退避。 (#694)
- 历史未扫完时连续执行有界扫描轮次；全部采集完成或有 Agent 报错时，仍保留每轮五秒的间隔。扫描提速可能暂时增加队列占用。 (#694)

### 新功能

- 展示重采集由手动操作、Hub 数据恢复还是 Worker 替换触发。显示一个待完成 Agent 已提交的来源项计数，隐藏过期或任务不匹配的上报，旧 Worker 继续显示待完成 Agent。扫描与等待上传确认仍为两个阶段。 (#694)

## [1.2.5] - 2026-10-03

本补丁修复 Hub 在待完成的恢复过程中再次变更后，Worker 因过期恢复状态持续暂停同步、重启后仍无法恢复的问题，并保留已排队的会话内容。 (#692)

### 问题修复

- 收到 `HUB_EPOCH_CHANGED` 恢复冲突时，使用待完成恢复的代际重新握手，核实 Hub 身份后更新恢复状态。原子替换过期恢复流，保留排队内容和最初的前序流标识，兼容先前恢复已被接受但确认响应丢失的情况。 (#692)

## [1.2.4] - 2026-10-03

本补丁改善中文搜索，让消息搜索结果直接定位到命中位置，并为长对话提供分页加载、清楚的加载进度和来源信息。同时减少本地历史与 Hub/Worker 同步中的重复读取、消息写入和临时内存占用。 (#676–#690)

### 新功能

- 打开消息搜索结果时定位到首条命中消息，重新加载链接后保留定位。说明当前搜索范围、时间范围和最多展示 50 个会话的限制。 (#681, #682)
- 在搜索结果和会话详情中标明来源机器，展示最后确认的同步时间与采集状态，并说明复制的恢复命令应在哪台机器运行。 (#683)
- 长对话分页加载，接近底部时自动获取下一页，提供失败重试和顶部“加载全部消息”操作。保留阅读位置，自动加载至搜索目标，复制 Markdown 和查看收据时获取完整内容。 (#684, #690)

### 问题修复

- 支持在连续中文文本中匹配子串，包括短词、引号短语和中英文混合查询，同时保留筛选与片段高亮。 (#680)
- 在大型文档索引和维护后释放 SQLite 保留的索引分配，元数据更新时不再对未变的标题重复建索引。 (#676)

### 性能

- 减少 Hub 接收快照时的输入副本，将 Worker 快照流式序列化到上传分块，降低临时内存占用，并保留哈希校验、重试和持久化队列行为。 (#677, #687)
- 优先复用保留的会话与项目列表分页，避免重建列表。统计仅读取所请求会话的数据，全局 Dashboard 统计仅在 Dashboard 页面请求。 (#678, #679)
- 准备时间线时复用未变消息的摘要，会话更新时保留 SQLite 中未变的消息行。会话聚合与全文搜索文档仍按需重建。 (#685, #686)
- 避免为已分配的 Codex 用量反复扫描历史，仅在标题与单条消息匹配无法提供结果时生成整段会话的回退片段。 (#688, #689)

## [1.2.3] - 2026-10-01

本补丁通过 Markdown 表格、更清楚的 Code Mode 输出、Codex 线程摘录与问答改善会话回放，同时修复打开旧 Codex 对话会改变记录活动时间的问题。 (#671–#674)

### 新功能

- 展示 Codex 线程中的用户消息与最终回复，支持展开更多轮次，按需查看活动和原始输出。将解码后的线程调用与各自结果匹配，并在异步问题中展示记录的用户回答。 (#672)
- 为 DeepChat、Codex 和 Pi 的 Code Mode 按原顺序展示文本与图片、可用的描述，以及支持完整复制的可展开源码。保留失败详情，并展示记录的 Pi 执行耗时与内部调用失败。 (#673, #674)

### 问题修复

- Codex 活动时间仅随对话、用量及受支持的轮次生命周期记录推进。打开旧对话或追加设置等元数据不再将其移入最近活动；下次扫描会修正缓存时间。 (#671)
- 正确匹配 Codex 工具完成事件、空输出、脚本失败及让出执行的脚本，保留重复输出，不将问题已受理视作用户回答。通过更新解析器刷新已有 Codex 缓存。 (#672, #673)
- 将 Agent 回复中的 GFM 表格渲染为表格，并将宽表格的滚动限制在消息区域内。 (#674)

## [1.2.2] - 2026-10-01

本补丁减少大型本地和 Hub 历史库的 Dashboard 加载工作，完善加载诊断，并让 npm 发布等待平台包通过可用性校验。 (#666–#669)

### 性能

- 为会话元数据、用量和用户活动增加覆盖索引。解析收藏时仅读取被收藏的会话，避免页面加载期间读取整个历史库。 (#669)

### 问题修复

- 初次加载耗时统计包含项目、Dashboard 和收藏，并记录相关加载失败。增加查询阶段耗时，便于排查缓慢的项目和 Dashboard 响应。 (#669)

### 构建

- 先发布全部缺失的 npm 平台包，轮询校验精确版本元数据与 tarball 完整性，再发布主包。每个发布阶段最多等待五分钟，重跑时安全跳过内容一致的已有版本。 (#666)
- 更新 React Query、Astro、Vite、Vitest、覆盖率工具、Turbo、Prettier 与 Astro 格式化插件。 (#667, #668)

## [1.2.1] - 2026-09-29

本补丁修复会话消息计数变化、可回放消息未变时的 Worker 同步问题。 (#664)

### 问题修复

- Hub 接受消息计数发生变化的纯元数据更新，避免不必要的 `SNAPSHOT_REQUIRED` 拒绝阻塞上传队列。同步保存最新计数，并保留已有消息和搜索内容。 (#664)

## [1.2.0] - 2026-09-29

本版本新增自托管 Hub/Worker 部署，支持汇总多台机器的 AI 编码历史，提供按来源浏览、配对引导、采集健康状态和持久化重采集任务，并统一本地数据目录、增加原生安装渠道。 (#651–#662)

### 新功能

- 新增只负责查询的 Hub 与独立 Worker，支持来源筛选、按来源隔离会话身份、离线上传队列，以及 macOS、Linux、Windows 的用户级后台服务命令。保留单机模式。 (#653)
- 引导同机、可信局域网和公网 HTTPS Hub 的 Worker 配对。展示采集健康状态、队列、各 Agent 错误与处理建议，并标明过期上报。 (#659, #661)
- 按 Agent 范围排队重采集，取消尚未派发的任务，分页查看任务历史。替换 Worker 时保留原来源身份、归档会话、收藏、别名和项目分组。 (#660, #662)
- 将数据库、模型价格缓存和日志统一存放到 `~/.codesesh/`，支持从旧目录迁移。 (#651)
- 新增 curl 安装、Homebrew tap 和 Scoop bucket 支持，以及发布校验文件生成和分发同步。 (#652)

### 问题修复

- Worker 重启后保留进度，正常退出时释放活动租约。扫描不再占用同步循环，避免阻塞心跳和已有队列上传。 (#654, #655, #658)
- 后台服务输出明确区分标准输出/错误日志与结构化应用日志。 (#657)

### 兼容性

- 本地 API 认证改为通过 `--auth` 显式开启；`--remote-access` 仍强制认证。未开启本地认证时，同机其他用户和进程可以访问已索引会话及写入 API。 (#656)
- 会话缓存升级至 schema 36，用户状态升级至 schema 4。旧目录迁移需要确认，非交互升级使用 `--migrate-data`。回退旧版本前需恢复完整的升级前备份。 (#651, #653)
- Worker 会向你配置的 Hub 上传会话正文和元数据，不传输附件或来源文件。公网 Worker 连接要求 HTTPS；可信本机和局域网 HTTP 连接仍需配对凭据。 (#653, #661)

## [1.1.1] - 2026-09-27

本版本为会话收据增加模型与用量明细，支持导出完整 PNG，并减少恢复缓存会话列表时读取的元数据。 (#648, #649)

### 新功能

- 按模型与供应商展示收据用量和费用，区分未缓存输入、输出、缓存读取与缓存写入。标记估算费用，无法提供的明细保留为未知，不显示为零。 (#648)
- 为收据加入 CodeSesh 品牌标识，支持导出完整 PNG，包含超出抽屉可见区域的内容。 (#648)

### 性能

- 将会话头元数据与定价元数据分开存储，使启动快照仅读取恢复会话列表所需的字段。 (#649)

### 兼容性

- 会话缓存升级至 schema 35。schema 34 原地迁移，无需重建消息或 FTS；使用 schema 34 的旧版本无法打开升级后的缓存。 (#649)

### 构建

- 在 mise 中固定 Rust 1.90.0，并启用 Mr. Boxington 管理工具链。 (#647)

## [1.1.0] - 2026-09-26

本版本将 CodeSesh 后端切换为内嵌 Web UI 的 Rust 原生程序，使模型价格更新不再阻塞会话加载，并减少启动快照的解码工作。 (#636, #643, #644, #645)

### 新功能

- 使用 Rust 原生 CLI 与服务替换 Node.js 后端，保留全部 13 个 Agent 集成、会话搜索与回放、Dashboard、书签、别名及实时更新。 (#636)
- 新增内嵌 Web 资源的独立原生发行包。npm 启动器选择对应平台包，并转发参数、信号与退出状态。 (#636)

### 性能

- 从缓存恢复会话元数据，分批扫描历史，通过持久化 checkpoint 和增量来源指纹复用已完成的工作。 (#636)
- 模型价格变化时，使用缓存用量重新计算估算费用，无需重新读取来源会话；无关模型的价格变化不再使会话扫描失效。 (#643, #644)
- 在后台刷新模型价格，下载缓慢或失败不再阻塞服务启动与会话加载。 (#644)
- 启动快照解码跳过未使用的元数据，并增加启动阶段耗时记录，便于诊断。 (#645)

### 兼容性

- 原生目标为 macOS arm64/x64、Linux x64 GNU（glibc 2.35+）与 Windows x64。独立可执行文件不依赖 Node.js；npm 启动器需要 Node.js 22+。暂不支持更旧 glibc、musl 或 Linux arm64。 (#636)
- 保留本地缓存与用户状态迁移支持。旧 Node 后端已移除，锁定的参考包仅用于兼容性测试。 (#636)

### 构建

- 在 CI 与 tag 触发的发布工作流中加入原生制品打包、内嵌 Web 验证、平台安装 smoke 与制品集合检查。 (#636)
- 升级 HMAC、SHA-2、Base64、Zstandard、React Query 及开发依赖。 (#637, #639, #640, #641, #642)

## [1.0.12] - 2026-09-24

本版本在保留 V1 支持的基础上新增 OpenCode V2 会话历史，采用会话用量避免重复计算 fork 复制的历史，在源数据库路径变化后刷新缓存，并升级 workspace 依赖。 (#631, #632, #633, #634)

### 新功能

- 基于 `2.0.15` 数据结构支持 OpenCode V2 历史，包含按序消息回放、思考、工具结果、附件引用、子会话与上下文压缩记录。Shell 命令和编辑差异沿用现有工具视图，恢复命令仍为 `opencode -s <sessionId>`。 (#633)
- 支持通过 `OPENCODE_DB` 指定 OpenCode 数据库，相对路径基于 `XDG_DATA_HOME/opencode`，默认目录为 `~/.local/share/opencode`。数据库与 WAL 变化会刷新会话详情和搜索，包含消息修改与删除。 (#633)
- OpenCode V2 用量与费用采用会话累计值，避免重复计入 fork 复制的历史或子会话用量。保留明确的零费用；消息用量无法可靠对应会话总量时，不展示模型分摊。 (#633)

### 问题修复

- 源数据库路径变化后刷新数据库会话缓存，即使所选数据库早于上次扫描也会重新读取，使缓存历史与当前数据源保持一致。 (#634)

### 兼容性

- 保留 OpenCode V1 支持，只读访问 V2 数据库。V1 到 V2 迁移未完成或数据无法读取时，报告扫描失败并保留已有缓存。V2 兼容以 `2.0.15` 数据结构为基线，通过构造的 SQLite 样本验证，暂不支持旧开发版数据结构。 (#633)

### 构建

- 升级 React Query、Astro、Hugeicons 与 Node.js 类型定义。 (#631)
- 升级 Turbo、ESLint、Astro lint 与格式化插件、Prettier 及 shadcn lint 规则。 (#632)

## [1.0.11] - 2026-09-21

本版本修复按 Ctrl+C 退出、取消后台任务时误报会话刷新或历史补扫失败的问题。

### 问题修复

- 将扫描与搜索索引 Worker 的正常关闭识别为取消操作，避免误报 `Session refresh failed`、`Backfill failed` 或发布失败。正在执行及排队的任务仍会结束，已有会话快照保持不变，真正的失败仍正常报告。

## [1.0.10] - 2026-09-21

本版本新增 MiniMax Code 会话历史支持，包含会话树、思考、工具详情、用量统计与恢复命令，并缩小产品站移动端首屏插图的高度。 (#627, #628)

### 新功能

- 支持读取 MiniMax Code CLI 0.4.12 的 `v2/sqlite/runtime-state.sqlite`，包含父子会话、消息回放、思考、工具详情、模型用量与费用。恢复命令使用 `mcode --session <sessionId>`。 (#627)
- 默认依次查找 `~/.minimax`、`~/.minimax-code`，选择首个存在数据库的目录；自定义数据目录中，`MINIMAX_DATA_DIR` 优先于 `MAVIS_DATA_DIR`。刷新会识别消息修改和删除，不限于新增消息。 (#627)

### 问题修复

- 检测 MiniMax Code 通过持续打开的文件句柄写入数据库与 WAL 的变化，使目录监听遗漏写入时仍能自动刷新。 (#627)
- 缩小产品站移动端首屏插图的高度，为页面内容留出更多空间。 (#628)

### 兼容性

- MiniMax Code 支持以 CLI 0.4.12 为基线。暂不支持旧 ledger 布局，Desktop 兼容性未验证，媒体仅保留可用引用。 (#627)

## [1.0.9] - 2026-09-19

本版本新增 DeepChat 与 Cherry Studio 会话支持，改善会话阅读布局与小额费用显示，清理数据目录切换后残留的 Claude Code 缓存记录，并新增英文、中文、日文会话历史指南。 (#619, #622, #623, #624, #625)

### 新功能

- 支持从 DeepChat 新版未加密的 `app_db/agent.db` 读取原生及 ACP 会话，包含消息回放、用量统计与实时更新。可通过 `DEEPCHAT_USER_DATA_DIR` 指定数据目录。 (#622)
- 支持从 Cherry Studio 2.x 的 `Data/cherrystudio.sqlite` 读取 Agent 会话及普通助手聊天的当前分支，保留 Agent 工作目录与已存储的消息用量。可通过 `CHERRYSTUDIO_USER_DATA_DIR` 指定数据目录。 (#624)

### 问题修复

- 在刷新和重新加载时移除当前数据目录之外的 Claude Code 缓存会话，不删除原始会话文件。 (#623)
- 改善密集会话的阅读布局：增加日期分隔，允许消息元信息与工具名称换行，在较窄屏幕使用筛选抽屉，并同步产品站演示的响应式布局。 (#619)
- 将不足一美分的正数费用显示为 `<$0.01`，费用图表刻度保留小数，不再取整为美元。 (#619)

### 兼容性

- DeepChat 暂不支持旧版 `chat.db` 与 SQLCipher 加密库。Cherry Studio 仅支持 2.x，暂不支持旧版 `agents.db` 与独立子 Agent 会话树。两项集成均不提供恢复会话命令，也不跨 Agent 去重。 (#622, #624)

### 构建

- 升级 workspace 依赖、pnpm 至 12.4.2，以及 `pnpm/action-setup` 至 6.1.0。 (#620, #621)
- 对 Web 启用主题颜色与类名 lint 检查。 (#618)

### 文档

- 新增英文、中文、日文指南，说明如何定位、搜索与回放本地 Claude Code 和 Codex 历史，排查会话缺失，并解释存储范围。 (#625)

## [1.0.8] - 2026-09-13

本版本在概览与项目 Dashboard 中新增模型 Token 占比，使模型用量统计与所选日期范围一致；统一导航悬停反馈，更新产品站天体视觉，并优化页面资源加载。 (#610, #611, #613, #614, #616)

### 新功能

- 在概览与项目 Dashboard 中展示各模型的 Token 总量和百分比，包含缓存 Token，支持指针与键盘交互。 (#616)
- 为应用侧边栏、分段控件和产品站导航加入一致的动态悬停反馈。 (#611)
- 更新产品站交互式地球及其他天体的表面纹理与材质。 (#610)

### 性能

- 按需加载 Agent 介绍页面，减少 Web 应用首屏加载工作。 (#614)
- 为带内容指纹的产品站资源启用长期缓存，预加载首页主视觉，并避免重复加载 Cloudflare 统计脚本。 (#613)

### 问题修复

- 模型 Token 聚合遵循 Dashboard 所选日期范围，不再计入完整会话中范围外的用量。 (#616)

### 构建

- 升级 workspace 依赖，并让 workspace 安装过程能够使用 node-gyp。 (#614)
- 引入经过审查的 anti-slop lint 规则，并调整源码与测试数据以符合规则。 (#612)
- 清除产品站剪贴板 API 的弃用提示，保留复制回退逻辑。 (#615)

## [1.0.7] - 2026-09-08

本版本在 Overview 概览面板中上线活跃时段分布图（Active Hours），按时段直观展示全天的 AI 交互节奏与活跃频次；加固了实时会话更新与断线重连后的状态恢复机制；使加载失败的会话详情保持可重试；在重叠更新后及时刷新聚合指标；在实时同步中完整保留会话别名并适时失效陈旧视图；在启动时充分利用用户活跃度数据库索引加速计算；并升级 pnpm 至 12.3.4。

### 新功能

- 在 Overview 概览面板新增活跃时段分布图（Active Hours），按一日时段分组，并结合活动频次气泡展示全天的交互分布。 (#598, #603)

### 性能

- 在启动扫描时充分利用用户活跃度数据库索引，加速初始仪表盘指标计算。 (#604)

### 问题修复

- 完善实时会话更新异常与 SSE 重连后的状态恢复机制，保障长连接实时同步的稳定可靠。 (#601, #607)
- 保持不可用会话详情的可重试状态，使临时读取失败无需刷新页面即可重新拉取。 (#606)
- 在发生重叠更新后主动刷新概览聚合指标，防止计数指标陈旧。 (#605)
- 在实时更新中完整保留自定义会话别名，并适时失效共享别名视图，防止别名展示陈旧。 (#599, #600)

### 构建

- 升级 pnpm 至 12.3.4。 (#597)

## [1.0.6] - 2026-09-05

本版本为 Web 产品界面提供完整的英文、简体中文与日文三语本地化支持，支持持久化语言偏好；从 models.dev 获取并缓存最新模型定价以保证成本估算准确；全新改版产品落地页并上线三语产品更新日志；大幅优化全量分析数据读取与会话树遍历性能，忽略 Cursor 共享内存变更以减少无效刷新；加固后台静默刷新、图表 Tooltip、分页快照保留及书签实时同步。

### 新功能

- Web 产品界面完整支持简体中文、英文和日文三语国际化，默认跟随浏览器语言，支持持久化偏好设置，并本地化工具回退输出与会话摘要标签。 (#588)
- 接入 models.dev 模型定价数据并在扫描前自动刷新缓存，提供更及时的模型成本估算。 (#581)
- 全面改版产品落地页，引入交互式 WebGL 会话地球与模块艺术背景，并正式上线中英日三语产品更新日志。 (#568, #569, #572)

### 性能

- 为消息用量查询建立数据库索引，并在 API 路由间共享全时间范围成本事实，大幅加快全历史分析接口的响应速度。 (#586)
- 忽略 Cursor 共享内存文件监听事件，跳过无变更的全量扫描发布，消除冗余的会话刷新开销。 (#587)
- 跳过不必要的会话窗口树遍历，并在树遍历过程中对共享祖先节点仅访问一次。 (#584, #585)
- 改用边界前缀匹配解析模型定价，加快模型价格解析效率。 (#583)

### 问题修复

- 修复 Dashboard 图表 Tooltip：将每日用量 Tooltip 限制在图表可视范围内，并为 Agent 分布图补充 Tooltip 展示。 (#595)
- 抑制不必要的后台刷新通知，使后台自动同步保持安静。 (#582)
- 在分页请求间保留快照一致性，避免翻页时数据产生视图漂移。 (#580)
- 在实时同步时刷新书签视图，并保留已确认的书签写入，防止并发或时钟错位导致丢失。 (#577, #579)
- 显式上报书签存储读取失败，避免错误被静默吞掉。 (#578)

### 重构

- 清理废弃代码与多余封装：移除未使用的 UI 工具函数、路由解码包装、文件分类包装、扫描进度格式化工具、Codex 文本处理及路径提取工具。 (#589, #590, #591, #592, #593, #594)

### 构建

- 升级 pnpm 至 11.25.0，升级 Vitest 至 5。 (#575, #576)
- 升级生产依赖 `hono` 至 4.13.5、`@tanstack/react-query` 至 5.102.8、`react-router-dom` 至 7.18.3、`astro` 至 7.2.9、`vite` 至 8.2.2 与 `open` 至 11.0.2。 (#571)
- 升级开发依赖 `oxfmt` 至 0.65.0、`oxlint` 至 1.80.0、`turbo` 至 2.10.12 与 `typescript-eslint` 至 8.68.0。 (#573)
- 升级 GitHub Action `softprops/action-gh-release` 至 3.0.3。 (#570)

### 文档

- 刷新 Agent 指南与开发规范文档。 (#574)

## [1.0.5] - 2026-08-31

本版本支持从操作菜单一键将完整会话复制为 Markdown，产品落地页接入 Umami 统计；刷新时避免全量重建全文搜索索引，冷会话详情移入后台 Worker 异步加载，加固本地诊断日志与请求关联；并大幅提升 Web 端的实时会话与项目状态一致性。

### 新功能

- 支持从 Web 会话操作菜单和侧边栏将完整会话一键复制为 Markdown。 (#547)
- 产品落地页接入 Umami 统计分析。 (#546)

### 性能

- 增量刷新仅更新发生变更的文档，避免全量重建 FTS 搜索索引，并保持发布进度计数准确。 (#566)
- 将冷会话详情加载移入后台独立 Worker，避免阻塞主流程。 (#540)
- 搜索索引维护调度器中复用会话查找结果，消除冗余查询。 (#544)

### 诊断与日志

- 加固本地诊断日志系统：限制内存与磁盘诊断大小、进程退出前排空日志、支持请求与诊断事件关联，并在 Worker 中保留上下文与排空日志。 (#557)

### 问题修复

- 修复 Claude Code 适配器中子会话丢失父级引用的问题。 (#565)
- 在并发更新时协同刷新活跃项目查询，并将恢复限制在活动时间窗内。 (#564)
- 从单一快照中读取缓存的会话详情，避免并发读取导致的数据不一致。 (#563)
- 修复在过滤条件下新会话消息偶发不可见的问题，确保新会话内容正常展示。 (#562)
- 在搜索、会话过滤及文件活动查询中完整保留实例作用域（query scope）。 (#561)
- 在跨代刷新中保持定价快照 identity 一致。 (#560)
- 对齐并记录 Claude Code 最终请求的 Token 与用量统计，即使无可见内容也保留用量数据。 (#559)
- 仅在持久化写入成功后发布刷新状态，避免实时状态与存储脱节。 (#548)
- 统一 CLI 与 Web 界面中日历天（Calendar Day）时间范围语义与边界计算。 (#549)
- 在重新加载及初始获取期间保留实时更新事件，防止状态被覆盖或丢失。 (#541, #550)
- 在 Web UI 中显式暴露不完整的会话加载状态。 (#542)
- 收到实时事件时及时刷新当前活跃的 Dashboard 作用域。 (#543)
- 解耦会话就绪状态与统计数据计算，避免聚合指标延迟阻塞会话界面的可用性。 (#545)

### 重构

- 按资源领域拆分 CLI API 处理器（会话、Dashboard、Agent 目录、搜索、书签与客户端日志）。 (#552)
- 统一 Agent 基类中的会话源解析逻辑，移除各子类的重复实现。 (#555)
- 在 discovery 扫描中集中管理刷新提交（refresh commits）规划。 (#553)
- 拆分 Web 壳层渲染职责，按路由作用域隔离 Model 与状态。 (#551, #554)
- 将 Web API 客户端与访问上下文和 telemetry 绑定。 (#556)

### 构建

- 移除 Web 端未使用的 PostCSS 依赖。 (#558)
- 升级生产依赖 `@hugeicons/react` 至 1.1.10、`@tanstack/react-query` 至 5.102.1。 (#538)
- 升级开发依赖 `eslint` 至 10.9.0。 (#539)

## [1.0.4] - 2026-08-24

本版本新增日语产品落地页，为环回 API 加入认证并收紧可信代理部署约束；扫描发布与缓存迁移会保留最后一次正确状态，同时减少大规模历史下的索引与渲染工作。本版本也收敛了 core 运行时与 contract API；使用 `@codesesh/core` 的调用方应检查下方兼容性说明。

### 新功能

- 新增完整的日语产品落地页，并集中管理多语言落地页内容。 (#485)
- 暴露扫描流水线耗时与发布阶段，使长时间刷新能够报告有意义的进度。 (#507)

### 安全

- 为环回 API 请求加入认证，并覆盖打包制品的冒烟检查。 (#437)
- 将 `--trust-proxy` 限制为环回 `--host` 与 HTTPS `--public-url` 的组合，防止可信代理后的服务被不安全地直接暴露。 (#438)
- 会话头在进入 browser-safe contract 前统一清理。 (#515)

### 问题修复

- Agent 不可用、变更检查失败、部分回填失败、I/O 失败或发布失败时保留最后一次已提交的扫描状态与刷新基线；刷新检查仅在发布成功后提交。 (#426, #427, #428, #433, #460, #462, #473, #477, #496, #508, #528, #533)
- 让缓存 schema 变更显式且失败安全；移除过时 SQLite 表时不再备份，统一会话行删除，并将临时发布载荷与持久数据库分离。 (#467, #492, #495, #497, #517, #535, #536)
- 修正 Codex Token 统计、Grok 消息分组、Kimi Code 会话头扫描与文件操作分类。 (#461, #509, #510, #512)
- Project Identity 变化后重新索引会话，统一 Dashboard 日期解析，并隔离并发定价缺失捕获的上下文。 (#475, #516, #529)
- 在并发或尾随更新后保持 Web 聚合、项目、别名与书签一致；复用 Dashboard 查询数据，并暴露资源和项目重新加载失败。 (#434, #435, #436, #493, #531, #532)
- 单次 `--json` 路径会在退出前关闭 Worker 与 SQLite 连接。 (#466)

### 性能

- 复用已解析的 Agent 元数据与物化会话数据，简化搜索新鲜度检查，并新增覆盖索引，使未变化的历史不再重读转录正文。 (#468, #507)
- 限制 Project Identity 工作量、SSE 连接数、项目分页、时间线渲染与大内容渲染；同时索引子会话查找并释放非活动投影。 (#439, #440, #443, #444, #445, #446)
- 批量失效会话详情查询，并直接从活动时间窗推导会话请求，减少 Web 端重复查询与刷新。 (#520, #526)
- 将发布载荷暂存在 SQLite 临时 schema 中，使中断的发布无法留下数 GB 的持久副本。 (#467)

### 兼容性

- `--trust-proxy` 现在要求环回 `--host` 与 HTTPS `--public-url`。 (#438)
- `@codesesh/core` 包根入口仅保留一次性扫描能力，原先聚合所有运行时能力的入口已替换为按领域划分的 runtime 子路径。 (#491, #534)
- 会话身份仅通过结构化 reference 暴露；`SessionsUpdatedEvent` 改用 `newSessionRefs`；文件系统数据源改由 `sessionSourceAccess.synchronize` 同步。 (#494, #519, #521)
- `loadCachedSessions` 已替换为返回显式结果的 `readCachedSessions`，调用方必须处理该结果。 (#496)

### 重构

- 将 Agent 记录转换、缓存 schema、搜索索引、扫描规划、同步收尾、Web 会话状态、时间线行为与产品演示场景拆分为职责集中的模块。 (#463, #464, #469, #470, #471, #472, #476, #478, #479, #480, #481, #483, #484, #498, #499, #500, #501, #503, #504, #506, #522, #524, #525, #527, #530)
- 集中管理 Agent 目录、会话 reference key、smart tag 策略与文件数据源能力，并移除生产代码的循环依赖。 (#457, #458, #459, #482, #502, #503, #518)

### 构建

- 升级生产与开发依赖，集中共享依赖版本，维持 Node 22 类型契约，并在 Node 22.0.0 上验证 CLI。 (#448, #449, #450, #451, #452, #453, #487, #489, #490)

### 文档

- 修正文档中的仓库路径，并更新实时运行时、扫描、缓存与 SQLite 架构说明。 (#455, #456)

## [1.0.3] - 2026-08-16

本版本将 Dashboard 与项目统计的用量归属到每条消息的时间而非整个会话，避免扫描、缓存与 CLI 的失败静默劣化已发布状态，并消除 Agent 解析、缓存查询与 Web 渲染中的重复工作。

### 问题修复

- 用量、Token 与成本按每条消息的时间归属，而非按会话归属，跨多天的会话不再被整体计入其中一天。 (#424)
- Agent 适配器不再把数据库读取失败伪装成空会话列表，并为所有扫描步骤统一错误分类。 (#416)
- 数据库变更基线仅在扫描成功后提交，扫描中断不再把已变更的数据源标记为已处理。 (#398)
- 保留已提交的部分扫描结果，并在扫描状态中暴露部分完成的结果。 (#382)
- 扫描 Worker 不可用时保留扫描状态，写入失败时保留缓存基线。 (#380, #381)
- 在全新缓存上记录全量同步完成、清理孤儿缓存表，并把缓存标记与持久化失败上报给 CLI，不再静默继续。 (#396, #399, #404)
- 索引批次遇到非致命任务继续推进，隔离监听器分发失败，限制 smart-tag Worker 生命周期，并加固回填探测、定时刷新与关停路径上的未处理 Promise 拒绝。 (#397, #402, #403, #405)
- 会话签名覆盖全部字段，仅元数据变化也能被检测到；归一化环境变量指定的数据根目录，同时保持绝对路径原样。 (#390, #409)
- 状态写入时拒绝未知 Agent。 (#406)
- 加固环回场景下的 Project Identity 解析，归一化 Windows 作用域路径，并处理格式异常的历史会话。 (#379)
- Web UI 区分会话与项目的加载失败，并加固重试、菜单与无效路由。 (#393, #412)
- 消息折叠块支持键盘访问，会话详情的落地 Agent 面板统一实现。 (#395)

### 安全

- 启动日志改为记录解析后的具名参数而非原始 argv，避免日志链路中唯一未脱敏的出口捕获后续可能携带凭据的参数。 (#417)

### 性能

- Dashboard 模型成本改为从会话级 rollup 表聚合，并跨请求缓存 Dashboard 存储聚合结果。 (#385, #408)
- 会话按裸活动时间建立索引，并复用快照会话树。 (#388, #407)
- 基于持久化的游标哈希链流式读取缓存消息后缀，不再重读整份转录。 (#386)
- 按文件指纹缓存 Codex thread 元数据与子会话最终消息，并避免 Kimi 详情转录的重复读取。 (#383, #384, #401)
- 构建转录时直接跟踪 part 类型，不再重复扫描。 (#420)
- 会话详情的身份解析移出事件循环。 (#400)
- 通过局部化搜索输入与侧栏选择状态、拆分实时投影，减少实时会话的渲染工作。 (#394)
- 交互式收据仅重绘，不再重建其模拟状态。 (#421)

### 重构

- 拆分 API handler 为职责单一的模块，并抽出 CLI 状态上报与索引发布逻辑。 (#422, #423)
- 将四处漂移的 Agent 时间戳解析统一为共享工具。 (#410)
- 共享 Agent 工具参数解析器，并集中会话 slug 生成。 (#389, #391)
- 收敛 contract 的变更边界，为持久化变更命名，并隔离测试夹具。 (#392)
- 清理 core 公共导出入口中的死导出。 (#419)

### 测试

- 补齐 Web API 客户端、主题引导与服务降级重试的覆盖缺口。 (#413)
- 防护会话树标题的 HTML 注入。 (#411)
- 为搜索的消息扫描权衡建立基准测试。 (#387)

### 构建

- 修补 nanoid，统一 workspace 中的 `@types/node`，并将落地页统计 Token 改为从环境变量读取。 (#418)
- 新增独立的 typecheck 任务，把 bundle 测试从默认套件中拆出，取消被覆盖的 CI 运行并缓存 Playwright。 (#414)

### 文档

- 在 `AGENTS.md` 中补充验证命令，并记录依赖决策。 (#415, #418)

### Changelog Detail

- #424 fix(analytics): attribute usage by message time @xingkaixin
- #423 refactor(cli): Extract status reporter and index publisher @xingkaixin
- #422 refactor(api): Split handlers into focused modules @xingkaixin
- #421 perf(web): Repaint receipt without rebuilding the sim @xingkaixin
- #420 perf(agents): Track part kinds instead of rescanning @xingkaixin
- #419 chore(core): Prune dead exports from the public barrel @xingkaixin
- #418 chore(deps): dependency and manifest hygiene @xingkaixin
- #417 chore(cli): Log parsed startup flags instead of argv @xingkaixin
- #416 refactor(agents): codify the adapter error taxonomy and stop masking db failures @xingkaixin
- #415 docs: Add verification commands to AGENTS.md @xingkaixin
- #414 chore: tighten the DX feedback loops (typecheck task, bundle-test split, CI concurrency) @xingkaixin
- #413 test: close the coverage gaps around the api client, theme bootstrap, and degraded-server retry @xingkaixin
- #412 fix(web): robustness details across retry, menus, and dead-end routes @xingkaixin
- #411 test(web): Guard tree titles against HTML injection @xingkaixin
- #410 refactor(agents): unify the four drifted timestamp parsers @xingkaixin
- #409 fix(discovery): normalize env data-root overrides @xingkaixin
- #408 perf(cache): aggregate dashboard model cost from a per-session rollup @xingkaixin
- #407 perf(cache): index sessions by bare activity time @xingkaixin
- #406 fix(api): Reject unknown agents on state writes @xingkaixin
- #405 fix(cli): Continue index batch past non-fatal jobs @xingkaixin
- #404 fix(cache): surface cache marker write and read failures @xingkaixin
- #403 fix(cli): Isolate listener fan-out failures @xingkaixin
- #402 fix(discovery): Bound smart-tag worker lifecycle @xingkaixin
- #401 perf(codex): Cache thread meta by file fingerprint @xingkaixin
- #400 fix(api): resolve session-detail identity off the event loop @xingkaixin
- #399 fix(cache): Record full-sync completion on fresh cache @xingkaixin
- #398 fix(agents): commit database change baseline only after the scan succeeds @xingkaixin
- #397 fix(cli): harden unhandled rejection paths @xingkaixin
- #396 fix(cache): Clear orphaned cache tables @xingkaixin
- #395 fix(web): align detail landing interactions @xingkaixin
- #394 refactor(web): reduce live session render work @xingkaixin
- #393 fix(web): distinguish API load failures @xingkaixin
- #392 refactor(contract): narrow change seams @xingkaixin
- #391 refactor(agents): share tool argument parser @xingkaixin
- #390 fix(discovery): cover session signature fields @xingkaixin
- #389 refactor(agents): centralize session slugs @xingkaixin
- #388 fix(api): reuse snapshot session trees @xingkaixin
- #387 perf(search): benchmark message scan tradeoffs @xingkaixin
- #386 fix(discovery): stream cached message suffixes @xingkaixin
- #385 fix(api): cache dashboard storage aggregates @xingkaixin
- #384 fix(codex): cache child final messages @xingkaixin
- #383 Avoid duplicate Kimi detail transcript reads @xingkaixin
- #382 Fix committed partial scan status @xingkaixin
- #381 Fix cache persistence baseline handling @xingkaixin
- #380 fix(scan): preserve state on worker unavailability @xingkaixin
- #379 fix(projects): harden loopback identity resolution @xingkaixin

## [1.0.2] - 2026-08-14

本版本新增 DeepSeek Harness (DSH)，成为第十个受支持的 Agent。

### 新功能

- 在 macOS、Linux 与 Windows 上从 `DSH_HOME/sessions`（默认 `~/.dsh`）发现并读取 DeepSeek Harness 会话，逐帧解码其多帧 Zstandard 日志且不写入原始文件；读取压缩日志需要 Node `^22.19.0 || >=24.0.0` 提供的原生 Zstandard 解码器。 (#377)
- 注册 DSH 及其工具展示策略，编辑卡片优先使用 DSH 随工具结果附带的上下文 hunk；因其启动器接受 profile 相关参数，未声明 resume 命令。 (#377)

### 文档

- 在 README、架构文档与产品落地页中列出 DSH。 (#377)

### Changelog Detail

- #377 feat: support DeepSeek Harness session discovery @xingkaixin

## [1.0.1] - 2026-08-13

本版本强化扫描、缓存与同步链路在部分失败或中断场景下的正确性，修补远程访问与浏览器安全缺口，消除大规模历史下的启动与渲染瓶颈，并重新设计 Dashboard 图表。

### 新功能

- 基于统一的方块画布图元重新设计 Dashboard 图表：每日用量以 Token 堆叠柱加成本面积呈现，Agent 使用柱状图，模型成本使用环形图；移除与项目页重复的项目排行卡片。 (#303)
- 新增基于游标的会话快照分页 API，并在 Web UI 中按页渐进加载。 (#355)
- 实时会话详情改为增量流式更新，不再整体刷新会话。 (#357)

### 安全

- 新增 Content-Security-Policy 及其他浏览器安全响应头，并将主题引导脚本移出内联脚本。 (#345)
- 环回代理强制要求认证，校验环回请求来源，并在远程与环回传输上拒绝跨站写入。 (#279, #293, #308, #315, #344)
- 扫描时不再跟随符号链接的会话文件与 Cursor 链接工作区目录。 (#343)
- 收敛 CLI 输出中的凭据与路径暴露。 (#353)
- 强化 CI 供应链管控，并在发布前校验已发布的 npm 制品。 (#288, #347)

### 性能

- 将孤儿缓存清理延后到索引写入阶段，消除启动延迟。 (#371)
- 跨请求复用 SQLite 连接、刷新缓存快照、搜索索引 Worker 与分析用会话树。 (#354, #356, #360, #361)
- 从缓存直接推导恢复后的会话顺序，并在扫描间保留 Claude Code 子会话索引。 (#362, #363)
- 限制近期会话搜索、单会话消息 FTS 查询、OpenCode 关联会话查询、Cursor composer 扫描缓存以及实时链路中的扫描状态推送规模。 (#284, #285, #286, #299, #359)
- 通过缓存转录渲染结果与节流实时聚合刷新，稳定 Web 渲染热点路径。 (#357, #358)
- 将大规模搜索索引积压按持久化分块预处理，并在全量重扫中复用缓存的 smart tag。 (#305, #326)

### 问题修复

- 将全历史维护与发布解耦，后台索引不再阻塞可见会话状态。 (#374)
- 在部分、失败或中断的扫描下保持已发布状态正确：仅发布持久化状态、原子提交、保留部分快照事实与失败扫描结果，以及保留扫描窗口外的缓存。 (#275, #277, #294, #295, #296, #334)
- 源解析失败时保留会话，并终止启动重扫与 Codex 源失败的永久循环。 (#278, #324, #326)
- 会话详情发布改为原子操作，并为持久化详情与派生投影加上版本，使过期缓存可自愈。 (#276, #282, #290, #333)
- 修正成本与定价：跨 Agent 修复缺失定价、统一 Worker 定价代际、保留过期定价缓存、定价到达后重新解析缓存会话头、将 Codex 溢出用量归属到模型，并在搜索中使用包含子会话的成本。 (#304, #307, #316, #325, #327, #330, #337)
- 修复 Cursor、Codex、Claude Code、Kimi、Kimi-Code、Grok、Pi 与 OpenCode 的解析问题，涵盖 composer 会话 ID、会话元数据模型、超大 rollout 头、时间戳偏移、后代会话统计，以及无可见内容的会话与空本地命令。 (#281, #329, #335, #336, #339, #372, #373)
- 统一会话层级的消费方，并去重会话树路由键。 (#280, #338)
- 让实时更新保持在当前时间窗内，并释放已删除的兜底会话树。 (#298, #339)
- 校验并拒绝非法的会话查询参数与倒置或格式错误的日期区间。 (#297, #321, #340)
- 让 Web 各页面从失败中恢复，暴露持续断连与详情流失败，并保留侧栏键盘选择。 (#340, #341, #342)
- 修复 Dashboard 图表交互：限制入场动画进度、停止静止时的画布循环、去重悬停更新并恢复键盘访问。 (#311, #312, #313, #314)
- 恢复被拒绝的扫描 Worker 队列，保持回填队列推进，持久化回填检查点，在存在 SSE 连接时限时关停，并串行化 Worker 日志写入。 (#309, #310, #318, #328)
- 归一化 Project Identity 输入，保留数据库扫描窗口，并保留缓存中被省略的会话元数据。 (#317, #331, #332)

### 构建

- 在类型层强制 Node 22 运行时表面，约束 `apps/www` 的 Astro 源码质量，并将工具文件、根目录源码与 Agent 适配器纳入质量门禁覆盖。 (#289, #292, #319, #367, #369)
- Bundle 测试前强制先构建 Web，并默认发现新增的 e2e 用例。 (#323, #368)
- 升级 `actions/checkout`、`actions/upload-artifact`、`actions/download-artifact`、`pnpm/action-setup` 与 `softprops/action-gh-release`。 (#348, #349, #350, #351, #352)
- 移除未使用的图表依赖。 (#322)

### 文档

- 从 `engines` 推导 Node 基线，约束仓库事实一致性与必需 CI 检查清单，刷新并门禁化 Agent 映射，并补充远程访问安全、缓存连接生命周期与扫描同步接缝的文档。 (#291, #293, #302, #320, #354, #370)

### Changelog Detail

- #375 refactor(sqlite): remove duplicate message FTS @xingkaixin
- #374 fix: decouple full-history maintenance from publishing @xingkaixin
- #352 build(deps): bump actions/download-artifact from 4.3.0 to 8.0.1 @dependabot
- #351 build(deps): bump actions/checkout from 4.4.0 to 7.0.1 @dependabot
- #350 build(deps): bump actions/upload-artifact from 4.6.2 to 7.0.1 @dependabot
- #349 build(deps): bump pnpm/action-setup from 4.3.0 to 6.0.10 @dependabot
- #348 build(deps): bump softprops/action-gh-release from 2.6.2 to 3.0.2 @dependabot
- #371 Fix startup delays caused by cache cleanup @xingkaixin
- #372 fix(grok): filter sessions without visible messages @xingkaixin
- #373 fix(claude): filter empty local commands @xingkaixin
- #370 docs: enforce Node and CI facts @xingkaixin
- #369 chore(ci): close quality gate blind spots @xingkaixin
- #368 fix(ci): require web build for bundle tests @xingkaixin
- #367 test: cover agent adapters and route recovery @xingkaixin
- #366 refactor: consolidate shared failure and tool logic @xingkaixin
- #365 test(web): characterize tool strategies @xingkaixin
- #364 refactor(cache): unify search index planning @xingkaixin
- #363 perf(claudecode): preserve valid child index @xingkaixin
- #362 perf(cache): derive restored session order @xingkaixin
- #361 perf(analytics): reuse session trees per request @xingkaixin
- #360 perf(cli): reuse search index worker @xingkaixin
- #359 fix(cursor): bound composer scan cache @xingkaixin
- #358 perf(web): stabilize render hot paths @xingkaixin
- #357 perf(web): stream incremental live session updates @xingkaixin
- #356 perf(cli): reuse refresh cache snapshots @xingkaixin
- #355 feat(api): paginate session snapshots @xingkaixin
- #354 refactor(cache): reuse SQLite connections @xingkaixin
- #353 fix(cli): minimize credential and path exposure @xingkaixin
- #347 chore(ci): harden supply chain controls @xingkaixin
- #346 refactor(search): return structured highlights @xingkaixin
- #345 Add CSP and browser security headers @xingkaixin
- #344 fix(server): guard remote writes from cross-site requests @xingkaixin
- #343 Block agent scans from following symlinks @xingkaixin
- #342 fix(web): preserve sidebar keyboard selection @xingkaixin
- #341 Fix web failure recovery paths @xingkaixin
- #340 fix: harden API and bookmark edge cases @xingkaixin
- #339 fix: harden scan and index pipelines @xingkaixin
- #338 fix(session-tree): deduplicate route keys @xingkaixin
- #337 fix: preserve accurate cost sources @xingkaixin
- #336 fix: stabilize Cursor session parsing @xingkaixin
- #335 fix: harden Codex and Claude session parsing @xingkaixin
- #334 fix: preserve sync state after cache read failures @xingkaixin
- #333 fix: make session detail publication atomic @xingkaixin
- #332 fix(core): normalize project identity inputs @xingkaixin
- #331 fix: preserve database scan windows @xingkaixin
- #330 fix(search): preserve ranking and inclusive cost @xingkaixin
- #329 fix(core): correct Kimi session facts @xingkaixin
- #328 fix(cli): recover rejected scan queues @xingkaixin
- #327 fix(core): preserve stale pricing caches @xingkaixin
- #326 fix(cli): stop permanent startup rescan loop for SQLite-backed agents @xingkaixin
- #325 fix(core): attribute surplus codex usage to models in cost breakdown @xingkaixin
- #324 fix(core): stop permanent codex source-failure loop on startup @xingkaixin
- #323 test(e2e): discover new specs by default @xingkaixin
- #322 chore(web): remove unused chart dependencies @xingkaixin
- #321 fix(api): reject invalid date filters @xingkaixin
- #320 docs: refresh and gate agent map @xingkaixin
- #319 chore(quality): cover root source files @xingkaixin
- #318 fix(logging): serialize worker log writes @xingkaixin
- #317 fix(cache): preserve omitted session metadata @xingkaixin
- #316 fix: keep worker pricing generations consistent @xingkaixin
- #315 fix(cli): reject cross-site loopback writes @xingkaixin
- #314 fix(web): deduplicate bar chart hover updates @xingkaixin
- #313 fix(web): stop resting canvas chart loops @xingkaixin
- #312 fix(web): restore chart keyboard access @xingkaixin
- #311 fix(web): bound bar chart stagger progress @xingkaixin
- #310 fix(cli): persist backfill checkpoints @xingkaixin
- #309 fix(cli): bound shutdown with active SSE @xingkaixin
- #308 fix(cli): allow proxy authority on loopback @xingkaixin
- #307 fix(core): heal missing pricing across agents @xingkaixin
- #306 fix(core): isolate pre-staged session heads @xingkaixin
- #304 fix(core): re-parse cached session heads once missing model pricing arrives @xingkaixin
- #305 fix(core): pre-stage large search-index backlogs in durable chunks @xingkaixin
- #303 Redesign the dashboard charts @xingkaixin
- #302 refactor: centralize session source synchronization @xingkaixin
- #301 test(coverage): validate critical owners @xingkaixin
- #300 refactor(bookmarks): store reference facts @xingkaixin
- #299 fix: bound OpenCode related session scans @xingkaixin
- #298 fix: keep live updates inside the active window @xingkaixin
- #297 fix: validate session query parameters @xingkaixin
- #296 fix: preserve failed scan outcomes @xingkaixin
- #295 fix(sync): commit durable publications atomically @xingkaixin
- #294 fix(sync): preserve partial scan history @xingkaixin
- #293 fix(cli): require auth for loopback proxies @xingkaixin
- #292 build(www): enforce Astro source quality @xingkaixin
- #291 docs: enforce repository fact consistency @xingkaixin
- #290 fix(cache): preserve migration invariants @xingkaixin
- #289 build(types): enforce Node 22 runtime surface @xingkaixin
- #288 ci(release): verify the published npm artifact @xingkaixin
- #287 refactor(cli): retain scan worker baselines @xingkaixin
- #286 perf(core): bound recent session search @xingkaixin
- #285 Bound scan status delivery across the live pipeline @xingkaixin
- #284 Bound message FTS lookup per candidate session @xingkaixin
- #283 Refactor backfill lifecycle into explicit attempts @xingkaixin
- #282 fix(core): version persisted derived projections @xingkaixin
- #281 fix(core): align Kimi-Code source activity @xingkaixin
- #280 fix: unify session hierarchy consumers @xingkaixin
- #279 fix(cli): enforce loopback request authority @xingkaixin
- #278 fix: retain sessions when source parsing fails @xingkaixin
- #277 fix: preserve cache outside windowed scans @xingkaixin
- #276 fix(cache): version session detail projections @xingkaixin
- #275 fix(sync): reject non-durable checkpoints @xingkaixin
- #274 fix(core): keep session head stats local @xingkaixin

## [1.0.0] - 2026-08-07

本次大版本重建 CodeSesh 控制台与产品体验，新增 Grok 会话支持，并强化并发索引稳定性，推动项目进入 1.0 阶段。

### 新功能

- 新增 Grok 会话发现、ACP 转录重建、用量与成本记录、恢复命令，以及文件、终端和网页工具的语义化展示。 (#265)
- 围绕全局与项目 Dashboard 重建控制台，支持可比较与自定义日期范围、包含子会话的会话树指标、按模型成本、项目排行和趋势。 (#266)
- 新增以项目为中心的导航、原位展开的子会话时间线，以及会话阅读器中的两级内容与工具筛选。 (#266)
- 使用与控制台一致的视觉系统重设计双语产品站，新增响应式交互产品演示，并刷新 SEO、AEO、社交分享及面向 AI 的元数据。 (#267, #269)
- 在项目排行中以紧凑且无障碍的 Agent 图标替代 Agent 名称。 (#272)

### 破坏性变更

- 移除 `DashboardAggregate.dailyTokenActivity` 与 `DailyTokenBucket`；Token 明细现通过 `DashboardDailyBucket` 并入 `DashboardAggregate.dailyActivity`。Dashboard 总量现包含所有后代会话，而会话数仅统计顶层会话树，不再重复计算已挂载的子会话。 (#266)

### 问题修复

- 让侧栏选择保持唯一并与当前路由同步，避免键盘导航保留或重新打开过期选择。 (#268)
- 通过避免重复写入 schema、立即获取写事务并优先设置 busy timeout，消除并发缓存写入时的 SQLite 锁与快照失败。 (#270)
- 修正侧栏折叠与展开图标的方向。 (#270)

### 构建

- 更新工作区依赖，并调整构建、worker 与端到端配置，以适配当前 pnpm、Astro、Vite、SQLite、Hono 和 Playwright 版本。 (#271)

### Changelog Detail

- #272 feat(web): show only project agent logos @xingkaixin
- #271 chore(deps): update workspace dependencies @xingkaixin
- #270 fix: eliminate SQLite busy failures and swap sidebar toggle icons @xingkaixin
- #269 feat(www): redesign product landing page @xingkaixin
- #268 fix(web): prevent duplicate session selection @xingkaixin
- #267 feat(www): align landing with interactive console UI @xingkaixin
- #266 feat(web): rebuild the UI against the redesign prototype @xingkaixin
- fix: relocate agent-skills ignore entries to standard section @xingkaixin
- #265 feat(core): support Grok sessions @xingkaixin

## [0.19.0] - 2026-08-02

本版本将子 Agent 会话纳入嵌套会话树，新增 Kimi-Code 支持，并让大规模或中断的扫描能够续跑，同时改善长标题浏览与子 Agent 详情展示。

### 新功能

- 新增 Kimi-Code 会话发现、解析、工具展示和注册。 (#259)
- 新增嵌套会话树，保留父子关系，并为 ZCode、Codex 和 Claude Code 聚合子 Agent 的 Token 统计。 (#256, #257, #263)
- 新增带检查点的可恢复全历史索引，以分批回填和持久化扫描进度支持中断后继续。 (#260)

### 问题修复

- 在父会话详情中展示 Codex 子 Agent 的最终输出，并在父文件缺失时让 Claude 子会话继续作为根会话可见。 (#258, #263)
- 扫描期间保持时间窗外会话与 Agent 可用，并修正中断刷新时的扫描收尾和进度状态。 (#260)
- 让长会话标题平滑滚动，并在侧栏中保留父会话操作。 (#261, #262)

### 性能

- 每轮仅索引一次 Codex 子 Agent 文件，只重新解析变化源及受影响的父会话，并将大型搜索索引同步拆成可恢复的分批提交。 (#260)

### Changelog Detail

- #263 feat(core): support Claude Code subagents @xingkaixin
- #262 fix(web): keep session title scrolling readable @xingkaixin
- #261 feat(web): improve long session title behavior @xingkaixin
- #260 feat: add nested session trees and resumable scans @xingkaixin
- #259 feat(kimi-code): add Kimi-Code session support @xingkaixin
- #258 fix(core): surface Codex subagent output @xingkaixin
- #257 feat(core): fold Codex subagent sessions into parent @xingkaixin
- #256 feat(core): fold ZCode subagent sessions into parent @xingkaixin

## [0.18.0] - 2026-07-30

本版本保护远程与本地会话数据，避免失败或不完整的扫描破坏已发布状态，并消除大规模会话历史中的主要加载与渲染瓶颈。

### 新功能

- 新增加密远程访问，支持直接终止 TLS 和可信代理传输校验。 (#240)

### 安全

- 升级 Hono 服务并固定静态文件服务根目录边界，修复 Windows 静态路径遍历。 (#231)
- 阻止转录内容发起跨源媒体请求，并限制内联媒体载荷大小。 (#237)
- 将会话数据库、sidecar、备份和日志限制为仅所有者可访问。 (#249)

### 问题修复

- 仅在持久化与搜索索引成功后发布会话更新；Agent 扫描失败或暂时不可用时保留现有会话。 (#230, #238)
- 在文件指纹与监听中检测 WAL 模式的数据库提交。 (#239)
- 在路由、API 请求和 CLI 启动 URL 中完整保留不透明会话 ID。 (#233)
- 以日历日定义 Dashboard 时间窗口，正确处理夏令时切换。 (#234)
- 按不同会话限制文件活动结果，并让 Markdown 搜索高亮与当前查询保持同步。 (#235, #236)
- 让定价刷新具备原子性、时间边界和可取消能力，并在一次扫描代际内保持一致。 (#250)
- 稳定会话时间轴布局与详情查询，合并实时更新并批量流式传输详情，避免渲染和加载卡顿。 (#254)

### 性能

- 以摊销常数时间分配冲突的侧栏路径，并在线性单次扫描中读取 Cursor bubble。 (#232, #241)
- 以对数时间索引虚拟时间轴高度。 (#242)
- 按需加载路由界面与语法高亮，将初始 JavaScript 的 gzip 体积从 459 KB 降至 259 KB。 (#243)
- 通过单次查询读取会话全部部件，并将 Web 转录缓存限制为当前详情与最近两个详情。 (#247, #248)

### 重构

- 在共享契约中集中项目身份类型、键与比较逻辑。 (#252)

### 构建

- 新增发布预检，在发布前校验 tag 与所有带版本 manifest 的一致性。 (#244)
- 以跨平台脚本替代依赖 shell 的清理命令，并在 CI 的每种操作系统上验证清理后重新构建。 (#246)
- 在 CI 中新增结构化性能增长率门禁。 (#253)

### 文档

- 明确 `--json` 导出的是会话索引，而不是完整转录备份。 (#245)
- 将 PRD 明确为项目初始文档，并链接当前架构事实来源。 (#251)
- 记录性能保障的分层策略。 (#253)

### Changelog Detail

- #254 fix(web): prevent session timeline rendering and loading stalls @xingkaixin
- #253 chore(perf): gate performance structurally, not by wall-clock @xingkaixin
- #252 refactor: give project identity one owner @xingkaixin
- #251 docs: stop the PRD from describing a deleted architecture @xingkaixin
- #250 fix: make pricing refreshes deterministic @xingkaixin
- #249 fix: keep session storage and logs owner-only @xingkaixin
- #248 perf(web): bound how many transcripts the cache retains @xingkaixin
- #247 perf(core): read a session's parts in one query @xingkaixin
- #246 chore: make pnpm clean work on Windows @xingkaixin
- #245 docs: describe --json as a session index @xingkaixin
- #244 chore: verify release versions before publishing @xingkaixin
- #243 perf: load route surfaces on demand @xingkaixin
- #242 perf(web): index virtual list heights logarithmically @xingkaixin
- #241 perf: read Cursor bubbles once per scan @xingkaixin
- #240 feat: encrypt remote access transport @xingkaixin
- #239 fix: detect WAL-mode database commits @xingkaixin
- #238 fix: never read a failed database scan as an empty agent @xingkaixin
- #237 fix: keep transcript media local @xingkaixin
- #236 fix(web): render search highlights through the markdown tree @xingkaixin
- #235 fix(core): limit file activity search by session, not row @xingkaixin
- #234 fix: define dashboard windows in calendar days @xingkaixin
- #233 fix: carry opaque session ids through routes and the API @xingkaixin
- #232 perf(web): allocate sidebar paths in amortized constant time @xingkaixin
- #231 fix: close the Windows static path traversal @xingkaixin
- #230 fix: gate session publication on successful persistence @xingkaixin

## [0.17.0] - 2026-07-27

本版本强化大规模历史在扫描、API 与会话时间轴上的性能，修复可能导致会话丢失或过期的实时扫描与缓存正确性问题，并围绕显式会话引用与集中化 Agent 能力重构领域契约。

### 性能

- 以流式方式读取 Agent 转录，并在单次扫描中解析 Pi 会话，避免整文件载入内存；将 Kimi 源枚举与转录读取路径解耦。 (#190, #192, #193)
- 缓存会话别名读模型与快照聚合 API 响应，并优化会话详情载荷。 (#196, #214, #215)
- 合并各 Agent 的实时会话分片时不再全量重排；复用 CLI 刷新 worker 并返回增量 delta。 (#197, #209)
- 虚拟化 Web 会话时间轴，改善长历史滚动体验。 (#213)

### 问题修复

- 以线性时间组装跨块的长 JSONL 记录。 (#191)
- 停止删除落在当前扫描窗口之外的已缓存会话。 (#198)
- 在 Web 导航中保留会话引用身份；统一实时缓存失效与跨源搜索筛选。 (#200, #201, #202)
- 统一会话发布提交，并将数据库刷新扫描卸载到 worker，保持 CLI 事件循环响应。 (#203, #208)
- 缓存会话索引快照，并在滚动时复用已渲染的消息 Markdown。 (#211, #212)
- 在 API 中区分别名校验错误。 (#226)
- 避免启动时阻塞于消息迁移，并跳过打开数据库时昂贵的 FTS 完整性检查。 (#227, #228)

### 重构

- 显式建模会话引用，规范化消息部件与公共领域术语。 (#216, #217, #218, #219)
- 集中 Agent 能力、文件源与会话监听计划；共享单次源变更检测。 (#194, #204, #220, #221)
- 物化会话详情，收窄缓存 schema 边界，并移除缓存影子写入。 (#205, #206, #210)
- 统一 Web 会话详情模型并共享文件工具策略；将 Web 与产品站图标从 Lucide 迁移到 Hugeicons。 (#199, #207, #224)
- 拆分 API handler 与 AgentSyncEngine 职责；收紧 core 公共导出。 (#195, #223, #225)

### 文档

- 刷新扫描与缓存架构文档。 (#222)

### Changelog Detail

- #228 fix(cache): avoid startup FTS integrity checks @xingkaixin
- #227 fix(cache): avoid blocking startup on message migration @xingkaixin
- #226 fix(api): distinguish alias validation errors @xingkaixin
- #225 refactor(core): tighten public exports @xingkaixin
- #224 refactor(web): share file tool strategies @xingkaixin
- #223 refactor(cli): split AgentSyncEngine responsibilities @xingkaixin
- #222 docs: refresh scanning architecture @xingkaixin
- #221 refactor(agents)!: centralize agent capabilities @xingkaixin
- #220 refactor(agents): centralize file sources @xingkaixin
- #219 refactor(domain)!: align public terminology @xingkaixin
- #218 refactor(contract)!: normalize message parts @xingkaixin
- #217 refactor(contract)!: unify session references @xingkaixin
- #216 refactor: model session references explicitly @xingkaixin
- #215 perf: optimize session detail responses @xingkaixin
- #214 perf(api): cache snapshot aggregate responses @xingkaixin
- #213 perf(web): virtualize session timeline @xingkaixin
- #212 fix(web): reuse message markdown while scrolling @xingkaixin
- #211 fix(core): cache session index snapshots @xingkaixin
- #210 refactor(core): remove cache shadow writes @xingkaixin
- #209 perf(cli): reuse refresh workers and return deltas @xingkaixin
- #208 fix(cli): offload database refresh scans @xingkaixin
- #207 refactor(web): unify session detail model @xingkaixin
- #206 refactor(core): materialize session details @xingkaixin
- #205 refactor(core): narrow cache schema boundary @xingkaixin
- #204 refactor(agents): own session watch plans @xingkaixin
- #203 fix(cli): unify session publication commits @xingkaixin
- #202 fix(web): unify live cache invalidation @xingkaixin
- #201 fix(search): unify cross-source filters @xingkaixin
- #200 fix(web): preserve session reference identity @xingkaixin
- #199 refactor(icons): migrate web and www from lucide to hugeicons @xingkaixin
- #198 fix(agents): stop deleting cached sessions outside the scan window @xingkaixin
- #197 perf(live): merge per-agent session shards instead of re-sorting @xingkaixin
- #196 perf(api): cache the session alias read model @xingkaixin
- #195 refactor(api): split handlers into parsing, aliases and analytics @xingkaixin
- #194 refactor(agents): share one source change-detection pass @xingkaixin
- #193 perf(agents): stream transcripts instead of loading whole files @xingkaixin
- #192 perf(pi): parse session files in one streaming pass @xingkaixin
- #191 fix(jsonl): assemble long records in linear time @xingkaixin
- #190 perf(kimi): keep source enumeration off transcripts @xingkaixin

## [0.16.0] - 2026-07-23

本版本为 Web 应用与产品站新增可持久化的浅色、深色和跟随系统主题，提升实时会话正确性与大规模历史数据性能，并强化诊断能力、无障碍体验和生产质量门禁。

### 新功能

- 为 Web 应用与产品站新增浅色、深色和跟随系统主题控制，包括偏好持久化、适配主题的 Agent 图标、代码高亮和工具输出颜色。 (#178, #179, #180)
- 持久化带版本管理的应用外壳 UI 偏好。 (#159)
- 新增 Core 诊断通道和 CLI 日志桥接，让此前静默的适配器、缓存、JSONL 与 SQLite 故障可观测。 (#160)
- 重新设计产品落地页，优化信息区块、布局与无障碍语义。
- 通过共享 token 和 transition 统一 Web 交互动效。 (#170)

### 问题修复

- 实时扫描时刷新已变化的会话详情，避免当前打开的会话继续显示过期内容。 (#184)
- 将 head cache 初始化与搜索索引完整性解耦，并避免每次打开数据库都重写状态 schema。 (#161, #165)
- 基于 Base UI 重建侧栏会话操作菜单，并改进扫描状态与复制反馈的辅助技术播报。 (#172, #173)
- 恢复产品展示弹窗标签，并隔离端到端测试中的可变 fixture。 (#157, #181)

### 性能

- 消除扫描热路径中的重复枚举、文件 stat 与解析，缓存事件路径签名和项目身份，并直接匹配别名以避免重新执行完整搜索。 (#162, #163, #164, #166)
- 虚拟化大型扁平会话列表，修正分组会话排序，压缩 API 响应，并使用 `IntersectionObserver` 跟踪时间轴锚点。 (#167, #168)
- 优化产品站以获得满分 Lighthouse 指标，并将生产分析脚本与本地、预览构建隔离。 (#188)

### 无障碍

- 改进表单错误关联、跳转链接与标题层级、时间轴点击目标尺寸、数字可读性和侧栏交互语义。 (#171, #174, #175)

### 重构

- 在适配器解析边界校验外部数据，并通过漂移报告统一字段收窄。 (#176, #177)
- 将 Web surface 色彩集中为主题 token，以声明式路由匹配替代 pathname 解析，并使用 TanStack Query 统一远程状态。 (#156, #158, #169)

### 测试

- 扩展运行计划、语义化工具输出、实时刷新和跨 Agent 聚合覆盖，改进端到端失败诊断，并将覆盖率门禁扩展到全部生产源码。 (#182, #183, #185, #186, #187)

### Changelog Detail

- #188 perf(www): achieve perfect Lighthouse scores @xingkaixin
- #187 test(e2e): cover cross-agent aggregation @xingkaixin
- #186 test(e2e): improve failure diagnostics @xingkaixin
- #185 test(cli): cover runtime plan @xingkaixin
- #184 fix(live): refresh changed session details @xingkaixin
- #183 test(web): cover semantic tool outputs @xingkaixin
- #182 test(coverage): gate all production source @xingkaixin
- #181 fix(e2e): isolate mutable fixtures @xingkaixin
- #180 fix: adapt agent icons and tool output colors to dark mode @xingkaixin
- #179 feat(www): add dark mode to landing page @xingkaixin
- #178 feat(web): add dark mode with theme toggle @xingkaixin
- #177 refactor(core): unify field narrowing via narrowField @xingkaixin
- #176 refactor: validate external data at adapter parse boundaries @xingkaixin
- #175 chore(web): widen timeline hit targets to 24px @xingkaixin
- #174 chore(web): fix form error wiring, skip link, heading levels @xingkaixin
- #173 fix(web): rebuild sidebar session menu on Base UI Menu @xingkaixin
- #172 fix(web): announce scan status and copy feedback politely @xingkaixin
- #171 chore(web): enable tabular figures in console mono @xingkaixin
- #170 feat(web): unify motion tokens and interaction transitions @xingkaixin
- #169 refactor(web): consolidate surface colors into tokens @xingkaixin
- #168 perf(web): track timeline anchors with IntersectionObserver @xingkaixin
- #167 perf: sidebar scalability — list virtualization, sort fix, API compression @xingkaixin
- #166 perf(core): cache project identity per process with TTL @xingkaixin
- #165 fix: decouple head cache init from search index completeness @xingkaixin
- #164 perf(cli): match aliases directly instead of full re-search @xingkaixin
- #163 perf: cache event-path session signatures per agent @xingkaixin
- #162 perf: eliminate redundant enumeration, stat and parse in scan hot path @xingkaixin
- #161 fix(core): stop rewriting state schema on every db open @xingkaixin
- #160 feat: add core diagnostics channel for silent failures @xingkaixin
- #159 feat(web): persist app shell UI preferences @xingkaixin
- #158 refactor(web): replace pathname parsing with route matches @xingkaixin
- #157 fix(www): restore showcase dialog label @xingkaixin
- #156 refactor(web): unify remote state with TanStack Query @xingkaixin
- feat(www): redesign landing page sections with improved layout and a11y @xingkaixin

## [0.15.0] - 2026-07-20

本版本让会话中的工具调用更易读：将 Codex code-mode 的 exec 调用解码还原为原生工具展示，工具以语义化方式可视化呈现，时间轴还会按活动类型为工具着色。

### 新功能

- 将 Codex code-mode 的 `exec` 工具调用解码还原为原生工具展示（bash、patch、write_stdin、node_repl、subagent、MCP），为 `update_plan`、`web__run` 和 `view_image` 新增专用渲染，把多调用 exec 程序拆分为有序的工具片段，并通过轻量的 pending-reindex 迁移在升级时刷新已缓存的过期 Codex 详情。 (#152)
- 新增语义化工具可视化与 Claude 消息的语义化渲染，同时保留 Claude 工具图片与 task 工具。 (#153)
- 时间轴工具按活动分类着色。 (#154)

### Changelog Detail

- #154 feat: color timeline tools by activity @xingkaixin
- #153 feat: add semantic tool visualizations @xingkaixin
- #152 feat(codex): decode code-mode exec into native tool displays @xingkaixin

## [0.14.0] - 2026-07-18

本版本新增持久化会话别名和交互式时间范围筛选，同时提升导航、动效和搜索回填的可靠性与内存效率，并进一步收敛内部模块边界。

### 新功能

- 新增持久化本地会话别名，并在会话列表、收藏、活动视图、详情和搜索结果中统一展示。 (#132)
- 新增 Web 时间范围预设和自定义日期范围，配合完整历史回填，让 Dashboard、项目、Agent、会话、搜索和实时更新统一遵循所选范围。 (#133)
- 优化导航和临时浮层动效，并支持 reduced motion 偏好。 (#135)

### 问题修复

- 对齐路由派生的导航与搜索上下文状态，取消过期的时间窗口请求，并让滚动时间预设始终保持最新。 (#136, #137, #138)
- 恢复关闭会话操作菜单后的键盘焦点。 (#139)
- 恢复拖拽 receipt 的动效，并以流式方式回填搜索索引，避免将完整历史一次性载入内存。 (#141)

### 文档

- 修正架构与工具链文档偏差。 (#140)

### 重构

- 统一文件型 Agent 的 transcript 组装与扫描收尾，并集中缓存元数据、Agent 注册表元数据和会话归一化的事实来源。 (#143, #144, #145)
- 集中 CLI Agent 同步生命周期、扫描接口和时间窗口解析。 (#146, #147)
- 合并 Web 会话刷新状态，提取应用外壳模型，并在 Core、CLI 和 Web 之间集中 Agent 身份元数据。 (#148, #149, #150)

### 测试

- 扩展 Core、CLI 和 Web 的单元测试覆盖与质量门禁，并为缓存、定价、状态和工具模块增加独立测试 seam。 (#134, #142)

### Changelog Detail

- #150 refactor: centralize agent identity metadata @xingkaixin
- #149 refactor(web): extract app shell models @xingkaixin
- #148 refactor(web): consolidate session data refresh @xingkaixin
- #147 refactor(cli): centralize scan interfaces and time windows @xingkaixin
- #146 refactor(cli): centralize agent sync lifecycle @xingkaixin
- #145 refactor: consolidate core and CLI truth sources @xingkaixin
- #144 refactor(core): centralize scan finalization @xingkaixin
- #143 refactor(core): unify file agent transcript assembly @xingkaixin
- #142 test(core): add per-module test seams @xingkaixin
- #141 fix: restore receipt motion and stream search backfill @xingkaixin
- #140 docs: correct architecture and tooling drift @xingkaixin
- #139 fix(web): restore session menu keyboard focus @xingkaixin
- #138 fix(web): keep rolling time windows current @xingkaixin
- #137 fix(web): cancel stale window data loads @xingkaixin
- #136 fix(web): align route-derived navigation state @xingkaixin
- #135 feat(web): refine navigation and transient motion @xingkaixin
- #134 test: improve unit test coverage @xingkaixin
- #133 feat: add session time range filtering @xingkaixin
- #132 feat: add local session aliases @xingkaixin

## [0.13.0] - 2026-07-12

本版本为长会话增加时间线导航，提升扫描与搜索的可靠性，并强化远程访问安全性和构建校验。

### 新功能

- 新增固定在会话详情顶部的消息时间线，提供 Canvas 绘制的 minimap、视口跟踪以及点击或拖拽导航，方便浏览长会话。 (#101)
- 新增带认证的远程会话访问，安全地将会话服务到本机之外。 (#114)

### 问题修复

- 项目身份同时包含项目类型和项目键，隔离原始键冲突的项目；项目筛选 API 现在必须同时提供两个字段。 (#102)
- 按 Agent 串行执行扫描任务，原子停止搜索 worker，正确收敛提前退出的 worker，清理取消的 SSE 流，并在关闭时停止活动扫描。 (#103, #104, #115, #116, #117)
- 路由变化或刷新后不再提交过期的会话详情响应，并让搜索失败可以恢复。 (#105, #119)
- 为 Dashboard 图表补充键盘访问支持，并处理产品站点的剪贴板失败场景。 (#121, #122)
- 解析 Codex 超过 400 MB 的会话时改为流式读取 JSONL，避免 worker 因内存不足退出。 (#101)
- 优化展示页动效和文案。 (#130)

### 性能

- 批量更新增量搜索索引状态，合并待处理索引任务，文件专属搜索跳过冗余会话查询，并限制 receipt 模拟工作量。 (#107, #108, #112, #129)

### 构建

- 并行安装 TypeScript 7 与 TypeScript 6，并改用 TypeScript 6 生成 Core 声明文件。 (#100)
- 升级依赖和 pnpm 11.11.0，将 Dialog 实现从 Radix UI 迁移到 Base UI，并让 CLI 构建与发布执行类型检查。 (#111, #113)
- 发布后的 CLI 现在要求 Node.js 22 或更高版本。 (#118)

### 重构

- 为 Core、CLI 和 Web 增加浏览器安全的共享 HTTP contract，并集中管理会话搜索语义与会话索引。 (#109, #110, #124)
- 统一详情抽屉行为，移除虚拟列表轮询，明确实时扫描生命周期归属，按路由模块组合 Web 应用，并按职责拆分搜索缓存模块。 (#120, #123, #125, #126, #127)

### 测试

- 修正按包配置的 Vitest 环境，建立网站交互测试覆盖，并在 CI 中为高风险覆盖范围设置门禁。 (#106, #122, #128)

### Changelog Detail

- #130 fix(ui): polish showcase motion and copy @xingkaixin
- #129 perf(web): cap receipt simulation work @xingkaixin
- #128 test(ci): gate high-risk coverage scopes @xingkaixin
- #127 refactor(core): split search cache modules @xingkaixin
- #126 refactor(web): compose app from route modules @xingkaixin
- #125 refactor(cli): deepen live scan lifecycles @xingkaixin
- #124 refactor(core): centralize session indexing @xingkaixin
- #123 refactor(web): remove virtual list polling @xingkaixin
- #122 test(e2e): establish website interaction baseline @xingkaixin
- #121 fix(web): add keyboard access to charts @xingkaixin
- #120 refactor(web): unify detail drawer behavior @xingkaixin
- #119 fix(web): make search failures recoverable @xingkaixin
- #118 chore(cli)!: require Node.js 22 @xingkaixin
- #117 fix(cli): stop active scans on shutdown @xingkaixin
- #116 fix(cli): clean up cancelled SSE streams @xingkaixin
- #115 fix(cli): settle early scan worker exits @xingkaixin
- #114 fix: secure remote access @xingkaixin
- #113 chore(deps): upgrade packages and migrate to base-ui @xingkaixin
- #112 perf(search): skip redundant sessions query for file-only search @xingkaixin
- #111 chore: add type-check gate to cli package @xingkaixin
- #110 refactor: deep session search module @xingkaixin
- #109 refactor: browser-safe HTTP contract module @xingkaixin
- #108 perf(search): coalesce pending index jobs @xingkaixin
- #107 perf(search): batch incremental index state @xingkaixin
- #106 fix(test): honor project Vitest environments @xingkaixin
- #105 fix(web): cancel stale session detail requests @xingkaixin
- #104 fix(live-scan): stop search workers atomically @xingkaixin
- #103 fix(live-scan): serialize agent scan operations @xingkaixin
- #102 fix(projects)!: use composite project identities @xingkaixin
- #101 feat(web): session message timeline with minimap navigation @xingkaixin
- #100 chore: dual-install TypeScript 7 and 6 @xingkaixin

## [0.12.0] - 2026-07-03

本版本重点强化扫描刷新性能、本地服务安全性和 Web 实时更新稳定性，同时继续拆分 Web UI 模块，提升可维护性。

### 问题修复

- 消除扫描卡顿、重复重扫和过期扫描状态：将项目身份收尾移入 refresh worker，缓存 schema 初始化，避免重复 FTS 完整性检查，并对快速变化的会话刷新做节流。 (#98)
- 将增量扫描限制在当前展示时间窗口内，并把全历史对账移入低优先级后台流程，降低大历史记录下的启动和刷新成本。 (#89)
- CLI HTTP 服务默认绑定到 `127.0.0.1`，并新增显式 `--host` 选项用于外部访问，避免未认证的本地会话数据默认暴露到局域网。 (#90)
- Web SSE 连接在关闭或 CLI 重启后会自动重连，包含退避、补齐刷新和持续的重连提示。 (#93)

### 改进

- 使用 Radix Dialog 改进快捷键帮助弹窗的焦点管理、键盘和遮罩关闭、兼容 reduced-motion 的动效，并简化快捷键分组。 (#97)

### 重构

- 提取 Web 数据 hooks、侧边栏、键盘快捷键、会话详情子模块、格式化 helper、API helper 和各 Agent 的工具策略，减小 `App` 与 `SessionDetail` 体积并提升可测试性。 (#74, #75, #76, #77, #78, #79, #80, #81, #83, #84, #85, #86, #87, #91, #92, #94, #95)
- 将 `LiveScanStore` 刷新状态合并为单个 map，并移除 cache/search 中的废弃导出。 (#82, #96)

### 测试

- 补齐 dashboard `SessionStats` fixtures，并扩展扫描行为、Web hooks、API helper 与格式化模块的测试覆盖。 (#88)

### Changelog Detail

- #98 fix: eliminate scan stalls, redundant rescans, and stale scanning status @xingkaixin
- #97 chore(web): polish shortcut help dialog with Radix and motion @xingkaixin
- #96 refactor(cli): consolidate LiveScanStore refresh state into one map @xingkaixin
- #95 refactor(web): split tool-strategy.ts into per-agent files @xingkaixin
- #94 refactor(web): extract AppSidebar, useKeyboardShortcuts, ShortcutHelpDialog from App.tsx @xingkaixin
- #93 fix(web): reconnect SSE stream after it fully closes @xingkaixin
- #92 refactor(web): extract fetchJson helper in api.ts @xingkaixin
- #91 refactor(web): consolidate format helpers into lib/format @xingkaixin
- #90 fix(cli): bind HTTP server to loopback by default @xingkaixin
- #89 fix: bound incremental scans to the display window @xingkaixin
- #88 test(core): complete dashboard SessionStats fixtures @xingkaixin
- #87 refactor(web): extract session-detail-aux from SessionDetail @xingkaixin
- #86 refactor(web): extract message-list virtualization @xingkaixin
- #85 refactor(web): extract message-rendering from SessionDetail @xingkaixin
- #84 refactor(web): extract session-toc from SessionDetail @xingkaixin
- #83 refactor(web): extract file-change-tracker from SessionDetail @xingkaixin
- #82 refactor(core): collapse dead exports in cache/search.ts @xingkaixin
- #81 refactor(web): extract useInitialLoad and useLiveSync @xingkaixin
- #80 refactor(web): extract base data-layer hooks @xingkaixin
- #79 refactor(web): extract dashboard hooks @xingkaixin
- #78 refactor(web): extract useBookmarks hook @xingkaixin
- #77 refactor(web): extract useSessionSearch hook @xingkaixin
- #76 refactor(web): extract useSessionDetail hook @xingkaixin
- #75 refactor(web): extract useScanStatus hook @xingkaixin
- #74 refactor(web): table-dispatch tool strategy @xingkaixin

## [0.11.0] - 2026-06-23

### 新功能

- 新增 ZCode coding agent 支持，包括本地会话发现、OpenCode 兼容 SQLite 解析、实时监听目标、Web UI 图标覆盖和 ZCode 专属工具展示。 (#72)

### 问题修复

- 改进会话详情相关的 Web 布局行为：平板视口下折叠侧栏、覆盖展示 session receipt、在 paint 前测量虚拟行，并让应用侧边栏可折叠。 (#72)

### 重构

- 提取共享 OpenCode SQLite source，让 OpenCode 兼容 Agent 复用同一套解析逻辑，避免适配器重复实现。 (#72)

### Changelog Detail

- #72 feat(agents): add ZCode session support @xingkaixin

## [0.10.0] - 2026-06-22

本版本以内部架构重构为主，覆盖 core、CLI 与 Web，将多个大模块拆分为职责单一的模块，提升可维护性。

### 问题修复

- 恢复 IBM i 平台的递归文件监听支持，让该平台上的实时会话刷新重新可用。 (#70)
- 修正产品落地页 SEO/AEO 元数据中的不一致。 (#57)

### 文档

- 将 `llms-full.txt` 的构建要求同步为 Node 24 与 pnpm 11.5.1。 (#68)

### 重构

- 重塑 Agent 适配器 seam，集中变更检测逻辑。 (#58)
- 缓存模块按职责拆分，并收敛共享的扫描编排 helper。 (#59, #60)
- 从 `LiveScanStore` 提取 `SessionWatcher` 深模块，并将 Dashboard 聚合下沉到 core。 (#61, #62)
- 拆分 Web 端 `App` 与 `SessionDetail`，抽出工具归一化、路径提取、diff、文件变更、工具策略等纯逻辑模块与子组件。 (#63, #64, #65, #66, #67)

### 测试

- 将项目身份测试与宿主 `/tmp` 上的 manifest 隔离。 (#69)

### Changelog Detail

- #70 fix(watcher): restore ibmi recursive watch support @xingkaixin
- #69 test: isolate project identity from host /tmp manifests @xingkaixin
- #68 fix(www): sync llms-full.txt build requirements to Node 24 / pnpm 11.5.1 @xingkaixin
- #67 refactor(web): extract App subcomponents @xingkaixin
- #66 refactor(web): extract App pure logic into lib modules @xingkaixin
- #65 refactor(web): extract tool-strategy module from SessionDetail @xingkaixin
- #64 refactor(web): extract path-extract, diff, file-change modules @xingkaixin
- #63 refactor(web): extract tool-normalize module from SessionDetail @xingkaixin
- #62 refactor(analytics): sink dashboard aggregation to core @xingkaixin
- #61 refactor(cli): extract SessionWatcher deep module from LiveScanStore @xingkaixin
- #60 refactor(scan): converge shared orchestration helpers @xingkaixin
- #59 refactor(cache): split god module by concern @xingkaixin
- #58 refactor(agent): reshape adapter seam for change detection @xingkaixin
- #57 fix(www): correct landing page SEO/AEO inconsistencies @xingkaixin

## [0.9.1] - 2026-06-17

### 新功能

- 会话详情中的恢复命令复制现已支持 Pi，与其他受支持 Agent 一致。 (#55)

### 问题修复

- 对 Claude Code 按请求的 usage 成本去重，避免同一段 usage 重复计入导致 Token 与成本汇总偏高。 (#54)

### Changelog Detail

- #55 feat(resume): add Pi session command @xingkaixin
- #54 fix(claude): dedupe request usage costs @xingkaixin

## [0.9.0] - 2026-06-16

### 新功能

- 新增 Pi coding agent 支持，包括本地会话发现、解析、Agent 注册、图标、CLI 包元数据、README 覆盖和产品落地页文案。 (#49, #52)

### 问题修复

- 当前统计范围内会话数为 0 的 Agent 不再显示，避免未使用或统计期内未活跃的 Agent 干扰 Dashboard 汇总。 (#48)
- 支持在已知会话工作目录时，为各 Agent 的工具展示使用相对文件路径，减少会话详情中的绝对路径噪音。 (#50)
- 会话详情左侧目录筛选改为三态选择，用户可以快速清空当前已选分组，并看到部分选择状态。 (#51)

### Changelog Detail

- #52 feat(www): add Pi to landing page @xingkaixin
- #51 fix(web): add TOC tool filter tristate @xingkaixin
- #50 fix(agent): show relative tool paths @xingkaixin
- #49 feat(agent): add Pi session support @xingkaixin
- #48 fix(api): hide empty agents @xingkaixin

## [0.8.0] - 2026-06-05

### 新功能

- Web UI 新增可选的 React 渲染 profiler，支持通过 localStorage 开关采集组件渲染耗时、自定义会话详情测量，并可选择记录慢提交事件。 (#45)

### 性能

- 会话详情 receipt 延后渲染，并 memoize 侧边栏与收藏相关 handler，减少重型详情页和会话树渲染工作。 (#45)
- 扩展性能 benchmark 脚本，支持 warm/cold 缓存模式、直接访问或点击导航、代表性目标选择、`--days 0`、React profile 采集和更完整的超时诊断。 (#45)

### 构建

- pnpm 升级到 11.5.1，并在 `mise.toml` 中固定；CI/release workflow 改为使用仓库声明的 package manager 版本。 (#46)
- 更新 CLI、core、Web app、落地页和测试工具链依赖，包括 React、React Router、Hono、better-sqlite3、Tailwind、Vite、Astro、Vitest、Playwright、oxlint 和 Turbo。 (#46)

### Changelog Detail

- #46 build: upgrade dependencies and pnpm @xingkaixin
- #45 feat(perf): add benchmark profiling @xingkaixin

## [0.7.2] - 2026-05-30

### 问题修复

- 启动刷新改为不阻塞服务可用性，后台刷新继续执行时 HTTP 服务可以先启动。 (#42)
- 避免 Codex index 元数据更新触发重复刷新风暴。 (#43)

### 文档

- 增加动态 CodeSesh logo，并更新 README 品牌展示。

### Changelog Detail

- #43 fix(codex): avoid refresh storms from index updates @xingkaixin
- #42 fix: avoid blocking startup refresh @xingkaixin

## [0.7.1] - 2026-05-22

### 问题修复

- 文件活动读取优先使用只读缓存连接，仅在路径筛选需要 FTS 时回退到可写连接。 (#40)

### Changelog Detail

- #40 fix: avoid writable file activity reads @xingkaixin

## [0.7.0] - 2026-05-22

### 新功能

- 会话详情中的恢复命令复制扩展到更多受支持 Agent，不再只覆盖 Claude Code。 (#19)
- Codex scratch chats 会按稳定项目身份聚合，临时 Codex 会话更容易归类浏览。 (#32)
- 改进会话缓存初始化，让 Web UI 启动时更可靠地拿到一致的缓存状态。 (#38)

### 问题修复

- 修复项目身份缓存、实时刷新增量持久化、服务前缓存同步、刷新时项目身份归一化和冷启动会话详情等边界问题。 (#20, #22, #31, #34, #37)
- 修复搜索和文件活动热路径，移除 message match N+1，并优化文件活动检索。 (#23, #24)
- HTTP 端口不可用时新增动态端口 fallback。 (#28)
- 优化 Codex 工具展示，并归一化 namespaced Codex 工具标签。 (#35, #36)

### 性能

- 优化 Dashboard 聚合、会话详情渲染、前端会话派生索引、启动扫描、后续操作热点和启动刷新调度。 (#21, #25, #26, #27, #29, #33)
- 增加会话缓存 fingerprint，减少不必要的缓存刷新。 (#30)

### Changelog Detail

- #38 feat: improve session cache initialization @xingkaixin
- #37 fix: handle cold-start session details @xingkaixin
- #36 fix: improve Codex tool display @xingkaixin
- #35 fix(codex): normalize namespaced tool labels @xingkaixin
- #34 fix(cli): normalize project identity on refresh @xingkaixin
- #33 perf: defer startup refresh @xingkaixin
- #32 [codex] Group Codex scratch chats @xingkaixin
- #31 fix(cli): sync session cache before serving @xingkaixin
- #30 perf: track session cache fingerprints @xingkaixin
- #29 perf: improve startup scan performance @xingkaixin
- #28 fix(cli): add dynamic port fallback @xingkaixin
- #27 perf: fix follow-up performance hotspots @xingkaixin
- #26 perf(web): index app session derivations @xingkaixin
- #25 perf(web): optimize session detail rendering @xingkaixin
- #24 fix: optimize file activity search @xingkaixin
- #23 fix(search): remove message match N+1 @xingkaixin
- #22 fix: persist live refresh incrementally @xingkaixin
- #21 perf: optimize dashboard aggregation @xingkaixin
- #20 fix: cache project scope identity @xingkaixin
- #19 feat(web): add agent resume copy commands @xingkaixin

## [0.6.1] - 2026-05-12

### 问题修复

- 修复基于路径的项目详情路由，项目 route key 现在使用单层编码。 (#18)

### Changelog Detail

- #18 fix(projects): use single route encoding @xingkaixin

## [0.6.0] - 2026-05-12

### 新功能

- 新增项目浏览模式，支持 `/projects` 项目总览、项目级 Dashboard、跨 Agent 项目会话导航，并在路由中保留项目身份。 (#17)
- 新增结构化全局搜索，支持通过查询限定符和界面筛选按 Agent、项目、智能标签、工具、文件活动和成本区间检索。 (#16)
- 新增全局文件活动索引，从工具调用中记录 read、edit、write、delete 事件，并接入搜索和 API 筛选。 (#15)
- 新增 SQLite schema 迁移与备份机制，让本地会话缓存、搜索、收藏和文件活动存储可以随版本演进。 (#9)
- Claude Code 会话详情新增复制恢复命令按钮，可生成兼容 worktree 的 `claude --resume` 命令。 (#6)

### 稳定性

- 统一各 Agent 解析后的内容清理流程，集中处理内部工具和事件噪声。 (#13)
- 规范化会话持久化，补齐结构化会话行、父会话 upsert、项目身份回填和文件活动数据写入。 (#11)
- 强化 LiveScan watcher 刷新链路，并增加非递归监听回退。 (#10)

### 性能

- 优化 FTS 批量同步，按更新规模选择 bulk/incremental 模式，并增强触发器持久性。 (#12)

### 测试

- 新增 Playwright e2e 覆盖和 SQLite 迁移 smoke tests，并提高迁移测试在慢环境中的超时时间。 (#14)

### Changelog Detail

- #17 feat(projects): add project browse mode @xingkaixin
- #16 Add structured global search @xingkaixin
- #15 Add global file activity index @xingkaixin
- #14 Add e2e and migration smoke tests @xingkaixin
- #13 feat(core): unify agent parse cleanup @xingkaixin
- #12 perf(search): optimize FTS bulk sync @xingkaixin
- #11 feat(cache): normalize session persistence @xingkaixin
- #10 refactor: harden livescan watcher @xingkaixin
- #9 feat: Add SQLite migrations and backups @xingkaixin
- #6 feat(web): add copy-resume-command button to Claude Code sidebar @nengqi

## [0.5.0] - 2026-05-02

- feat(core): 增加智能标签分类，覆盖修复、重构、功能开发、测试、文档、规划、Git、构建发布和探索类会话
- feat(core): 增加价格数据、模型别名和成本估算，支持仅记录 Token 用量的会话展示估算成本
- feat(codex): 从 token count 事件中解析模型用量
- feat(web): 增加按项目组织的会话树侧边栏，并支持收藏切换和智能标签筛选
- feat(web): 会话详情页增加交互式 receipt 摘要
- feat(web): 使用 Recharts 优化 Dashboard 图表，并替换工具输出高亮实现
- feat(cli): 增加本地结构化日志、前端 UI 事件日志和性能 benchmark 脚本
- feat(www): 增加 SEO 元数据、Open Graph/Twitter Card、sitemap、robots.txt 和社交预览图
- fix(cli): 发布后的 CLI 继续兼容 Node.js 18，运行时文件监听使用 `chokidar` v4
- test: 增加 live scan store、Kimi 缓存刷新、项目身份、价格估算和文件系统相关测试

## [0.4.1] - 2026-04-24

- fix(cli): 在发布后的 CLI 包中包含 SQLite 运行时依赖
- fix(api): SQLite 状态存储不可用时，收藏接口保持稳定响应

## [0.4.0] - 2026-04-24

- feat(bookmarks): 增加基于 SQLite 持久化的会话收藏，并提供 API 路由与 Web UI 操作
- feat(web): 会话详情目录增加文件变更追踪，支持快速定位读写、编辑、删除等文件操作
- feat(web): Codex patch 查看器支持删除和移动文件操作展示
- feat(web): 增加键盘导航和快捷键面板
- feat(web): Dashboard 增加 Token 与模型分析，并展示 Claude 缓存 Token 指标
- feat(www): 产品落地页增加截图导览、跑马灯展示和可放大预览
- feat(ci): CI 中统一换行符为 LF

## [0.3.0] - 2026-04-21

- feat(core): 会话缓存从 JSON 文件迁移到统一的 SQLite 数据库
- feat(web): 增加基于 SQLite FTS 的会话全文搜索，并在界面中高亮命中片段
- feat(cli): 让实时刷新链路与搜索索引保持同步，确保会话变化后搜索结果及时更新
- docs: 新增 SQLite 存储说明文档，覆盖 schema、索引和数据流
- feat(web): 优化会话详情中的代码格式展示一致性
- docs: 明确时间过滤基于会话活跃时间，而非创建时间

## [0.2.0] - 2026-04-20

- feat(cli): 增加基于文件监听和 SSE 的实时会话刷新
- feat(web): 增加 Dashboard，提供活跃趋势、Agent 分布、最近活动和面包屑导航
- feat(web): 让 Dashboard 与会话列表共享 CLI 时间过滤语义，支持 `--days`、`--from`、`--to`
- feat(core): 优化 Codex 解析与缓存刷新逻辑，增加最近会话重校验
- feat(cli): 服务端保留完整历史数据，同时维持 JSON 输出的时间窗口语义
- fix(api): Dashboard 时间窗口改为基于会话活跃时间统计
- chore: 全量包版本升级到 `0.2.0`，pnpm 升级到 `10.33.0`，并修复跨平台测试路径

## [0.1.5] - 2026-04-16

- fix(cli): 版本号从 `package.json` 动态读取，移除硬编码
- fix(web): 重新构建 web dist，修复页面右上角仍显示 `v0.1.3` 的问题

## [0.1.4] - 2026-04-16

- fix(core): 修复使用缓存扫描结果时未初始化 agent 状态的问题

## [0.1.3] - 2026-04-16

- fix(agents): 过滤 Cursor 中空对话（没有实际消息内容的 composer）
- feat(agents): 为 Claude Code、Codex、Kimi 增加 token 用量追踪
- fix(agents): 优化 Codex 和 Kimi 的时间戳回退逻辑
- feat(web): CLI 输出预览增加带样式的 Agent 状态展示
- feat(web): 构建时从 package.json 注入应用版本号

## [0.1.1] - 2026-04-15

- 修复 Web UI 返回 404 的问题（web dist 路径计算错误）
- 包名从 `agent-lens` 重命名为 `codesesh`

## [0.1.0] - 2025-04-15

- 支持 Claude Code、Cursor、Kimi、Codex、OpenCode 五个 Agent 会话的发现与聚合
- 自动发现本地 Agent 数据目录，零配置启动
- Web UI 统一浏览所有会话，支持按 Agent、目录、时间筛选
- 会话详情页完整回放对话、工具调用、Token 用量和成本
- 缓存 + 增量刷新，秒级启动
