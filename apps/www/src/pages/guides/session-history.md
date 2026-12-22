---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: session-history
---

Most local AI coding agents save session history in hidden JSONL folders or SQLite databases under your home directory. Because each tool uses a different path, format, and retention rule, finding a decision made weeks ago across tools quickly breaks down. CodeSesh indexes supported local stores into one searchable Web UI without uploading your data.

For tool-specific folder layouts, native resume flags, archive directories, and retention rules, go straight to the dedicated guide for your tool:

- [Claude Code session history and resume guide](/guides/claude-code-session-history/)
- [Codex CLI session history and resume guide](/guides/codex-session-history/)
- [Cursor chat history and archived sessions guide](/guides/cursor-session-history/)
- [OpenCode session history and opencode.db guide](/guides/opencode-session-history/)
- [Gemini CLI session history guide](/guides/gemini-cli-session-history/)

## Default local storage locations

`~` refers to your user home directory. CodeSesh reads these locations by default when scanning local agents:

| Agent                                               | Default history path                                                                                                    | Environment override            | Native resume     |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | ------------------------------- | ----------------- |
| [Claude Code](/guides/claude-code-session-history/) | `~/.claude/projects/`                                                                                                   | `CLAUDE_CONFIG_DIR`             | `claude --resume` |
| [Codex](/guides/codex-session-history/)             | `~/.codex/sessions/`                                                                                                    | `CODEX_HOME`                    | `codex resume`    |
| [Cursor](/guides/cursor-session-history/)           | `~/Library/Application Support/Cursor/User` (macOS), `~/.config/Cursor/User` (Linux), `%APPDATA%\Cursor\User` (Windows) | `CURSOR_DATA_PATH`              | —                 |
| [OpenCode](/guides/opencode-session-history/)       | `~/.local/share/opencode/opencode.db`                                                                                   | `OPENCODE_DB` / `XDG_DATA_HOME` | `opencode -s`     |
| [Gemini CLI](/guides/gemini-cli-session-history/)   | `~/.gemini/tmp/`                                                                                                        | `GEMINI_CLI_HOME`               | `gemini --resume` |
| Droid                                               | `~/.factory/sessions/`                                                                                                  | `FACTORY_HOME_OVERRIDE`         | `droid --resume`  |
| Pi                                                  | `~/.pi/agent/sessions/`                                                                                                 | `PI_CODING_AGENT_DIR`           | `pi --session`    |
| Pi Roam                                             | `~/Library/Application Support/Pi/pis/` (macOS), `~/.local/share/pi/pis/` (Linux), `%LOCALAPPDATA%\Pi\pis\` (Windows)   | `PI_ROAM_DATA_DIR`              | —                 |
| Antigravity                                         | `~/.gemini/antigravity/conversations/`                                                                                  | `ANTIGRAVITY_CONVERSATIONS_DIR` | —                 |

Start CodeSesh from a terminal that has the same environment variables as your coding tool. Variables such as `CLAUDE_CONFIG_DIR` and `CODEX_HOME` point to the tool's root directory, not directly to `projects/` or `sessions/`. For agent-specific file layouts, archive folders, and retention rules, open the corresponding guide linked in the table above.

## When native CLI resume is not enough

Built-in terminal pickers work well when you are already in the right repository and want to continue a recent thread inside one tool. They break down when you only remember a file path, an error trace, or a fix you made weeks ago across multiple tools or git worktrees.

For single-tool commands and disk layouts, use the dedicated guides for [Claude Code](/guides/claude-code-session-history/), [Codex CLI](/guides/codex-session-history/), [Cursor](/guides/cursor-session-history/), [OpenCode](/guides/opencode-session-history/), or [Gemini CLI](/guides/gemini-cli-session-history/). Keep original transcript files unmodified if you inspect them directly in an editor.

## Search and replay history with CodeSesh

CodeSesh indexes supported local records into one local SQLite database so you can search messages, tool output, and file paths across projects and agents. Standalone mode requires no account and keeps everything on your computer. See the [installation guide](/guides/getting-started/) for standalone binaries and other installation options.

With Node.js 22 or later, start a full-history scan in a terminal:

```sh
npx codesesh --days 0
```

CodeSesh opens its Web UI at `http://localhost:4521` (or the next free port printed in the terminal). Keep the process running while you browse.

**Why `--days 0`?** Plain `npx codesesh` opens with sessions active in the last seven local calendar days so startup stays fast. Pass `--days 0` when searching older history.

## Narrow search by project, agent, or file

Suppose you fixed a login timeout in `my-app` weeks ago, but cannot remember whether you used Claude Code or Codex:

1. Open global search and enter a distinctive phrase from the conversation or error output.
2. Narrow results with the project filter, agent filter, or smart tag filter.
3. If you do not remember the exact wording, search a file path such as `src/auth.ts` or check the file activity index to list every session that read or edited that file.
4. Open a matching session to read messages, tool calls, and reasoning in sequence, then copy the agent's resume command if you want to pick up where you left off.

Scope the server to the current repository before starting:

```sh
npx codesesh --days 0 --cwd .
```

Or scan only Claude Code and Codex:

```sh
npx codesesh --days 0 --agent claudecode,codex
```

Replay reads recorded conversations and tool output without re-running commands or modifying files. See the [search and replay product demo](/#tour) for an interface preview, or read [token usage and costs](/guides/usage-and-costs/) to inspect spend across sessions.

<span id="troubleshooting"></span>

## Troubleshoot missing sessions

- **Check the time window.** Restart with `--days 0` or switch the UI range from 7 days to All. Remove restrictive `--from`, `--to`, `--cwd`, or `--agent` flags.
- **Check tool-specific retention and archive rules.** Some tools prune old transcripts automatically or move archived threads into separate directories. See the dedicated troubleshooting sections in the [Claude Code](/guides/claude-code-session-history/), [Codex CLI](/guides/codex-session-history/), [Cursor](/guides/cursor-session-history/), and [OpenCode](/guides/opencode-session-history/) guides.
- **Check environment variables.** Confirm `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, or other custom data roots are exported in the same shell that runs CodeSesh.
- **Wait for background indexing.** Initial backfill builds the search index in the background, so newly discovered older sessions may appear in the list before their full message text is searchable.
- **Report reproducible parser issues.** If supported files exist and are readable but still do not appear, [open an issue](https://github.com/xingkaixin/codesesh/issues) with your CodeSesh version, agent name, and redacted error details.

## Know what the local index preserves

CodeSesh is a read-only viewer and search index, not a backup tool. It retains sessions already stored in its SQLite index if a source temporarily disappears, but it cannot recover files deleted before scanning. Its `--json` output emits session metadata rather than a full transcript archive.

Keep your agent data directories backed up if you need long-term retention. To export sessions from Claude Code, Codex, or Cursor into standalone files for sharing, pair CodeSesh with [Agent Dump](https://agent-dump.xingkaixin.me/). For the complete list of supported tools, return to the [CodeSesh overview](/).
