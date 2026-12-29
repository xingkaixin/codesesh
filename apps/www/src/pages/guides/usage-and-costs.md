---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: usage-and-costs
---

CodeSesh aggregates token usage and costs from local AI coding session records across 21 supported agents—either directly in your terminal via `codesesh usage` or visually in the local Web UI dashboard. Every figure stays strictly read-only and separates agent-recorded costs from model-price estimates, so you can audit spend by project, model, or time window without uploading session history.

## Print usage and cost reports in the terminal

If you want a quick daily, weekly, monthly, or per-session breakdown without starting the browser UI, run `codesesh usage`:

```sh
npx codesesh usage daily --breakdown
```

Common reporting workflows:

```sh
# Weekly or monthly rollups across all indexed history
codesesh usage weekly --breakdown
codesesh usage monthly --breakdown --timezone Asia/Shanghai

# Top recent sessions scoped to the current repository
codesesh usage session --cwd . --limit 20

# Machine-readable JSON for spreadsheets or team budget scripts
codesesh usage monthly --agent claudecode,codex --json
```

All `codesesh usage` views reuse the same local SQLite index and pricing rules as the Web UI, and accept global filters such as `--days`, `--from`, `--to`, `--agent`, and `--cwd`.

## Open the local token spend dashboard

For visual trend charts, active-hours heatmaps, project rankings, and one-click drill-downs into expensive conversations, start the Web UI:

```sh
npx codesesh --days 0
```

Focus on one repository from its directory:

```sh
npx codesesh --cwd . --days 0
```

By default, `npx codesesh` opens with the last 7 local calendar days. Switch between 7d, 14d, 30d, 90d, All, or a custom date window in the dashboard to recompute KPIs instantly. In Hub mode, use the source selector to compare an individual machine against the combined multi-machine archive.

## Token and recorded cost coverage by agent

Different AI coding agents write different telemetry fields locally. CodeSesh reports what each source records and fills in model-price estimates only when recorded USD cost is absent or zero:

| Agent                                                             | Token usage    | Recorded cost | Notes                                                                 |
| ----------------------------------------------------------------- | -------------- | ------------- | --------------------------------------------------------------------- |
| [Claude Code](/guides/claude-code-session-history/)               | Full           | Estimated     | Input, output, 5m/1h cache write, cache read; subagents rolled up     |
| [Codex](/guides/codex-session-history/)                           | Full           | Estimated     | Rollout JSONL tokens & reasoning; fork usage not double-counted       |
| [OpenCode](/guides/opencode-session-history/)                     | Full           | Recorded ✓    | Reads native cost & token totals from `opencode.db` (V1 & V2)         |
| [Cursor](/guides/cursor-session-history/)                         | Partial        | Estimated     | Available on sessions that include model and token counts             |
| [Gemini CLI](/guides/gemini-cli-session-history/)                 | Full           | Estimated     | Input, output, reasoning, and cached tokens under `~/.gemini/tmp/`    |
| [Pi](/guides/pi-session-history/) / Pi Roam / oh-my-pi            | Full           | Recorded ✓    | Native recorded costs plus per-message token totals                   |
| Grok / MiniMax Code / Cherry Studio                               | Full           | Recorded ✓    | Preserves native USD cost; estimates when cost is missing or zero     |
| [Droid](/guides/droid-session-history/)                           | Partial        | Estimated     | Session-level totals attributed to the root session's last active day |
| [Kimi-Cli / Kimi-Code](/guides/kimi-session-history/)             | Partial / Full | Estimated     | Subagent usage included; estimated from matched model rates           |
| [Antigravity Desktop / CLI](/guides/antigravity-session-history/) | Full           | Estimated     | Per-request tokens & cache fields from SQLite; no recorded USD cost   |

## Read token categories and recorded vs. estimated cost

Besides uncached input and output tokens, supported logs may include reasoning, cache-read, and cache-creation tokens. Avoid summing raw displayed categories blindly against a provider dashboard—some providers include cached or reasoning tokens inside higher-level totals.

CodeSesh distinguishes **recorded cost** (written directly by the agent) from **estimated cost** (calculated from recorded tokens and model unit prices). An unrecognized proxy, Bedrock, Vertex, or aliased model ID can leave a session unmatched—add a custom pricing rule in the Web UI to remap the alias or set manual per-million rates without modifying original transcripts.

## Investigate a surprising total

1. Confirm that the date range, timezone, project, agent, and source-node filters match your intended comparison.
2. Check whether initial backfill indexing has finished or a remote Worker still has pending uploads.
3. Open the highest-spend sessions to inspect which models, subagents, and cache-read ratios drove the total.
4. Compare recorded costs separately from estimated costs.
5. For actual billing or subscription limits (such as Claude Pro/Max or ChatGPT/Codex plans), rely on the provider's invoice—local estimates represent API-equivalent workload rather than flat-rate subscription charges, credits, or discounts.

## Drill down from spend to the conversation

A high-spend day, repository, or model is a starting point for optimization. Click directly into sessions to replay tool calls and context, or read the [Claude Code token usage and cost tracking guide](/guides/claude-code-token-cost/) for prompt-cache accounting and custom pricing rules. To aggregate spend across several machines, see [multi-machine Hub and Worker sync](/guides/multi-machine-sync/), and check [background services](/guides/background-services/) for log locations.
