---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: pi-session-history
---

Pi 将本地会话以 JSONL 文件保存在 `~/.pi/agent/sessions/`（支持 `PI_CODING_AGENT_DIR`、`PI_CODING_AGENT_SESSION_DIR` 或 `~/.pi/agent/settings.json` 中的绝对路径 `sessionDir` 覆盖）。在终端恢复旧会话可运行 `pi --session <session-id>`；如需在本地 Web 界面跨仓库搜索消息、工具输出、子 Agent、fork 关系与原生记录费用，运行 `npx codesesh --agent pi --days 0`。

## Pi 会话目录与环境变量优先级

CodeSesh 按以下顺序查找 Pi 的会话目录：

1. **`PI_CODING_AGENT_SESSION_DIR`：** 直接指定会话目录。
2. **`~/.pi/agent/settings.json` 中的 `sessionDir`：** 当配置为绝对路径时生效。
3. **默认目录（`~/.pi/agent/sessions/`）：** 若设置了 `PI_CODING_AGENT_DIR`，则读取 `$PI_CODING_AGENT_DIR/sessions/`。

如果你同时使用 **Pi Roam**（macOS 位于 `~/Library/Application Support/Pi/pis/`、Linux 位于 `~/.local/share/pi/pis/`、Windows 位于 `%LOCALAPPDATA%\Pi\pis\`，可用 `PI_ROAM_DATA_DIR` 覆盖）或 **oh-my-pi**（`~/.omp/agent/sessions/`），CodeSesh 也会一并自动发现。

## 在命令行恢复 Pi 会话

已知会话 ID 时，可直接在终端恢复：

```sh
pi --session <session-id>
```

只记得报错片段或改动过的文件路径时，先在 CodeSesh 里跨仓库检索，再从会话详情页一键复制带目录上下文的 `pi --session <session-id>` 命令。

## 用 CodeSesh 浏览和搜索 Pi 历史

扫描本机全部 Pi 会话：

```sh
npx codesesh --agent pi --days 0
```

同时查看 Pi、Pi Roam 与 oh-my-pi：

```sh
npx codesesh --agent pi,pi-roam,omp --days 0
```

在 `http://localhost:4521` 中，你可以：

- **跨仓库全文搜索：** 检索提示词、工具输出、推理过程和文件路径。
- **区分嵌套子 Agent 与 fork 谱系：** 将 `pi-subagents` 等委托子会话嵌套在父会话下，同时独立展示 fork / clone 关系。
- **查看原生记录费用：** 直接展示 Pi 写入的费用与逐消息 Token，与估算口径明确区分。

## 找不到 Pi 会话时怎么排查

- **检查相对路径 `sessionDir`。** Pi 对相对路径会按启动目录解析，外部工具无法推断；建议在 `settings.json` 使用绝对路径，或设置 `PI_CODING_AGENT_SESSION_DIR`。
- **加上 `--days 0`。** 默认命令只显示最近 7 个本地日历日内活跃的会话。
- **保持环境变量一致。** 在启动 CodeSesh 的终端导出相同的 `PI_CODING_AGENT_DIR` 或 `PI_CODING_AGENT_SESSION_DIR`。

对比其他工具见[跨 Agent 历史路径总表](/zh/guides/session-history/)，终端与看板成本统计见 [Token 用量与成本指南](/zh/guides/usage-and-costs/)。
