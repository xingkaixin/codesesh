---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: antigravity-session-history
---

Antigravity 将本地会话保存为独立的 SQLite 数据库：Desktop 位于 `~/.gemini/antigravity/conversations/*.db`，CLI 位于 `~/.gemini/antigravity-cli/conversations/*.db`，通过 T3 Code 运行的 ACP 会话位于 `~/.t3/userdata/providers/antigravity/` 下。运行 `npx codesesh --agent antigravity,antigravity-cli --days 0` 即可在本地只读 Web 界面跨仓库搜索提示词、推理、工具输出、嵌套子 Agent 与估算成本。

## Antigravity 对话数据库的保存位置

CodeSesh 共用同一套只读 SQLite 解析器，同时将 Desktop 与 CLI 拆为两个独立 Agent 身份方便筛选：

- **Antigravity Desktop（`antigravity`）：** `~/.gemini/antigravity/conversations/*.db`（可用 `ANTIGRAVITY_CONVERSATIONS_DIR` 覆盖）
- **Antigravity CLI（`antigravity-cli`）：** `~/.gemini/antigravity-cli/conversations/*.db`（可用 `AGY_CONVERSATIONS_DIR` 覆盖）
- **T3 Code ACP profile（`antigravity-cli`）：** `<T3 home>/userdata/providers/antigravity/<instance>/antigravity-acp/conversations/*.db`（`T3CODE_HOME` 默认为 `~/.t3`）

仅支持本地 SQLite 格式。旧版 `.pb` 对话历史会被忽略；在 Antigravity Desktop 云端运行的会话不会落盘为本地 `.db` 文件，也不会被索引。

## 用 CodeSesh 跨项目搜索和回放 Antigravity 历史

由于 Antigravity 将步骤以 Protobuf 编码存入 SQLite，`grep` 或 `ripgrep` 无法直接检索历史对话与工具报错。CodeSesh 以只读事务打开每个 `.db` 文件并在本地建立索引。

同时扫描 Desktop 与 CLI/T3 ACP 全部历史：

```sh
npx codesesh --agent antigravity,antigravity-cli --days 0
```

仅查看当前仓库：

```sh
npx codesesh --agent antigravity,antigravity-cli --days 0 --cwd .
```

打开 `http://localhost:4521` 后，你可以：

- **全文检索正文、命令输出与文件路径：** 按报错信息或文件名跨工作区定位历史会话。
- **回放工具调用与嵌套子 Agent：** 查看 `invoke_subagent` 与 swarm 子会话树、确认的工具输出与明确错误，并区分请求的改动与已确认结果。
- **查看 Token 与估算费用：** 按请求展示输入、输出、推理与缓存 Token，并结合模型单价估算成本。

Antigravity 标注为**部分支持**，因为解析基于社区逆向核对的 SQLite Protobuf 字段，且暂不提供终端恢复命令。

## 找不到 Antigravity 对话时怎么排查

- **核对 `AGY_CONVERSATIONS_DIR`。** 设置该环境变量后，`antigravity-cli` 只会读取指定目录，并关闭 T3 Code ACP profile 的自动发现。
- **加上 `--days 0`。** 默认只展示最近 7 个本地日历日内活跃的会话。
- **确认文件格式。** 仅支持 `.db` SQLite 数据库，不支持旧版 `.pb` 文件。
- **确认会话是否运行在云端。** Antigravity Desktop 的云端会话直接从远端拉取并在内存中展示，不会写入 `~/.gemini/antigravity/conversations/*.db`，因此 CodeSesh 无法通过本地扫描采集。

对比其他工具路径见[跨 Agent 历史路径总表](/zh/guides/session-history/)，查看成本报表见 [Token 用量与成本指南](/zh/guides/usage-and-costs/)。
