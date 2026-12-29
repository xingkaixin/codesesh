---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: codex-session-history
---

OpenAI Codex CLI 将本地活跃会话按日期保存为 `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`，在 `~/.codex/session_index.jsonl` 中记录会话标题索引，并将归档会话移到 `~/.codex/archived_sessions/`。在命令行中可用 `codex resume` 或 `codex resume --last` 列出并恢复旧会话；如需在本地 Web 界面跨仓库搜索和回放 Codex CLI 历史，可运行 `npx codesesh --agent codex --days 0`。

## Codex 会话目录结构

默认情况下，Codex 的本地文件位于 `~/.codex/`（`~` 代表当前用户主目录）。如果设置了 `CODEX_HOME`，Codex 与 CodeSesh 都会改读该根目录。

- **活跃会话（`~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`）：** 每个文件为一条完整会话的 JSONL 记录，包含提示词、回复、思考步骤、终端命令、文件补丁与 Token 用量。
- **标题索引（`~/.codex/session_index.jsonl`）：** 记录会话 ID 与标题（`thread_name`）的映射。CodeSesh 会读取该文件，确保在列表和搜索中显示正确标题。
- **归档会话（`~/.codex/archived_sessions/`）：** 存放已在 Codex 中归档的对话。CodeSesh 默认同时扫描 `sessions/` 与 `archived_sessions/`，支持压缩的 `rollout-*.jsonl.zst` 归档，并在归档与压缩前后保持会话身份一致。

如果直接用文本编辑器查看原始 JSONL 文件，请保持内容不被修改。

## 在命令行列出并恢复 Codex 会话

如果只需要在终端中快速找回最近的线程，可以使用 Codex 内置的恢复命令。

打开交互式列表选择历史会话：

```sh
codex resume
```

直接回到最近一次会话（Codex 不使用 `--continue` 参数，对应的命令就是 `codex resume --last`）：

```sh
codex resume --last
```

按已知会话 ID 恢复（例如从 CodeSesh 复制的 ID）：

```sh
codex resume <session-id>
```

如需在终端直接查看活跃日期目录或归档目录里的原始文件：

```sh
find "${CODEX_HOME:-$HOME/.codex}/sessions" -name 'rollout-*.jsonl*' | sort -r | head -n 20
ls -lt "${CODEX_HOME:-$HOME/.codex}/archived_sessions"
```

注意 `codex resume` 默认只列出与当前工作目录相关的活跃会话。如果你切换了代码仓库、换了 git worktree，或者把旧对话移进了 `archived_sessions/`，即使 rollout 文件仍在磁盘上，交互列表里也常常找不到。

## 用 CodeSesh 浏览和搜索 Codex 历史会话

Codex 的 `rollout-*.jsonl` 按日期分目录，而不是按代码仓库归类，历史变多后很难靠文件名或 `grep` 找回几周前的某次改动。CodeSesh 作为本地 Codex 会话查看器，会解析所有 rollout 文件、按仓库身份自动归组、保留嵌套子 Agent，并把正文、命令输出和文件路径写入本地 SQLite 索引。

扫描本机所有 Codex 历史会话：

```sh
npx codesesh --agent codex --days 0
```

只查看当前仓库下的 Codex 会话：

```sh
npx codesesh --agent codex --days 0 --cwd .
```

打开 `http://localhost:4521` 后，你可以：

- **跨仓库全文搜索：** 直接搜索对话内容、命令输出或文件路径，无需翻找日期目录。
- **完整回放命令与改动：** 按时间顺序查看终端执行结果、补丁和推理过程。
- **查看 Token 与估算成本：** 按会话、项目或模型汇总 Token 与缓存命中，详见 [Token 用量与成本指南](/zh/guides/usage-and-costs/)。
- **一键复制恢复命令：** 在会话详情页直接复制带工作目录上下文的 `codex resume <session-id>` 命令。

## 排查找不到 Codex 会话的常见原因

- **核对 `archived_sessions/` 与压缩文件：** CodeSesh 默认同时扫描 `sessions/` 与 `archived_sessions/`（含 `.jsonl.zst` 归档）；若某条归档对话仍未出现，请确认 `CODEX_HOME` 一致且压缩文件未损坏。
- **使用 `--days 0`：** 直接运行 `npx codesesh` 默认只展示最近 7 天活跃的会话，查找旧记录时加 `--days 0` 或在界面切换为「全部」。
- **核对 `CODEX_HOME`：** 确认启动 CodeSesh 的终端与运行 Codex 时使用相同的 `CODEX_HOME` 环境变量。
- **等待首次索引完成：** 历史较多时首次扫描在后台运行，请等索引完成后再进行全文检索。

如果你还使用 Claude Code 或其他工具，可继续查看 [Claude Code 历史会话指南](/zh/guides/claude-code-session-history/)和[本地历史查找总览](/zh/guides/session-history/)；独立二进制安装方式见[安装指南](/zh/guides/getting-started/)。如果需要把 Codex 会话导出为独立文档分享或归档，可配合 [Agent Dump](https://agent-dump.xingkaixin.me/) 使用。
