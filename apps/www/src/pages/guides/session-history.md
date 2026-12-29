---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: session-history
---

Local AI coding agents store session history in different hidden JSONL folders and SQLite databases across your home directory. When you switch between several coding tools or repositories, looking up a past fix one tool at a time breaks down. This page compares default storage locations across agents and shows how to run unified cross-tool search with CodeSesh.

If you are looking for a single tool's folder layout, archive directory, retention rules, or CLI resume flags, open its dedicated guide directly:

- [Claude Code session history](/guides/claude-code-session-history/)
- [Codex CLI session history](/guides/codex-session-history/)
- [Cursor chat history](/guides/cursor-session-history/)
- [OpenCode session history](/guides/opencode-session-history/)
- [Gemini CLI session history](/guides/gemini-cli-session-history/)
- [Antigravity session history](/guides/antigravity-session-history/)
- [Pi session history](/guides/pi-session-history/)
- [Factory Droid session history](/guides/droid-session-history/)
- [Kimi CLI session history](/guides/kimi-session-history/)

## Default local storage locations across agents

`~` refers to your user home directory. CodeSesh scans these default locations read-only:

| Agent                                                             | Default history path                                                                                                    | Environment override                                      | Native resume     |
| ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ----------------- |
| [Claude Code](/guides/claude-code-session-history/)               | `~/.claude/projects/`                                                                                                   | `CLAUDE_CONFIG_DIR`                                       | `claude --resume` |
| [Codex](/guides/codex-session-history/)                           | `~/.codex/sessions/`                                                                                                    | `CODEX_HOME`                                              | `codex resume`    |
| [Cursor](/guides/cursor-session-history/)                         | `~/Library/Application Support/Cursor/User` (macOS), `~/.config/Cursor/User` (Linux), `%APPDATA%\Cursor\User` (Windows) | `CURSOR_DATA_PATH`                                        | —                 |
| [OpenCode](/guides/opencode-session-history/)                     | `~/.local/share/opencode/opencode.db`                                                                                   | `OPENCODE_DB` / `XDG_DATA_HOME`                           | `opencode -s`     |
| [Gemini CLI](/guides/gemini-cli-session-history/)                 | `~/.gemini/tmp/`                                                                                                        | `GEMINI_CLI_HOME`                                         | `gemini --resume` |
| [Droid](/guides/droid-session-history/)                           | `~/.factory/sessions/`                                                                                                  | `FACTORY_HOME_OVERRIDE`                                   | `droid --resume`  |
| [Kimi-Cli / Kimi-Code](/guides/kimi-session-history/)             | `~/.kimi/sessions/` · `~/.kimi-code/sessions/`                                                                          | `KIMI_SHARE_DIR` / `KIMI_CODE_HOME`                       | `kimi -r`         |
| [Pi](/guides/pi-session-history/)                                 | `~/.pi/agent/sessions/`                                                                                                 | `PI_CODING_AGENT_DIR`                                     | `pi --session`    |
| Pi Roam                                                           | `~/Library/Application Support/Pi/pis/` (macOS), `~/.local/share/pi/pis/` (Linux), `%LOCALAPPDATA%\Pi\pis\` (Windows)   | `PI_ROAM_DATA_DIR`                                        | —                 |
| [Antigravity Desktop / CLI](/guides/antigravity-session-history/) | `~/.gemini/antigravity/conversations/` · `~/.gemini/antigravity-cli/conversations/`                                     | `ANTIGRAVITY_CONVERSATIONS_DIR` / `AGY_CONVERSATIONS_DIR` | —                 |

Start CodeSesh from a shell that exports the same environment variables as your coding tools. Root overrides such as `CLAUDE_CONFIG_DIR` and `CODEX_HOME` point to each tool's base directory, not directly to `projects/` or `sessions/`.

## Search across every agent in one local Web UI

When you only remember an error message, a touched file path, or a decision from weeks ago—and cannot remember which coding agent or git worktree you used—CodeSesh indexes every supported local store into one SQLite database on localhost without uploading session data.

Scan all supported local agents (beyond the default 7-day startup window):

```sh
npx codesesh --days 0
```

CodeSesh opens at `http://localhost:4521` (or the next free port printed in your terminal). See [getting started](/guides/getting-started/) for Homebrew, `curl`, and Scoop binaries without Node.js.

Limit scanning to the current repository:

```sh
npx codesesh --days 0 --cwd .
```

Or combine specific agents in one view:

```sh
npx codesesh --days 0 --agent claudecode,codex,opencode
```

## Narrow cross-tool searches by project, file, or tag

1. Press `⌘K` / `Ctrl+K` (or open global search) and enter a distinctive phrase, error string, or code identifier.
2. Filter results by repository, agent, or smart tag (`bugfix`, `refactoring`, `feature`, `testing`, `docs`, and more).
3. If you do not remember the prompt wording, search a file path such as `src/auth.ts` or open **File activity** to list every session across tools that read or edited that file.
4. Open a match to replay messages, tool calls, and reasoning read-only, then copy the tool's resume command if you want to continue in the terminal.

See the [interactive product tour](/#tour) to preview the UI, or read the [token usage and cost tracking guide](/guides/usage-and-costs/) to compare spend across agents.

<span id="troubleshooting"></span>

## Troubleshoot missing cross-agent sessions

- **Check the time window.** Plain `npx codesesh` defaults to the last 7 local calendar days. Restart with `--days 0` or switch the UI window to All, and clear restrictive `--from`, `--to`, `--cwd`, or `--agent` flags.
- **Check environment overrides.** Confirm custom data-directory variables are exported in the same shell that runs CodeSesh.
- **Check tool-specific retention and archives.** Automatic cleanup windows and archive folders differ by tool—see each dedicated guide linked in the table above.
- **Wait for background indexing.** Initial backfill indexes older message text in the background after session headers appear.
- **Report parser bugs.** If readable source files still do not appear, [open an issue](https://github.com/xingkaixin/codesesh/issues) with your CodeSesh version, agent name, and redacted logs.

## Read-only boundary and backups

CodeSesh is a read-only viewer and local search index, not a backup tool. It retains already-indexed sessions if a source disappears temporarily, but it cannot recover files deleted before scanning. Back up original agent directories directly for long-term retention, or pair CodeSesh with [Agent Dump](https://agent-dump.xingkaixin.me/) when you need standalone exported transcript files. Return to the [CodeSesh overview](/) for the full list of 21 supported agents.
