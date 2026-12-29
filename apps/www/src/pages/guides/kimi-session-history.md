---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: kimi-session-history
---

Kimi-Cli stores local sessions under `~/.kimi/sessions/` (overridable via `KIMI_SHARE_DIR`), while Kimi-Code stores sessions under `~/.kimi-code/sessions/` (overridable via `KIMI_CODE_HOME`). To reopen a conversation in your terminal, run `kimi -r <session-id>`. To search prompts, tool output, reasoning, and estimated token costs across both variants in one local Web UI, run `npx codesesh --agent kimi,kimi-code --days 0`.

## Where Kimi-Cli and Kimi-Code store session history

CodeSesh discovers both Kimi CLI variants automatically:

- **Kimi-Cli (`kimi`):** `~/.kimi/sessions/` (set `KIMI_SHARE_DIR` to replace `~/.kimi`)
- **Kimi-Code (`kimi-code`):** `~/.kimi-code/sessions/` (set `KIMI_CODE_HOME` to replace `~/.kimi-code`)

Both stores keep session transcripts locally on disk so CodeSesh can index them in strictly read-only mode.

## Resume a Kimi session from the terminal

Reopen a past session when you have its ID:

```sh
kimi -r <session-id>
```

When you only remember an error message or edited file path, search in CodeSesh first and copy the worktree-aware `kimi -r <session-id>` command from the session detail page.

## Browse and search Kimi history with CodeSesh

Scan both Kimi-Cli and Kimi-Code histories:

```sh
npx codesesh --agent kimi,kimi-code --days 0
```

Focus on the current repository:

```sh
npx codesesh --agent kimi,kimi-code --days 0 --cwd .
```

In the Web UI at `http://localhost:4521`, you can:

- **Search across projects:** Match prompts, assistant replies, tool outputs, and touched file paths across repositories.
- **Replay tool calls and reasoning:** Inspect recorded commands, tool failures, and reasoning steps in chronological order.
- **Track token usage and estimated costs:** Review Kimi-Cli (including subagent usage) and full Kimi-Code token breakdowns with model-based USD estimates.

## Troubleshoot missing Kimi sessions

- **Match `KIMI_SHARE_DIR` and `KIMI_CODE_HOME`.** Start CodeSesh from a shell exporting the same directory overrides used by Kimi.
- **Pass `--days 0`.** Plain `npx codesesh` defaults to the last 7 local calendar days.
- **Include both agent filters.** If you switched between Kimi-Cli and Kimi-Code, pass `--agent kimi,kimi-code` (or drop `--agent`) so sessions from both roots are included.

Compare paths across other tools in the [session history paths comparison](/guides/session-history/), or check spend in the [token usage and cost tracking guide](/guides/usage-and-costs/).
