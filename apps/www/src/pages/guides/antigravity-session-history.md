---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: antigravity-session-history
---

Antigravity stores local conversations as individual SQLite databases under `~/.gemini/antigravity/conversations/*.db` (Desktop) and `~/.gemini/antigravity-cli/conversations/*.db` (CLI), plus isolated T3 Code ACP profiles under `~/.t3/userdata/providers/antigravity/`. To search prompts, reasoning, tool calls, nested subagents, and estimated token costs across repositories in one read-only Web UI, run `npx codesesh --agent antigravity,antigravity-cli --days 0`.

## Where Antigravity stores conversation databases

CodeSesh discovers Antigravity Desktop and Antigravity CLI as separate agents using the same read-only SQLite parser:

- **Antigravity Desktop (`antigravity`):** `~/.gemini/antigravity/conversations/*.db` (override with `ANTIGRAVITY_CONVERSATIONS_DIR`)
- **Antigravity CLI (`antigravity-cli`):** `~/.gemini/antigravity-cli/conversations/*.db` (override with `AGY_CONVERSATIONS_DIR`)
- **T3 Code ACP profiles (`antigravity-cli`):** `<T3 home>/userdata/providers/antigravity/<instance>/antigravity-acp/conversations/*.db` (`T3CODE_HOME` defaults to `~/.t3`)

Only local SQLite conversation files are supported. Legacy `.pb` history files are ignored, and cloud-hosted Antigravity Desktop sessions are not indexed because Antigravity streams them from remote servers without writing local `.db` files.

## Browse and search Antigravity sessions with CodeSesh

Because each conversation stores Protobuf-encoded steps inside SQLite, plain text search tools like `grep` or `ripgrep` cannot search past prompts, tool errors, or edited file paths. CodeSesh opens each database in a read-only transaction and indexes everything locally.

Scan both Desktop and CLI/T3 ACP histories:

```sh
npx codesesh --agent antigravity,antigravity-cli --days 0
```

Scope to the current repository:

```sh
npx codesesh --agent antigravity,antigravity-cli --days 0 --cwd .
```

In the local Web UI at `http://localhost:4521`, you can:

- **Search prompts, tool outputs, and touched files:** Match error messages, shell output, and file edits across workspaces.
- **Inspect subagents and tool results:** Follow nested `invoke_subagent` and swarm child conversations, view confirmed tool outputs and explicit errors, and separate requested edits from confirmed writes.
- **Review estimated token spend:** Inspect per-request input, output, reasoning, and prompt-cache tokens with model-based USD estimates.

Antigravity support is marked **partial** because it relies on reverse-engineered SQLite Protobuf fields and does not expose a CLI resume command in CodeSesh.

## Troubleshoot missing Antigravity conversations

- **Check `AGY_CONVERSATIONS_DIR`.** Setting `AGY_CONVERSATIONS_DIR` restricts `antigravity-cli` to that single directory and disables automatic T3 Code ACP profile discovery.
- **Pass `--days 0`.** Plain `npx codesesh` defaults to the last 7 local calendar days.
- **Verify database format.** Older `.pb` histories are not supported; only `.db` SQLite files are read.
- **Check whether the session ran in the cloud.** Antigravity Desktop cloud-hosted sessions are fetched from remote servers in memory and are not persisted to `~/.gemini/antigravity/conversations/*.db`, so CodeSesh cannot scan them locally.

Compare paths across other tools in the [session history paths comparison](/guides/session-history/), or check [token usage and costs](/guides/usage-and-costs/) for CLI and dashboard spend reports.
