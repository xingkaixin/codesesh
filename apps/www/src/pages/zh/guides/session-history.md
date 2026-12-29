---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: session-history
---

本地 AI 编码 Agent 各自把历史会话保存在不同的隐藏 JSONL 目录或 SQLite 数据库中。当你同时使用多个工具或多个代码仓库时，逐个工具翻目录找回几周前的改动非常低效。本页提供跨 Agent 的默认路径总表，以及用 CodeSesh 统一跨工具检索的方法。

如果你只需要排查单个工具的目录结构、归档位置、自动清理周期或原生恢复参数，请直接进入对应专题指南：

- [Claude Code 历史会话指南](/zh/guides/claude-code-session-history/)
- [Codex CLI 历史对话指南](/zh/guides/codex-session-history/)
- [Cursor 历史与归档对话指南](/zh/guides/cursor-session-history/)
- [OpenCode 历史会话指南](/zh/guides/opencode-session-history/)
- [Gemini CLI 历史会话指南](/zh/guides/gemini-cli-session-history/)
- [Antigravity 历史对话指南](/zh/guides/antigravity-session-history/)
- [Pi 历史会话指南](/zh/guides/pi-session-history/)
- [Factory Droid 历史会话指南](/zh/guides/droid-session-history/)
- [Kimi CLI 历史对话指南](/zh/guides/kimi-session-history/)

## 跨 Agent 默认历史存储路径对照表

`~` 代表当前用户主目录。CodeSesh 默认以只读方式扫描以下位置：

| Agent                                                                | 默认历史路径                                                                                                               | 环境变量覆盖                                              | 原生恢复命令      |
| -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ----------------- |
| [Claude Code](/zh/guides/claude-code-session-history/)               | `~/.claude/projects/`                                                                                                      | `CLAUDE_CONFIG_DIR`                                       | `claude --resume` |
| [Codex](/zh/guides/codex-session-history/)                           | `~/.codex/sessions/`                                                                                                       | `CODEX_HOME`                                              | `codex resume`    |
| [Cursor](/zh/guides/cursor-session-history/)                         | `~/Library/Application Support/Cursor/User`（macOS）、`~/.config/Cursor/User`（Linux）、`%APPDATA%\Cursor\User`（Windows） | `CURSOR_DATA_PATH`                                        | —                 |
| [OpenCode](/zh/guides/opencode-session-history/)                     | `~/.local/share/opencode/opencode.db`                                                                                      | `OPENCODE_DB` / `XDG_DATA_HOME`                           | `opencode -s`     |
| [Gemini CLI](/zh/guides/gemini-cli-session-history/)                 | `~/.gemini/tmp/`                                                                                                           | `GEMINI_CLI_HOME`                                         | `gemini --resume` |
| [Droid](/zh/guides/droid-session-history/)                           | `~/.factory/sessions/`                                                                                                     | `FACTORY_HOME_OVERRIDE`                                   | `droid --resume`  |
| [Kimi-Cli / Kimi-Code](/zh/guides/kimi-session-history/)             | `~/.kimi/sessions/` · `~/.kimi-code/sessions/`                                                                             | `KIMI_SHARE_DIR` / `KIMI_CODE_HOME`                       | `kimi -r`         |
| [Pi](/zh/guides/pi-session-history/)                                 | `~/.pi/agent/sessions/`                                                                                                    | `PI_CODING_AGENT_DIR`                                     | `pi --session`    |
| Pi Roam                                                              | `~/Library/Application Support/Pi/pis/`（macOS）、`~/.local/share/pi/pis/`（Linux）、`%LOCALAPPDATA%\Pi\pis\`（Windows）   | `PI_ROAM_DATA_DIR`                                        | —                 |
| [Antigravity Desktop / CLI](/zh/guides/antigravity-session-history/) | `~/.gemini/antigravity/conversations/` · `~/.gemini/antigravity-cli/conversations/`                                        | `ANTIGRAVITY_CONVERSATIONS_DIR` / `AGY_CONVERSATIONS_DIR` | —                 |

启动 CodeSesh 的终端需要导出与编码工具一致的环境变量。像 `CLAUDE_CONFIG_DIR`、`CODEX_HOME` 指向的是工具的根目录，而不是直接指向 `projects/` 或 `sessions/`。

## 在一个本地 Web 界面里跨工具搜索

当你只记得一段报错、某个被改过的文件路径，或者忘了几周前是在哪个 Agent 或 git worktree 里解决的问题时，CodeSesh 会把本机受支持的历史统一索引到 SQLite，并在本地打开可搜索的 Web UI，不上传任何数据。

扫描本机所有受支持的 Agent 历史（突破默认的最近 7 天窗口）：

```sh
npx codesesh --days 0
```

启动后自动打开 `http://localhost:4521`（若端口被占用，使用终端输出的地址）。不使用 Node.js 的安装方式见[安装指南](/zh/guides/getting-started/)。

只扫描当前仓库：

```sh
npx codesesh --days 0 --cwd .
```

或同时限定查看多个指定 Agent：

```sh
npx codesesh --days 0 --agent claudecode,codex,opencode
```

## 按项目、文件与标签缩小跨工具范围

1. 按 `⌘K` / `Ctrl+K` 或打开全局搜索，输入对话关键词、报错片段或代码标识符。
2. 结合仓库、Agent 或智能标签（修复、重构、功能、测试、文档等）过滤结果。
3. 不记得原话时，直接搜索文件路径（如 `src/auth.ts`）或打开**文件活动**视图，反查所有读/改过该文件的跨工具会话。
4. 点开命中记录只读回放消息、工具输出与推理过程；需要继续时直接复制对应工具的恢复命令。

想先看界面效果可打开[产品交互演示](/zh/#tour)；想跨工具对比消耗，继续查看 [Token 用量与成本指南](/zh/guides/usage-and-costs/)。

<span id="troubleshooting"></span>

## 跨工具找不到会话时怎么排查

- **检查时间窗口。** 直接运行 `npx codesesh` 默认只看最近 7 个本地日历日；请改用 `--days 0` 或在界面切到「全部」，并移除限制过严的 `--from`、`--to`、`--cwd`、`--agent` 参数。
- **核对环境变量。** 确认自定义数据目录变量已导出到启动 CodeSesh 的同一个终端。
- **核对单个工具的保留与归档规则。** 不同工具的自动清理周期和归档目录规则不同，请查阅上表对应的专题指南。
- **等待后台索引完成。** 首次扫描先展示会话标题，历史正文索引会在后台补齐。
- **反馈解析问题。** 若原始文件可读但未显示，可[提交 Issue](https://github.com/xingkaixin/codesesh/issues) 并附上版本号、Agent 名称与脱敏日志。

## 只读边界与备份

CodeSesh 是只读查看器和本地搜索索引，不是原始记录的备份工具。来源暂时不可用时会保留已入库记录，但无法恢复扫描前已被删掉的文件。长期留存请备份原始目录；需要导出独立会话文档可配合 [Agent Dump](https://agent-dump.xingkaixin.me/) 使用。完整的 21 种支持清单见 [CodeSesh 产品首页](/zh/)。

## 延伸阅读

- [你跟 AI 的每一次编码对话，都在悄悄消失](https://xingkaixin.me/posts/codesesh-ai-coding-sessions-disappearing/)：为什么 AI 编码对话容易在切换工具和终端后散落，以及 CodeSesh 的设计取舍。
- [每次跟 agent 聊完，你把最值钱的东西丢了](https://xingkaixin.me/posts/session-as-asset/)：讨论如何留住编码会话里的踩坑记录与工程判断，让它们之后还能被搜到。
