# CodeSesh

CodeSesh makes local AI coding history searchable and replayable.

It discovers sessions from supported local AI coding agents, then organizes them by project in one local index.

## Start

```bash
npx codesesh
```

CodeSesh scans supported local session stores and opens a Web UI at `http://localhost:4521`. If that port is busy, it tries the next available port. The npm launcher requires Node.js 22 or later. The standalone Rust executable does not require Node.

## Product tour

### Overview

Review session, message, token, cost, agent, and recent activity data from one local index. Change the time window to recompute the overview.

### Project tree

Group history by repository or project identity, keep subagent sessions under their parent, and aggregate message, token, and cost data by hierarchy.

### Session replay

Read messages, tool calls, and file changes in sequence. Filter by message type and use file tracking to recover the context behind a task.

## Capabilities

### Discover

- Zero configuration: scan supported local agent sessions with one command.
- Unified timeline: browse sessions from 21 AI coding agents in one interface.
- Live refresh: incrementally index changed sessions while the local server runs.

### Organize

- Project and nested session tree: group by repository and preserve parent-child relationships.
- Smart tags: identify common engineering work such as fixes, refactors, features, tests, docs, and planning.
- Session aliases: give important sessions memorable names for search and bookmarks.

### Recover

- Structured global search: search titles, messages, tool output, and file paths, then narrow the results with filters.
- File activity index: find sessions that read or changed a file.
- Keyboard navigation: move through views, search, and groups without leaving the keyboard.

### Replay

- Full conversation replay: inspect messages, tool calls, and reasoning steps in order.
- Cost and token visibility: compare token totals, cache tokens, recorded cost, and model-based estimates.
- Local SQLite index: restore, search, migrate, and back up one local database.

## Supported agents

<!-- repo-fact:agents:start -->
- Claude Code
- Qoder
- Qoder CN
- Cursor
- Droid
- Kimi-Cli
- Kimi-Code
- Codex
- Grok
- Pi
- Pi Roam
- oh-my-pi
- OpenCode
- ZCode
- DSH
- Dim
- DeepChat
- Cherry Studio
- MiniMax Code
- Antigravity Desktop
- Antigravity CLI
- Gemini CLI
<!-- repo-fact:agents:end -->

## Data boundary

By default, CodeSesh does not upload AI coding session data. Session content, file paths, token statistics, recorded costs, and the SQLite index stay on the user's computer. A Worker uploads sessions only after the user explicitly pairs it with their own self-hosted Hub. The product requires no account, cloud sync, or session telemetry.

CodeSesh may fetch public model pricing metadata to estimate costs. That request does not contain session content.

## FAQ

### What is CodeSesh?

CodeSesh is a local developer tool for discovering, aggregating, searching, and replaying AI coding session history. It indexes local records from 21 supported agents and groups them by project.

### Does CodeSesh upload local AI session data?

Not by default. In standalone mode, CodeSesh serves its Web UI on localhost and stores its index in local SQLite. An explicitly paired Worker uploads sessions only to the user's own self-hosted Hub, not to a third party. It does not require an account, cloud sync, or session telemetry.

### How do I install and start CodeSesh?

Run `npx codesesh`. The CLI scans supported local AI coding sessions and opens the Web UI at `http://localhost:4521`. Standalone native builds are also available via `curl`, Homebrew, and Scoop without Node.js.

### Why is a session missing?

CodeSesh opens with sessions active in the last 7 local calendar days while older history scans in the background. Switch the time range in the UI to 30 days, 90 days, or All (or launch with `npx codesesh --days 0`) to view older records. CodeSesh is read-only and cannot recover source files deleted before scanning.

### How does CodeSesh stay responsive with a large history?

The initial scan persists backfill progress. Later starts restore from the SQLite cache, file watchers update changed sessions incrementally, and long timelines use viewport virtualization.

## Usage guides

- All guides: https://codesesh.xingkaixin.me/guides/
- Chinese guides: https://codesesh.xingkaixin.me/zh/guides/
- Japanese guides: https://codesesh.xingkaixin.me/ja/guides/
- Getting started: https://codesesh.xingkaixin.me/guides/getting-started/
- Session history: https://codesesh.xingkaixin.me/guides/session-history/
- Claude Code session history: https://codesesh.xingkaixin.me/guides/claude-code-session-history/
- Claude Code session replay: https://codesesh.xingkaixin.me/guides/claude-code-session-replay/
- Claude Code token usage and costs: https://codesesh.xingkaixin.me/guides/claude-code-token-cost/
- Codex session history: https://codesesh.xingkaixin.me/guides/codex-session-history/
- Cursor chat history: https://codesesh.xingkaixin.me/guides/cursor-session-history/
- OpenCode session history: https://codesesh.xingkaixin.me/guides/opencode-session-history/
- Gemini CLI session history: https://codesesh.xingkaixin.me/guides/gemini-cli-session-history/
- Antigravity session history: https://codesesh.xingkaixin.me/guides/antigravity-session-history/
- Pi session history: https://codesesh.xingkaixin.me/guides/pi-session-history/
- Factory Droid session history: https://codesesh.xingkaixin.me/guides/droid-session-history/
- Kimi CLI session history: https://codesesh.xingkaixin.me/guides/kimi-session-history/
- LAN access: https://codesesh.xingkaixin.me/guides/lan-access/
- Tailscale access: https://codesesh.xingkaixin.me/guides/tailscale-access/
- Multi-machine sync: https://codesesh.xingkaixin.me/guides/multi-machine-sync/
- Background services: https://codesesh.xingkaixin.me/guides/background-services/
- Token usage and costs: https://codesesh.xingkaixin.me/guides/usage-and-costs/

## Links

- Product site: https://codesesh.xingkaixin.me/
- Chinese product site: https://codesesh.xingkaixin.me/zh/
- Japanese product site: https://codesesh.xingkaixin.me/ja/
- AI overview: https://codesesh.xingkaixin.me/llms.txt
- Full AI knowledge file: https://codesesh.xingkaixin.me/llms-full.txt
- Product changelog: https://codesesh.xingkaixin.me/changelog/
- Chinese product changelog: https://codesesh.xingkaixin.me/zh/changelog/
- Japanese product changelog: https://codesesh.xingkaixin.me/ja/changelog/
- GitHub: https://github.com/xingkaixin/codesesh
- npm: https://www.npmjs.com/package/codesesh

## 中文说明

CodeSesh 是一个本地开发者工具，用来发现、聚合、搜索和回放 21 种 AI 编码 Agent 的本地会话。会话内容与 SQLite 索引保留在用户电脑上，无需账号、云同步或会话遥测。
