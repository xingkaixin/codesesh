---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: claude-code-token-cost
---

Claude Code 会在 `~/.claude/projects/<项目路径编码>/<session-id>.jsonl` 的每条助手记录里写入 Token 用量，但不会在本地记录实际账单金额。在终端内运行 `/cost` 只能看当前这一次对话的即时统计；要按项目、模型和日期回溯全部历史消耗，运行 `npx codesesh --agent claudecode --days 0`，CodeSesh 会只读解析所有 JSONL（含子 Agent）并按模型单价本地估算成本。

## Claude Code 的 Token 数据记在哪里、怎么去重

CodeSesh 只读扫描 `~/.claude/projects/`（若设置了 `CLAUDE_CONFIG_DIR` 则改为对应根目录），从以下两类 JSONL 文件提取 `message.usage`：

- **主会话记录（`~/.claude/projects/<项目>/<session-id>.jsonl`）：** 每轮助手输出都会附带当前请求的模型名和 Token 字段。
- **子 Agent 与工作流记录（`<session>/subagents/*.jsonl` 与 `subagents/workflows/*/agent-*.jsonl`）：** 子任务产生的消耗单独记录在子文件中，CodeSesh 会把它们解析为子会话，并向上汇总到父会话与所属项目。

Claude Code 在流式输出过程中，同一个 API 请求可能会在 JSONL 里产生多条助手记录。CodeSesh 会按 `requestId`（缺失时回退到 `uuid`）去重，仅保留每个请求的最新用量快照，避免把流式中间分片重复计入总量。同时，对于取消或中断产生的 `<synthetic>` 占位记录和零用量记录，CodeSesh 会自动跳过，不污染模型分布和成本统计。

## 四类 Token、缓存计费与快速模式怎么看

Claude Code 的本地日志通常会记录四类 Token：

- **输入（`input_tokens`）：** 未命中缓存的常规输入 Token。
- **输出（`output_tokens`）：** 模型生成的回复、思考与工具调用参数 Token。
- **缓存读取（`cache_read_input_tokens`）：** 命中 Prompt Cache 的上下文 Token。长会话里上下文会反复发送，因此缓存读取在总 Token 里占比往往最高，但单价远低于常规输入。
- **缓存写入（`cache_creation_input_tokens`）：** 首次写入 Prompt Cache 的 Token。若日志里包含 `ephemeral_5m_input_tokens` 与 `ephemeral_1h_input_tokens` 细分字段，CodeSesh 会区分 5 分钟缓存和 1 小时缓存的不同单价分别估算。

另外，当某次请求开启了快速模式（日志中出现 `usage.speed: "fast"`）时，CodeSesh 会识别该标记并按对应模型的 fast 倍率计算该条请求的估算费用，而不会把它和普通请求混按原价计算。

## 按项目、模型与时间统计 Claude Code 成本

扫描本机所有历史 Claude Code 会话并打开统计总览：

```sh
npx codesesh --agent claudecode --days 0
```

只核算当前 Git 仓库的 Claude Code 消耗：

```sh
npx codesesh --agent claudecode --days 0 --cwd .
```

启动后在本地 Web 界面可以：

- **按日期窗口重算：** 默认展示最近 7 天，切换到 14 天、30 天、90 天、全部时间或自定义日期区间，总览与趋势会即时按本地 SQLite 索引重算。
- **按项目与父子层级汇总：** 在项目视图中直接看每个仓库的 Token 总量、缓存命中和估算费用，展开父会话即可定位是主对话还是某个子 Agent 消耗最高。
- **按模型分布排查：** 快速区分 Opus、Sonnet、Haiku 等不同模型的消耗占比，点击高消耗会话即可进入回放检查是哪几轮工具调用推高了上下文。

## 第三方中转或自定义模型如何设置定价规则

Claude Code 本地日志本身不包含实付金额，因此 CodeSesh 中的 Claude Code 费用全部属于**估算成本**，依赖识别到的模型名和本地模型价格表（缓存于 `~/.codesesh/models-dev-pricing.json`，内置快照兜底）。

如果你通过第三方中转、AWS Bedrock、Google Vertex 或自定义网关使用 Claude Code，日志里的模型名可能带有自定义前缀或别名，导致部分会话显示未匹配定价。此时无需改动任何原始 JSONL，可以在 CodeSesh Web 界面的**模型定价 / 自定义定价规则**中处理：

- **映射到官方模型（Remap）：** 将自定义模型名映射到已有的官方模型（如 `claude-sonnet-4-5`），自动继承其基础单价、长上下文阶梯和倍率规则。
- **手动填写费率（Manual）：** 直接输入每百万 Token 的输入、输出、缓存读取和缓存写入单价，保存后相关会话的估算成本会立即重算。

当上游官方价格表后续收录了该模型时，界面也会提示可切换回官方定价。

## 为什么本地估算和 Anthropic 账单或 Pro / Max 订阅不一致

本地统计适合用来观察自己的编码投入分布、对比项目和模型效率，但不能替代服务商账单：

- **Claude Pro / Max 订阅用户：** 订阅制按固定月费和滚动配额计费，不按单次 Token 扣费。CodeSesh 显示的是同等用量对应的 API 估算成本，用来衡量不同项目和模型的相对消耗。
- **Anthropic API / 云厂商账单：** 赠送额度、企业折扣、网络搜索附加费，以及不在本机 JSONL 中的请求都不会体现在本地统计里。
- **被提前清理的旧会话：** Claude Code 默认按 `~/.claude/settings.json` 中的 `cleanupPeriodDays`（默认 30 天）自动删除旧 JSONL。删除前未被 CodeSesh 索引的历史不会计入统计。

想进一步拆解某次高消耗会话里到底发生了什么，可以继续阅读 [Claude Code 会话回放指南](/zh/guides/claude-code-session-replay/)；查找历史目录与 `claude --resume` 命令见 [Claude Code 历史会话指南](/zh/guides/claude-code-session-history/)；跨多个 AI 工具统一对比口径见 [Token 用量与成本总览](/zh/guides/usage-and-costs/)。
