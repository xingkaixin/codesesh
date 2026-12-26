---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: claude-code-session-replay
---

Finding an old Claude Code thread is only half the job. The harder part is reconstructing which files changed, which shell commands failed, what reasoning led to a fix, and what nested subagents actually ran. Run `npx codesesh --agent claudecode --days 0` to replay transcripts from `~/.claude/projects/` in chronological order in a local read-only Web UI without re-executing commands or touching your repository.

## What a session replay restores

Opening any Claude Code session turns raw JSONL lines into a structured timeline:

- **User prompts and assistant replies:** Full conversation text and timestamps in sequence, preserving custom or AI-generated session titles.
- **Reasoning steps:** Recorded thinking blocks so you can review why an approach was chosen instead of guessing from the final diff alone.
- **Tool calls and command outputs:** Ordered `Read`, `Edit`, `Bash`, and `Agent` invocations with inputs, outputs, and explicit error states when a tool call failed.
- **File activity summary:** A consolidated view of files read, edited, or created during the session so you do not have to scroll through hundreds of messages to see what changed.
- **Token and cost context:** Per-session input, output, cache-read, and estimated spend figures. See the [Claude Code token usage and cost guide](/guides/claude-code-token-cost/) for how those numbers are calculated.

## Open local replay and jump straight to the matching turn

Scan all local Claude Code history and open the Web UI:

```sh
npx codesesh --agent claudecode --days 0
```

Scope replay to the current repository:

```sh
npx codesesh --agent claudecode --days 0 --cwd .
```

If you only remember an error message, symbol name, or path, run a global search first (narrowed by project, tag, or agent). Clicking a hit opens the session and jumps directly to the matching message inside the timeline.

## Navigate long sessions with filters, in-session find, and file lookup

Multi-hour Claude Code runs often grow to hundreds of turns. Three controls keep inspection fast:

1. **Message type filters:** Toggle user messages, assistant replies, reasoning blocks, or tool calls to scan the high-level decision path before inspecting raw command output.
2. **Find in session:** Long sessions page messages incrementally (200 messages per page) so scrolling stays responsive. In-session find still searches across unloaded pages, reports matches outside the loaded window, and jumps directly to distant hits.
3. **File activity lookup:** Enter a path such as `src/auth/refresh.ts` to list every Claude Code session that read or modified it, letting you trace a file change back to the exact prompt and tool call.

## Inspect nested subagents and export notes

When Claude Code spawns subagents or workflow agents under `<session>/subagents/*.jsonl` and `subagents/workflows/<run>/agent-*.jsonl`, CodeSesh reads each child's `.meta.json` and `toolUseId` to attach child runs directly under the parent session:

- Expand the parent session in the project tree or detail view to replay each child agent's prompt, tool output, and outcome without digging through nested directories on disk.
- To share a write-up in a PR description or team doc, use the session menu to **Copy as Markdown** or **Download .md**, or open the **Session Receipt** for a compact summary of messages, tool calls, and cost.

## Resume in the original directory after review

Replay is strictly read-only. Once you see where a task stopped, click **Copy resume** in the session detail header to get the exact worktree-aware `claude --resume <session-id>` command and continue directly in your terminal.

For disk storage layouts, `cleanupPeriodDays` retention behavior, and native CLI flags, see the [Claude Code session history guide](/guides/claude-code-session-history/). To search and replay across Claude Code, Codex, Cursor, and other tools together, see the [cross-agent session history overview](/guides/session-history/).
