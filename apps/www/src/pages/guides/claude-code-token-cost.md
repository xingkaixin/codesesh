---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: claude-code-token-cost
---

Claude Code writes per-request token counts into assistant records under `~/.claude/projects/<encoded-project-path>/<session-id>.jsonl`, but it does not store billed dollar amounts on disk. Running `/cost` inside Claude Code only covers the active session. To track token usage and estimated spend across every local project, model, and date range, run `npx codesesh --agent claudecode --days 0`.

## Where Claude Code logs tokens and how CodeSesh deduplicates them

CodeSesh scans `~/.claude/projects/` (or `$CLAUDE_CONFIG_DIR/projects/` when set) in read-only mode and reads `message.usage` from two kinds of JSONL files:

- **Parent transcripts (`~/.claude/projects/<project>/<session-id>.jsonl`):** Each assistant turn records the model identifier and token counts for that API request.
- **Subagent and workflow transcripts (`<session>/subagents/*.jsonl` and `subagents/workflows/*/agent-*.jsonl`):** Child agent work is written to separate JSONL files. CodeSesh links them under their parent session and rolls their tokens and estimated costs into the session tree and project totals.

During streaming responses, Claude Code can emit multiple JSONL lines for the same API request. CodeSesh deduplicates usage by `requestId` (falling back to `uuid`) and keeps only the latest snapshot per request so partial streaming chunks are never double-counted. Synthetic placeholder entries (`<synthetic>`) and zero-token records from cancelled turns are skipped so they do not skew model or cost totals.

## How token categories, prompt caching, and fast mode work

Claude Code records four core token counters per request:

- **Input (`input_tokens`):** Uncached prompt tokens sent to the model.
- **Output (`output_tokens`):** Generated reply, reasoning, and tool-call argument tokens.
- **Cache read (`cache_read_input_tokens`):** Prompt tokens served from the prompt cache. Long coding threads resend context repeatedly, so cache reads often make up the majority of total tokens at a fraction of the base input rate.
- **Cache write (`cache_creation_input_tokens`):** Tokens written into the prompt cache. When a record separates `ephemeral_5m_input_tokens` and `ephemeral_1h_input_tokens`, CodeSesh prices 5-minute and 1-hour cache writes at their respective rates.

When a request uses fast mode (`usage.speed: "fast"` in the JSONL record), CodeSesh detects the flag and applies that model's fast-mode pricing multiplier to that request instead of pricing it at the standard tier.

## Track Claude Code spend by project, model, and date

Index all local Claude Code history and open the dashboard:

```sh
npx codesesh --agent claudecode --days 0
```

Limit the view to the current repository:

```sh
npx codesesh --agent claudecode --days 0 --cwd .
```

Inside the local Web UI you can:

- **Switch time windows instantly:** CodeSesh defaults to the last 7 local calendar days. Change to 14 days, 30 days, 90 days, all time, or a custom date range to recompute totals and daily trends from local SQLite.
- **Roll up by project and subagent tree:** Compare repositories side by side, then expand a parent session to see whether the main thread or a spawned subagent drove the spend.
- **Inspect model share:** Break down spend across Opus, Sonnet, and Haiku models, then click straight from an expensive session into its full replay.

## Configure custom pricing rules for proxies or aliased models

Because Claude Code does not write provider-billed USD totals to disk, every Claude Code dollar figure in CodeSesh is an **estimated cost** calculated from recorded tokens and model pricing metadata (cached in `~/.codesesh/models-dev-pricing.json` with a bundled fallback snapshot).

If you route Claude Code through an API proxy, AWS Bedrock, Google Vertex, or custom model aliases, some model strings may show as unmatched. Without editing any source JSONL files, you can add a **custom pricing rule** in the CodeSesh Web UI:

- **Remap to an official model:** Point a custom or prefixed model ID at a known official model (for example `claude-sonnet-4-5`) to inherit its base rates, long-context tiers, and service-tier multipliers.
- **Set manual rates:** Enter per-million rates for input, output, cache read, and cache write tokens. Affected sessions recalculate immediately.

When official pricing data later covers that model ID, CodeSesh lets you switch back to official rates with one confirmation.

## Why local estimates differ from Anthropic bills or Pro / Max plans

Local estimates are built for engineering visibility across projects and models, not as a substitute for your provider invoice:

- **Claude Pro and Max subscriptions:** Subscriptions use flat monthly fees and rolling usage limits rather than per-token billing. CodeSesh shows API-equivalent estimated spend so you can compare relative consumption across repositories and models.
- **Anthropic API and cloud provider bills:** Credits, discounts, web-search fees, or requests not captured in local JSONL files will not match the local archive.
- **Pruned local transcripts:** Claude Code removes local JSONL files older than `cleanupPeriodDays` in `~/.claude/settings.json` (30 days by default). Sessions deleted before CodeSesh indexed them cannot be counted.

To inspect the tool calls and context behind an expensive session, continue to the [Claude Code session replay guide](/guides/claude-code-session-replay/). For disk paths and `claude --resume` flags, see [Claude Code session history](/guides/claude-code-session-history/), or compare accounting across multiple agents in the [usage and costs overview](/guides/usage-and-costs/).
