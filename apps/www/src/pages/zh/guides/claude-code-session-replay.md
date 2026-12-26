---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: claude-code-session-replay
---

找到一条旧的 Claude Code 会话只是第一步；真正耗时的是理清那次任务里每一步改了哪些文件、跑了什么命令、在哪一步报错以及子 Agent 做了什么。运行 `npx codesesh --agent claudecode --days 0`，即可在本地 Web 界面按时间顺序完整回放 `~/.claude/projects/` 里的历史会话，全程只读，不会重新执行任何命令或修改代码。

## 会话回放能还原哪些上下文

打开任意一条 Claude Code 会话，CodeSesh 会把 JSONL 里的原始事件还原成可读的时间线：

- **用户消息与助手回复：** 完整保留多轮对话正文与时间戳，自动清理嵌套外部包装标签，优先显示你在 Claude Code 中设置的自定义标题或 AI 标题。
- **思考过程（Reasoning）：** 保留模型的推理步骤，方便回看当时为什么选择某种实现方案而不是直接看最终代码。
- **工具调用与执行结果：** 按发生顺序展示 `Read`、`Edit`、`Bash`、`Agent` 等工具调用的入参和返回输出，失败的调用会清晰标出错误状态，便于定位报错现场。
- **文件活动汇总：** 汇总本次会话读取、编辑或创建过的文件列表，不必翻遍几百条消息去猜改了哪些地方。
- **Token 与估算成本：** 同步展示该会话的输入、输出、缓存读取与估算费用，细节见 [Claude Code Token 用量与成本统计指南](/zh/guides/claude-code-token-cost/)。

## 启动本地回放并直达目标消息

扫描本机所有 Claude Code 历史并打开本地界面：

```sh
npx codesesh --agent claudecode --days 0
```

只回看当前项目仓库下的会话：

```sh
npx codesesh --agent claudecode --days 0 --cwd .
```

如果你只记得一句报错、函数名或文件路径，先在全局搜索里输入关键词（可叠加项目、标签与 Agent 筛选），点击命中结果会直接定位并滚动到该条消息，无需从头往下翻。

## 拆解超长会话：类型过滤、会内查找与文件反查

遇到持续几小时、包含几百条消息的长会话时，结合以下三个工具可以快速定位关键节点：

1. **按消息类型筛选：** 在回放视图中只勾选用户消息、助手回复、思考过程或工具调用，先看决策主干，再展开具体命令输出。
2. **会内查找（Find in session）：** 长会话默认分页加载（每次加载 200 条）以保持页面流畅；使用会内查找搜索关键词时，即使命中结果位于尚未加载的较早或较晚页面，CodeSesh 也会提示匹配数量并直接跳到对应消息。
3. **按文件反查历史：** 在搜索或文件活动视图中输入路径（例如 `src/auth/refresh.ts`），即可列出所有读取或修改过该文件的 Claude Code 会话，从代码改动倒推当时的完整上下文。

## 展开子 Agent 会话树与导出复盘记录

Claude Code 执行复杂任务时，会在 `<session>/subagents/*.jsonl` 以及工作流目录 `subagents/workflows/<run>/agent-*.jsonl` 中生成子 Agent 记录。CodeSesh 会读取对应的 `.meta.json` 与 `toolUseId`，自动把子 Agent 挂到父会话的层级树下：

- 在项目树或会话详情页中展开父会话，即可逐个回放子 Agent 的提示词、工具调用和结论，不用手工去翻磁盘上的嵌套文件夹。
- 需要把复盘过程发给同事、贴进 PR 说明或留作文档时，可以在会话操作菜单中直接点击**复制为 Markdown**或**下载 .md**，也可以打开**会话小票**查看本次会话的消息、工具调用与成本摘要。

## 复盘后一键回到原目录继续会话

回放本身只读不改文件。当你看清上次做到哪一步、准备接着改代码时，点击会话详情页的**复制继续命令**，CodeSesh 会生成带工作目录上下文的 `claude --resume <session-id>` 命令，粘贴回终端即可在原项目或原 git worktree 中无缝续接。

如果你还在排查 `~/.claude/projects/` 存储位置、`cleanupPeriodDays` 自动清理或原生 CLI 恢复参数，请查看 [Claude Code 历史会话指南](/zh/guides/claude-code-session-history/)；需要跨 Claude Code、Codex、Cursor 等多个工具统一搜索回放，见[跨 Agent 历史查找总览](/zh/guides/session-history/)。
