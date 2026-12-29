---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: pi-session-history
---

Pi stores local session transcripts as JSONL files under `~/.pi/agent/sessions/` (overridable via `PI_CODING_AGENT_DIR`, `PI_CODING_AGENT_SESSION_DIR`, or an absolute `sessionDir` in `~/.pi/agent/settings.json`). To reopen a session in your terminal, run `pi --session <session-id>`. To search prompts, tool calls, subagents, forks, and native recorded costs across repositories in a local Web UI, run `npx codesesh --agent pi --days 0`.

## Where Pi stores session transcripts

CodeSesh checks Pi's session directory in this order:

1. **`PI_CODING_AGENT_SESSION_DIR`:** Direct override pointing to a sessions folder.
2. **`sessionDir` in `~/.pi/agent/settings.json`:** Respected when configured as an absolute path.
3. **Default path (`~/.pi/agent/sessions/`):** Under `~/.pi/agent/` (or `$PI_CODING_AGENT_DIR/sessions/` when `PI_CODING_AGENT_DIR` is set).

If you also use **Pi Roam** (SQLite stores under `~/Library/Application Support/Pi/pis/` on macOS, `~/.local/share/pi/pis/` on Linux, or `%LOCALAPPDATA%\Pi\pis\` on Windows, overridable via `PI_ROAM_DATA_DIR`) or **oh-my-pi** (`~/.omp/agent/sessions/`), CodeSesh discovers them alongside Pi.

## Resume a Pi session from the terminal

When you already have a session ID, resume directly from the CLI:

```sh
pi --session <session-id>
```

When you only remember a code change, error message, or touched file path, search in CodeSesh first and copy the exact worktree-aware `pi --session <session-id>` command from the session detail page.

## Browse and search Pi history with CodeSesh

Scan all local Pi sessions:

```sh
npx codesesh --agent pi --days 0
```

Combine Pi, Pi Roam, and oh-my-pi in one view:

```sh
npx codesesh --agent pi,pi-roam,omp --days 0
```

In the Web UI at `http://localhost:4521`, you can:

- **Search across projects:** Match messages, tool outputs, reasoning, and file paths across repositories.
- **Inspect subagents and fork lineage:** Keep delegate transcripts (including `pi-subagents`) nested under their parent session while showing fork and clone links separately.
- **Track native recorded costs:** Pi writes cost metadata directly, which CodeSesh displays alongside token categories without guessing.

## Troubleshoot missing Pi sessions

- **Check relative `sessionDir` values.** Because Pi resolves relative `sessionDir` entries from whichever directory it was launched in, use an absolute path in `settings.json` or export `PI_CODING_AGENT_SESSION_DIR`.
- **Pass `--days 0`.** Plain `npx codesesh` opens with the last 7 local calendar days.
- **Match environment variables.** Export `PI_CODING_AGENT_DIR` or `PI_CODING_AGENT_SESSION_DIR` in the same shell that starts CodeSesh.

See also the [cross-agent session history comparison](/guides/session-history/) and the [token usage and cost tracking guide](/guides/usage-and-costs/).
