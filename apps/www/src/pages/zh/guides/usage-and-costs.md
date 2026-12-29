---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: usage-and-costs
---

CodeSesh 支持从 21 种本地 AI 编码 Agent 的历史记录中汇总 Token 用量与成本——既可以直接在终端用 `codesesh usage` 输出报表，也可以打开本地 Web Dashboard 可视化对比。所有统计全程只读，并明确区分“来源记录成本”与“按模型单价估算的成本”，不上传会话数据。

## 用终端命令直接输出用量与成本报表

不想启动浏览器界面、只想快速看每日/每周/每月或单会话消耗时，直接运行 `codesesh usage`：

```sh
npx codesesh usage daily --breakdown
```

常用核算命令示例：

```sh
# 按周或按月汇总并展开每个模型明细
codesesh usage weekly --breakdown
codesesh usage monthly --breakdown --timezone Asia/Shanghai

# 只看当前仓库消耗最高的最近 20 个会话
codesesh usage session --cwd . --limit 20

# 输出 JSON，方便导入表格或做团队预算统计
codesesh usage monthly --agent claudecode,codex --json
```

`codesesh usage` 与 Web 看板共用同一份本地 SQLite 索引和自定义定价规则，并支持 `--days`、`--from`、`--to`、`--agent`、`--cwd` 等全局筛选参数。

## 打开本地 Token 成本看板

如果需要查看每日趋势图、活跃时段分布、仓库消耗排行，并从高消耗记录一键跳转回放对话，启动 Web 界面：

```sh
npx codesesh --days 0
```

只查看当前项目目录的统计：

```sh
npx codesesh --cwd . --days 0
```

默认启动窗口为最近 7 个本地日历日。在看板顶部可随时切换 7 天、14 天、30 天、90 天、全部或自定义区间重算指标。在 Hub 模式下，可以通过来源节点筛选单台机器或全部机器的合并归档。

## 主流 Agent 的 Token 与记录成本支持对比

不同 AI 编码工具写入本地日志的字段差异较大。CodeSesh 如实展示来源字段，仅在没有原生费用或费用为 0 时按模型单价补充估算：

| Agent                                                                | Token 用量  | 成本口径   | 说明                                                    |
| -------------------------------------------------------------------- | ----------- | ---------- | ------------------------------------------------------- |
| [Claude Code](/zh/guides/claude-code-session-history/)               | 完整        | 估算       | 含输入、输出、5m/1h 缓存写入与读取；子 Agent 自动归并   |
| [Codex](/zh/guides/codex-session-history/)                           | 完整        | 估算       | 解析 rollout JSONL 与推理 Token；避免重复累计 fork 历史 |
| [OpenCode](/zh/guides/opencode-session-history/)                     | 完整        | 原生记录 ✓ | 直接读取 `opencode.db`（V1/V2）中的费用与 Token 汇总    |
| [Cursor](/zh/guides/cursor-session-history/)                         | 部分        | 估算       | 在包含模型名与 Token 计数的会话中可估算                 |
| [Gemini CLI](/zh/guides/gemini-cli-session-history/)                 | 完整        | 估算       | 读取 `~/.gemini/tmp/` 下的输入、输出、推理与缓存 Token  |
| [Pi](/zh/guides/pi-session-history/) / Pi Roam / oh-my-pi            | 完整        | 原生记录 ✓ | 保留原生记录费用与逐消息 Token 统计                     |
| Grok / MiniMax Code / Cherry Studio                                  | 完整        | 原生记录 ✓ | 保留非零美元费用；缺失或为 0 时按模型单价估算           |
| [Droid](/zh/guides/droid-session-history/)                           | 部分        | 估算       | 按会话级记录汇总，计入根会话最后活跃日                  |
| [Kimi-Cli / Kimi-Code](/zh/guides/kimi-session-history/)             | 部分 / 完整 | 估算       | 包含子 Agent 用量，按匹配模型单价估算                   |
| [Antigravity Desktop / CLI](/zh/guides/antigravity-session-history/) | 完整        | 估算       | 解析 SQLite 按请求 Token 与缓存字段，无原生费用记录     |

## 理解 Token 分类与“记录成本 vs 估算成本”

除了未缓存输入和输出 Token，受支持记录还可能包含推理、缓存读取和缓存写入 Token。不要在未核对口径前把所有显示列简单相加并与服务商面板比对，因为部分平台已把缓存或推理 Token 计入总输入/总输出中。

成本视图会清晰区分**记录成本**（源数据直接写入）与**估算成本**（按 Token 和模型价格推算）。使用第三方中转、Bedrock、Vertex 或自定义模型别名时，如果出现未匹配模型，可直接在 Web 界面添加自定义定价规则（映射到官方模型或手填每百万单价），无需修改原始日志即可重算。

## 数字不符合预期时怎么查

1. 核对日期区间、时区（`--timezone`）、项目、Agent 与来源节点筛选是否一致。
2. 确认首次后台回填已完成，且远程 Worker 没有积压待上传会话。
3. 点开消耗最高的会话，查看实际命中的模型、子 Agent 占比和缓存命中率。
4. 分别核对记录成本与估算成本，确认是否存在未匹配定价的模型名。
5. 核对实际扣费时以服务商账单为准——Claude Pro/Max、ChatGPT/Codex 等定额订阅不是按 Token 扣费，本地估算用于横向衡量各项目与模型的等价 API 消耗，也不包含赠金、折扣或被本地清理的旧日志。

## 从统计钻取到具体会话

高消耗的日期、仓库或模型是最直接的复盘入口。在看板中点进会话即可回放完整上下文；如果主要使用 Claude Code，继续阅读 [Claude Code Token 用量与成本核算指南](/zh/guides/claude-code-token-cost/)了解 Prompt Cache 与自定义定价。汇总多台电脑消耗请配置 [Hub 与 Worker 多机同步](/zh/guides/multi-machine-sync/)，服务日志排查见[后台服务指南](/zh/guides/background-services/)。
