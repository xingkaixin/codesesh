---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: droid-session-history
---

Factory Droid saves local session transcripts as JSONL files under `~/.factory/sessions/` (overridable via `FACTORY_HOME_OVERRIDE`, which points to the parent home directory containing `.factory/`). To reopen a session in your terminal, run `droid --resume <session-id>`. To search prompts, tool output, subagent sessions, and touched files across repositories locally, run `npx codesesh --agent droid --days 0`.

## Where Factory Droid stores session files

- **Session transcripts:** `~/.factory/sessions/` (scanned up to two directory levels deep for `*.jsonl` files)
- **Custom model definitions:** `~/.factory/settings.json` (`customModels` entries are resolved automatically when mapping model names)
- **Environment override:** Set `FACTORY_HOME_OVERRIDE` to replace `~` so CodeSesh reads `$FACTORY_HOME_OVERRIDE/.factory/sessions/`

## Resume a Factory Droid session from the CLI

Resume an existing thread directly when you have its ID:

```sh
droid --resume <session-id>
```

When you do not know the session ID, search across repositories in CodeSesh first and copy the `droid --resume <session-id>` command from the session detail page.

## Search and replay Droid history with CodeSesh

Scan all local Droid sessions:

```sh
npx codesesh --agent droid --days 0
```

Scope to the current repository:

```sh
npx codesesh --agent droid --days 0 --cwd .
```

In the Web UI at `http://localhost:4521`, you can:

- **Search messages and tool output:** Filter prompts, responses, shell commands, and touched files across repositories.
- **Inspect nested subagent sessions:** Keep child runs organized beneath their parent thread.
- **Review session-level usage:** Droid records token totals per session rather than per individual turn; CodeSesh attributes a session's tokens and estimated cost (including subagents) to the root session's last active day.

## Troubleshoot missing Droid sessions

- **Check `FACTORY_HOME_OVERRIDE`.** Remember this variable replaces the home directory (`~`), so `.factory/sessions/` must exist inside it.
- **Pass `--days 0`.** Plain `npx codesesh` defaults to the last 7 local calendar days.
- **Check older records without model or working directory.** Older Droid sessions missing a recorded model or project path still appear for reading, without estimated cost or repository grouping.

Compare paths across other tools in the [session history paths comparison](/guides/session-history/), or inspect spend in the [token usage and cost tracking guide](/guides/usage-and-costs/).
