# CodeSesh

<p align="center">
  <img src="assets/codesesh-logo-kinetic.svg" alt="CodeSesh Logo" width="128" height="128">
</p>


> **One place to see every AI coding session you've ever had.**

[Website](https://codesesh.xingkaixin.me/) · [Session history guides](https://codesesh.xingkaixin.me/guides/session-history/) · [Token usage & costs](https://codesesh.xingkaixin.me/guides/usage-and-costs/) · [Installation guide](https://codesesh.xingkaixin.me/guides/getting-started/)

You use several AI coding agents, and their sessions are scattered across your filesystem. **CodeSesh** finds them and puts them in one Web UI.

---

## Why CodeSesh?

Each AI coding agent keeps its history in its own format and hidden directory. You can't search across them, compare costs, or get back to a conversation from three weeks ago.

CodeSesh does three jobs:

### Find

- **Instant command palette & structured search.** Press `⌘K` / `Ctrl+K` to search live over the current view (with a preview pane on wide screens, quick access to bookmarked sessions, and quick navigation), or expand to full-page structured search to filter titles, messages, tool output, and file paths by agent, project, smart tag, tool, file activity, and cost. Chinese substrings and code identifier parts match, message results open at the first hit, and browser Back returns to your results from full-page search
- **Projects.** Group sessions by repository identity across agents, with subagent sessions nested under their parent
- **File activity.** Jump to files that were read, edited, created, deleted, or moved, and find the sessions that touched them
- **Bookmarks and aliases.** Pin important sessions in the sidebar, open bookmarked sessions from the sidebar or command palette, and give them names that carry through search and activity views
- **Time ranges.** Switch between rolling presets, all history, or a custom range without restarting

### See

- **Dashboard.** Summary KPIs, recent sessions, daily token activity, model and agent breakdowns, work types (smart tags), and active hours for the selected range
- **Tokens and cost.** Token totals, cache tokens, recorded costs, and model-based estimates, always labeled as recorded or estimated
- **Model pricing rules.** Map model aliases to catalog prices or set USD rates per million tokens, including free models. Recalculate cached estimates in standalone or Hub mode without rescanning source history
- **Smart tags.** Sessions labeled as bugfix, refactoring, feature work, testing, docs, planning, git, build/deploy, or exploration
- **Session receipts.** Usage by model and token category, exportable as a PNG

### Reuse

- **Full replay.** Messages, tool calls, and reasoning, paged or complete, with your reading position kept. Find text within a session and move between parent and child sessions
- **Markdown export.** Copy a conversation or a single message, or download it as a `.md` file for a new prompt, issue, or note
- **Resume commands.** Copy worktree-aware resume commands for supported agents, with the source machine shown
- **Local CLI & read-only MCP server.** Query local sessions, transcripts, usage reports, and file history from the terminal (`codesesh search`, `codesesh show`, `codesesh usage`) or expose them read-only to MCP-compatible coding agents (`codesesh mcp`)

**Under the hood:** zero configuration, local by default (no account or telemetry), live refresh, an SQLite cache with resumable history indexing, keyboard navigation, light and dark themes, and an English, Simplified Chinese, and Japanese UI.

---

## Multiple machines with Hub and Worker

Run `codesesh hub` for a query-only Web UI and pair an independent `codesesh worker` on each machine you want to collect from. The source-node panel guides pairing, shows collection health, and manages rescans and Worker replacement. User-level background service commands are available on macOS, Linux, and Windows. See the [Hub/Worker guide](docs/guides/hub-worker.md) for setup, migration, and recovery.

## Supported agents

<!-- repo-fact:agents:start -->

| Agent           | Status          | Usage | Recorded cost | Tool results | Reasoning | Session tree | Resume |
| --------------- | --------------- | ----- | ------------- | ------------ | --------- | ------------ | ------ |
| Claude Code     | Supported       | ✓     | —             | ✓            | ✓         | ✓            | ✓      |
| Qoder           | Supported       | ✓     | —             | ✓            | ✓         | ✓            | ✓      |
| Qoder CN        | Supported       | ✓     | —             | ✓            | ✓         | ✓            | ✓      |
| Cursor          | Supported       | ◐     | —             | ✓            | —         | —            | —      |
| Droid           | Supported       | ◐     | —             | ✓            | ✓         | ✓            | ✓      |
| Kimi-Cli        | Supported       | ◐     | —             | ✓            | ✓         | —            | ✓      |
| Kimi-Code       | Supported       | ✓     | —             | ✓            | ✓         | ✓            | ✓      |
| Codex           | Supported       | ✓     | —             | ✓            | ✓         | ✓            | ✓      |
| Grok            | Supported       | ✓     | ✓             | ✓            | ✓         | ✓            | ✓      |
| Pi              | Supported       | ✓     | ✓             | ✓            | ✓         | ✓            | ✓      |
| Pi Roam         | Supported       | ✓     | ✓             | ✓            | ✓         | ✓            | —      |
| oh-my-pi        | Supported       | ✓     | ✓             | ✓            | ✓         | ✓            | ✓      |
| OpenCode        | Supported       | ✓     | ✓             | ✓            | ✓         | ✓            | ✓      |
| ZCode           | Supported       | ◐     | ✓             | ✓            | ✓         | ✓            | —      |
| MiniMax Code    | Supported       | ✓     | ✓             | ✓            | ✓         | ✓            | ✓      |
| DSH             | Supported       | ✓     | —             | ✓            | ✓         | ✓            | —      |
| Dim             | Supported       | ✓     | —             | ✓            | ✓         | ✓            | —      |
| DeepChat        | Supported       | ✓     | —             | ✓            | ✓         | ✓            | —      |
| Cherry Studio   | Supported       | ✓     | ✓             | ✓            | ✓         | —            | —      |
| Antigravity Desktop | Partial support | ✓     | —             | ✓            | ✓         | ✓            | —      |
| Antigravity CLI | Partial support | ✓     | —             | ✓            | ✓         | ✓            | —      |
| Gemini CLI      | Supported       | ✓     | —             | ✓            | ✓         | ✓            | ✓      |

<!-- repo-fact:agents:end -->

✓ available · ◐ partial (for example, input and output tokens only) · — not available. When an agent records no cost or a cost of 0, CodeSesh estimates cost from model prices.

Dedicated guides: [Claude Code session history](https://codesesh.xingkaixin.me/guides/claude-code-session-history/) · [Codex CLI session history](https://codesesh.xingkaixin.me/guides/codex-session-history/) · [OpenCode session history](https://codesesh.xingkaixin.me/guides/opencode-session-history/) · [Cursor chat history](https://codesesh.xingkaixin.me/guides/cursor-session-history/) · [Gemini CLI](https://codesesh.xingkaixin.me/guides/gemini-cli-session-history/) · [Antigravity](https://codesesh.xingkaixin.me/guides/antigravity-session-history/) · [Pi](https://codesesh.xingkaixin.me/guides/pi-session-history/) · [Droid](https://codesesh.xingkaixin.me/guides/droid-session-history/) · [Kimi CLI](https://codesesh.xingkaixin.me/guides/kimi-session-history/) · [Token usage & costs](https://codesesh.xingkaixin.me/guides/usage-and-costs/).

oh-my-pi reads the default profile from `~/.omp/agent/sessions`, or from `$XDG_DATA_HOME/omp/sessions` on macOS and Linux when `$XDG_DATA_HOME/omp` exists. Subagent and advisor transcripts appear as child sessions. Named profiles and `model_usage` records (model calls outside the transcript, such as title generation) are not included yet.

Pi Roam reads multi-instance `server/store.sqlite` and per-session `workers/<id>/store.sqlite` WAL databases from `~/Library/Application Support/Pi/pis` (macOS), `${XDG_DATA_HOME:-~/.local/share}/pi/pis` (Linux), or `%LOCALAPPDATA%\Pi\pis` (Windows); set `PI_ROAM_DATA_DIR` to target a custom `pis` directory or single `--dir` instance. Subagent conversations appear as child sessions without double-counting forked prefixes. Resume commands are not supported. See the [compatibility notes](docs/agents/pi-roam.md).

Antigravity Desktop automatically reads `~/.gemini/antigravity/conversations/*.db`; `ANTIGRAVITY_CONVERSATIONS_DIR` selects another conversation directory. Desktop and CLI appear as separate agents and share the SQLite parser. Only local SQLite histories are supported; legacy `.pb` files and cloud-hosted sessions (which Antigravity does not persist to local disk) are not imported.

Antigravity CLI supports local SQLite conversations, titles, workspace metadata, tool calls, step times, and per-request token usage with model names; cost is estimated from model prices. It also discovers Antigravity ACP profiles under `~/.t3/userdata/providers/antigravity` (`T3CODE_HOME` selects another T3 home), using the same Antigravity agent entry. `AGY_CONVERSATIONS_DIR` selects a single conversation directory instead. Confirmed result text and explicit errors are preserved; numeric tool statuses remain unknown. IDE `.pb` histories are not supported. See the [compatibility notes](docs/agents/antigravity-cli.md).

OpenCode supports V1 SQLite history and the V2 `2.0.15` schema. Set `OPENCODE_DB` to select a custom database (relative to `XDG_DATA_HOME/opencode`, or `~/.local/share/opencode` by default). While OpenCode migrates V1 history to V2, sessions not yet copied are read from the V1 tables; session totals prevent copied fork history from being counted again. See the [compatibility design](docs/agents/opencode-v2.md) for supported messages and validation limits.

Droid reads Factory sessions from `~/.factory/sessions` and `~/.factory/projects`; set `FACTORY_HOME_OVERRIDE` to use another home directory. Droid stores usage per session, so the Dashboard counts a session's tokens and estimated cost, including its subagents, on the root session's last active day. Older sessions without a recorded model or working directory show no cost or project.

MiniMax Code supports CLI 0.4.12 `v2/sqlite/runtime-state.sqlite`, including session trees, reasoning, tools, and usage. Discovery selects the first database under `~/.minimax` or `~/.minimax-code`; `MINIMAX_DATA_DIR` takes precedence over `MAVIS_DATA_DIR`. Refresh detects updates and removals as well as new messages. Media retains available references; legacy ledger layouts and Desktop compatibility are unverified. See the [integration design](docs/agents/minimax-code.md).

Dim reads Rust channel SQLite stores (`rust/dimcode.sqlite`) across `~/.dimcode`, `~/.dimcode-alpha`, and `~/.dimcode-nightly`, including timelines, reasoning, tool results, token usage, and subagent session trees; set `DIMCODE_HOME` to target a single home directory. Resume commands are not supported. See the [compatibility notes](docs/agents/dim.md).

DeepChat supports the current unencrypted `app_db/agent.db`, including native and ACP sessions.
Set `DEEPCHAT_USER_DATA_DIR` to override its user data directory. Legacy `chat.db`,
SQLCipher-encrypted databases, and resume commands are not supported. ACP sessions are counted
under DeepChat; records also discovered from an external agent are not deduplicated.

Cherry Studio supports 2.x `Data/cherrystudio.sqlite`: Agent sessions (Claude Code, Pi, DSH)
and the selected branch of assistant chats. Chat messages and usage follow that branch;
alternative replies are excluded. Chats are grouped under the user data directory, while Agent
sessions retain their workspace. Set `CHERRYSTUDIO_USER_DATA_DIR` for custom or portable data
directories. Message usage is counted once from Cherry's stored statistics. Nonzero USD costs
are preserved; zero USD costs and other currencies use USD model estimates when pricing is
available. Legacy 1.x `agents.db`, independent subagent session trees, and resume commands
are not supported. Sessions are attributed to Cherry Studio without cross-agent deduplication.

To add an agent, see the [extension checklist](#extending).

---

## Quick start

### Prerequisites

<!-- repo-fact:node-version:start -->

- Node.js 22+ for the npm launcher; the standalone native executable does not require Node.
  Source builds use Node 24 from `mise.toml` and Rust from `rust-toolchain.toml`

<!-- repo-fact:node-version:end -->

<!-- repo-fact:pnpm-version:start -->

- pnpm 12.29.0 for building from source

<!-- repo-fact:pnpm-version:end -->

Native targets are macOS arm64/x64, Linux x64 GNU with **glibc 2.35 or later**, and Windows x64.
Linux CI and release validation use Ubuntu 22.04. Older glibc, musl, and Linux arm64 are not supported
by this release.

### Install & run

```bash
# Run the published CLI
npx codesesh
```

Your browser will open at `http://localhost:4521`. If that default port is busy, CodeSesh automatically tries the next available port.

### Native installation (no Node.js required)

macOS / Linux x64 (glibc 2.35+):

```sh
curl -sSfL https://codesesh.xingkaixin.me/install.sh | sh
codesesh
```

The default directory is `~/.local/bin`. Run the installer again to update. To select a version or directory:

```sh
curl -sSfL https://codesesh.xingkaixin.me/install.sh | CODESESH_VERSION=1.1.1 CODESESH_INSTALL_DIR="$HOME/.local/bin" sh
```

macOS (Homebrew):

```sh
brew install xingkaixin/tap/codesesh
codesesh
# Update
brew upgrade codesesh
```

Windows x64 (install Scoop first):

```powershell
scoop bucket add xingkaixin https://github.com/xingkaixin/scoop-bucket
scoop install xingkaixin/codesesh
codesesh
# Update
scoop update codesesh
```

Stop CodeSesh before updating, then restart it. Each channel manages its own installation; check PATH
if you have installed through multiple channels. The shell installer does not edit shell configuration
or overwrite symlinks. Uninstall with `brew uninstall codesesh`, `scoop uninstall codesesh`, or remove
`codesesh` from the shell installer's directory. User configuration and indexes are retained.

### Build from source

```bash
git clone https://github.com/xingkaixin/codesesh.git
cd codesesh

pnpm install
pnpm build
pnpm serve
```

The local server runs the Rust executable with its embedded Web UI. Build the Web assets before
compiling a release executable; `pnpm build` runs both steps in that order.

---

## Usage

### Basic usage

```bash
# Start the web UI (default port 4521)
npx codesesh

# Choose a custom starting port
npx codesesh --port 8080
npx codesesh -p 8080

# Start without auto-opening the browser
npx codesesh --no-open
```

### Filter by time

```bash
# Only show sessions active in the last 3 local calendar days
npx codesesh --days 3

# Show all sessions (no time limit)
npx codesesh --days 0

# Show sessions active on or after a specific date (overrides --days)
npx codesesh --from 2025-01-01

# Show sessions within a date range
npx codesesh --from 2025-01-01 --to 2025-03-31
```

### Filter by directory

```bash
# Only show sessions from the current project
npx codesesh --cwd .

# Only show sessions from a specific path
npx codesesh --cwd /Users/you/projects/my-app
```

### Filter by agent

```bash
# Only show Claude Code sessions
npx codesesh --agent claudecode

# Only show Cursor sessions
npx codesesh --agent cursor

# Multiple agents, comma-separated
npx codesesh --agent claudecode,cursor
```

### Open a specific session

```bash
# Jump directly to a session by agent and ID
npx codesesh --session claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8
```

### JSON output (for scripting)

```bash
# Print the session index as JSON instead of starting the server
npx codesesh --json
npx codesesh -j
```

The output is an index with an `agents` summary and a `sessions` array. Each session entry holds
metadata only: reference, title, directory, project identity, timestamps, token/cost stats and
smart tags. It does **not** include messages, tool calls, reasoning or file activity, so it is not
a backup of your history. Session content stays in each
agent's own data directory.

### Local CLI queries and read-only MCP server

Search and read local sessions without starting the Web server or mutating agent history:

```bash
# Search across all cached sessions (omitting --days searches all time)
codesesh search "auth middleware" --agent claudecode --cwd . --limit 10
codesesh search --tag bugfix --file-kind edit --json

# Inspect a session's metadata and messages (replace with a reference from `codesesh search`)
codesesh show claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8 --limit 20 --no-tools
# Pass --json to include structured metadata, messages, and fileActivity
codesesh show claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8 --role assistant --json

# Show daily, weekly, monthly, or per-session token and cost usage reports
codesesh usage daily --days 7 --breakdown
codesesh usage session --limit 20 --json

# Run a local read-only stdio MCP server (JSON-RPC 2.0 over stdin/stdout)
codesesh mcp
```

`codesesh mcp` exposes four read-only tools:

- `list_recent_sessions` — list recent sessions filtered by agent, project, or days
- `search_sessions` — full-text, CJK, and structured filter search across sessions
- `get_session` — read metadata, file activity, and paginated messages for one session
- `get_file_history` — find sessions that read, edited, wrote, or deleted matching file paths

Example MCP client configuration:

```json
{
  "mcpServers": {
    "codesesh": {
      "command": "codesesh",
      "args": ["mcp"]
    }
  }
}
```

Pass `--no-cache` to scan local agent sources into an ephemeral cache without writing the persistent cache or creating/migrating `state.db` (existing `state.db` pricing overrides are still loaded read-only when present). When another CodeSesh instance holds the cache lock, or on a Hub/Worker home directory, query commands open the existing cache read-only when present; if no cache exists yet, they scan available local sources into an ephemeral cache (or query an empty ephemeral cache if no local sources exist — returning empty lists for search/list queries and `Session not found` for `show` / `get_session`) without modifying Hub or Worker state.

### CLI options reference (default command)

These flags and defaults apply when running `codesesh` without a subcommand (`search`, `show`, and `usage` define their own defaults and `--json` output shapes as shown above; `mcp` communicates over stdio JSON-RPC):

| Flag | Alias | Default | Description |
|------|-------|---------|-------------|
| `--port` | `-p` | `4521` | HTTP server starting port; falls back to the next available port if busy |
| `--host` | — | `127.0.0.1` | HTTP server bind address(es), comma-separated (e.g. `127.0.0.1,192.168.1.20,mac.tailnet.ts.net` or `0.0.0.0`); non-loopback entries require `--remote-access` |
| `--auth` | — | `false` | Require an API access token for local access |
| `--no-auth` | — | `false` | Disable API access token authentication, including with `--remote-access` (conflicts with `--auth`) |
| `--remote-access` | — | `false` | Allow network or reverse-proxy exposure; requires an API access token unless `--no-auth` is set |
| `--tls-cert` | — | — | Path to a TLS certificate; serves remote access over HTTPS |
| `--tls-key` | — | — | Path to the private key matching `--tls-cert` |
| `--trust-proxy` | — | `false` | A reverse proxy in front of CodeSesh terminates TLS |
| `--public-url` | — | — | Public HTTPS origin used with `--trust-proxy` for startup links and same-origin checks |
| `--days` | `-d` | `7` | Only include sessions active in the last N local calendar days (`0` = all time) |
| `--cwd` | — | — | Filter to sessions from a project directory (`.` = current dir) |
| `--agent` | `-a` | all | Filter to specific agent(s), comma-separated |
| `--from` | — | — | Sessions active on or after this date `YYYY-MM-DD` (overrides `--days`) |
| `--to` | — | — | Sessions active on or before this date `YYYY-MM-DD` |
| `--session` | `-s` | — | Directly open a session (`agent://session-id`) |
| `--json` | `-j` | `false` | Print the session index as JSON and exit (metadata only, no messages) |
| `--no-open` | — | `false` | Don't auto-open the browser |
| `--trace` | — | `false` | Print performance trace logs |
| `--cache` | — | `true` | Use cached scan results when available (`--no-cache` disables persistent cache) |
| `--clear-cache` | — | `false` | Clear scan cache before starting |
| `-v` | — | — | Print version number |
| `-h` / `--help` | — | — | Show help |

Local access does not require an API token by default. Use `--auth` to enable token authentication
on the loopback listener. Without it, other users and processes on the same machine can access
indexed sessions and write APIs. Host and cross-origin request checks remain enabled.

`--remote-access` enables token authentication by default, including when the backend listens on
loopback behind a reverse proxy. Pass `--no-auth` alongside `--remote-access` to disable browser/API
token checks on a trusted private network (such as Tailscale) or behind an authenticating reverse
proxy; cross-origin checks and Worker pairing/upload credentials remain enforced. Non-loopback binding requires `--remote-access`. A trusted proxy
also requires a loopback `--host` and an HTTPS `--public-url`. When authentication is enabled, each
server process generates a fresh token and includes it in the startup URL. Treat that URL as a
password: do not share or persist it. Worker pairing and upload credentials are unchanged.

A token authenticates the requester but does not encrypt traffic. Without TLS the token and the full
session content travel the network in the clear, and the token in the URL can end up in reverse
proxy access logs. Pick one of:

```bash
# CodeSesh terminates TLS
npx codesesh --host 0.0.0.0 --remote-access --tls-cert ./cert.pem --tls-key ./key.pem

# A reverse proxy terminates TLS; CodeSesh stays bound to loopback
npx codesesh --host 127.0.0.1 --remote-access --trust-proxy \
  --public-url https://codesesh.example.com
```

`--trust-proxy` requires every API request to arrive with `X-Forwarded-Proto: https` and refuses it
otherwise. That header validates the proxy's forwarding configuration; it cannot prove which client
sent it. CodeSesh therefore enforces a loopback backend so network clients cannot reach the HTTP
listener directly. The printed and automatically opened startup URL uses `--public-url`.

Using `--remote-access` without either TLS option still starts on a non-loopback address and prints
a warning that the transport is unencrypted.

Model estimates use [models.dev](https://models.dev/api.json), cached in `~/.codesesh/models-dev-pricing.json` for 24 hours. Startup does not wait for the network. It uses cached prices, even expired ones, or bundled prices when no usable cache exists. Once the server is running, a background task downloads new prices when the cache is missing or expired, with a 10-second timeout, and checks again every 6 hours. `--json` runs use local prices and do not refresh them. Network failures keep the current prices.

In the **Model pricing** drawer, select **Update models and prices** to download the catalog immediately. New models are searchable as soon as the catalog is published. The drawer shows when history is being repriced, including sessions that previously lacked a model price. It refreshes the unmatched list when that finishes. Existing pricing rules stay in effect.

---

## Web UI walkthrough

Once CodeSesh is running, here's what you'll find:

1. **Dashboard.** Start from summary KPIs, a compact recent sessions list, daily token activity, model and agent breakdowns, work types by smart tag, and active hours for the selected date range.
2. **Instant command palette & structured search.** Press `⌘K` / `Ctrl+K` (or click Search in the sidebar) to open a floating command palette over the current view with live search, a wide-screen preview pane, quick access to bookmarked sessions, and quick navigation. Press `Shift+Enter` or expand to open full-page structured search with filters for agent, project, tag, tool, file activity, and cost.
3. **Projects.** Browse project-level totals, recent activity, agent mix, scoped dashboards, and sessions for a single repository or project identity.
4. **Sidebar navigation & session tree.** Switch between Overview, Projects, and pinned bookmarks. On agent pages, the sidebar session tree groups sessions by project; on project pages, it shows that project's session tree. The footer separates source status from preferences and the **Pricing** trigger.
5. **Time range control.** Filter the entire Web UI with rolling presets, all history, or a custom date range.
6. **Session list.** Browse your sessions sorted by most recent. Each card shows the session title, working directory, message count, and total cost.
7. **Session aliases, smart tags & bookmarks.** Rename sessions locally, see their intent from smart tags, pin important sessions in the sidebar, and jump to bookmarked sessions from the sidebar or command palette.
8. **Session detail.** Click any session to open a full replay with a compact metrics strip (messages, tool calls, total tokens with cache-hit tooltip when available, and cost labeled when estimated), inline Markdown copy/export, a receipt PNG dialog, user messages, assistant responses with model labels, tool invocations, reasoning steps, tracked file activity, and agent resume command copy.
9. **Keyboard shortcuts.** Open the shortcuts panel (`?`) to view keys for moving between sessions or results, jumping to the first or last item, and opening the command palette.
10. **Live updates.** New or changed local sessions appear in the Web UI automatically while the server is running.

---

## Development

```bash
# Build all packages
pnpm build

# Clean build artifacts
pnpm clean

# Lint
pnpm lint
pnpm lint:fix

# Format
pnpm format
pnpm format:check

# Test
pnpm test
pnpm test:watch

# Performance benchmark
pnpm bench:perf

# Deploy landing page to Cloudflare Workers
pnpm deploy:www
```

Rust backend tests run through Cargo. Playwright exercises the browser against
the native server. Backend process contracts provide a separate compatibility check.

The landing page deploys to the `codesesh` Worker at `codesesh.xingkaixin.me`.
Use the globally installed `cf` CLI managed by mise, already authenticated with
Cloudflare; do not add `cf` or Wrangler as a project dependency. `pnpm deploy:www`
builds the contract and Astro site, prepares `.cloudflare/output/v0/`, then runs
`cf deploy --prebuilt`. This avoids automatic configuration installing build tools.
The output format is currently cf's v0 beta format, verified with cf 1.0.0-beta.12.
To validate without uploading, run `pnpm --filter @codesesh/contract build`,
`pnpm --filter @codesesh/www build:cf`, then
`(cd apps/www && cf deploy --prebuilt --dry-run)`.

The preparation script generates `_headers` with exact paths for built `/_astro/`
assets and caches them for one year. Workers applies wildcard headers to 404s too,
so exact paths keep missing assets out of that cache policy. HTML and unversioned
files use the Workers defaults. Finder metadata is excluded from deployment.
The deployment explicitly uses trailing-slash URLs and `404-page` handling with
`apps/www/public/404.html`, so missing assets return 404 instead of the homepage.
Analytics uses Umami only; keep Cloudflare Web Analytics injection disabled.

The Pages migration is complete. The retired Pages project can be removed.
Only the production custom domain serves the site; `workers.dev` and version
preview URLs are explicitly disabled in the generated deployment configuration.

### Reproduce required CI checks

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) is the source of truth. CI runs
Rust and frontend checks, browser contracts, and native artifact validation. The following commands
list the workflow's declared checks. Run them in their job order.
Lines containing `${{ matrix.* }}` are CI templates: locally use `pnpm package:artifact` and `pnpm test:e2e`:

<!-- repo-fact:ci-commands:start -->

```bash
node scripts/release-preflight.mjs
node scripts/check-docs-paths.mjs
node scripts/check-docs-facts.mjs
pnpm install --frozen-lockfile
pnpm build:web
pnpm lint
pnpm format:check
pnpm typecheck:e2e
pnpm test
pnpm --filter @codesesh/web... build
pnpm generate:rust-contract
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
pnpm test:rust:platform
pnpm build:rust
node --test scripts/rust/packaging.test.mjs
node --test scripts/rust/publish.test.mjs
node scripts/rust/pack.mjs ${{ matrix.target }} target/release/${{ matrix.executable }}
node scripts/rust/smoke.mjs --contracts
pnpm exec playwright test --project=www-chromium
pnpm exec playwright test --shard=${{ matrix.shard }}/2
```

<!-- repo-fact:ci-commands:end -->

A local run covers the host platform. Native packaging targets macOS arm64/x64, Linux x64 GNU (glibc 2.35+),
and Windows x64; each target still needs its own runner and installed-package checks. See
[the packaging guide](docs/engineering/rust-packaging.md).

### Performance benchmark

```bash
# Warm-cache benchmark against an automatically selected representative session
pnpm bench:perf -- --days 0 --iterations 3

# Cold-start benchmark with React render profiling enabled
pnpm bench:perf -- --cold --react-profile --target heaviest --navigation direct
```

### CI and release boundaries

Frontend, contract, documentation, and the complete Rust suite run once on Linux / Node 24.
In CI, Linux and Windows run native packaging, process lifecycle checks, and npm installation checks
on Node 22.0.0 and Node 24; macOS arm64 and Windows x64 run Clippy and `pnpm test:rust:platform`
when Rust or build configuration changes. Release builds, packages, smoke-tests, and runs
`scripts/rust/verify-set.mjs` across all four native targets.
See [the test policy](docs/engineering/testing.md) for the platform selection. Legacy Node differential suites
have been retired. The pinned Node package remains available only for manual performance benchmarks.

Version and changelog updates do not publish packages. The Release workflow only runs for `v*` tags; publication requires separate
authorization and completion of the [release checklist](docs/engineering/release-guide.md).

### Dev workflow

Build and start the native app:

```bash
pnpm dev
```

After backend or embedded Web changes, rebuild and restart the process. `pnpm serve` starts an
existing build. To pass arguments directly after a build:

```bash
./target/release/codesesh --cwd . --days 3
```

The separate Astro site supports `pnpm dev:www`.

### Project structure

```text
crates/codesesh-core/src/agents/       Agent adapters and source parsing
crates/codesesh-core/src/discovery/    Discovery, incremental scans, and backfill
crates/codesesh-core/src/runtime/      Watcher, single writer, and publication
crates/codesesh-core/src/storage/      SQLite schema, migrations, messages, and FTS
crates/codesesh-core/src/pricing/      Model prices and fixed pricing generations
crates/codesesh-core/src/analytics/    Dashboard and project aggregation
crates/codesesh-core/src/search/       Structured search and file activity
crates/codesesh-core/src/state/        Bookmarks and aliases
crates/codesesh-cli/src/               Clap CLI, Axum HTTP, local queries, stdio MCP, embedded Web, and logs
crates/codesesh-cli/npm/               Thin npm launcher
packages/contract/src/                Browser-safe contracts and pure logic
packages/contract/src/generated/      Rust-generated TypeScript wire types
apps/web/                            Solid application
apps/www/                            Astro product site
scripts/rust/                        Native build, packaging, and benchmarks
```

`docs/architecture.md` describes how a scan flows through these; `docs/design/sqlite-storage.md` covers
the cache and search index; `docs/engineering/performance.md` describes what guards performance and where to add
a new guard.

### Extending

Agent source parsing and browser presentation have explicit registration points:

1. Add a Rust adapter under `crates/codesesh-core/src/agents/` and register its scan entry.
2. Add default paths and environment overrides in `crates/codesesh-core/src/discovery/paths.rs`.
3. Edit public metadata and presentation capabilities in `crates/codesesh-core/src/agents/catalog.json`,
   then run `pnpm generate:rust-contract`. The browser catalog is generated from this single source.
4. Add its SVG to `apps/web/public/icon/agent/` and `apps/www/public/icon/agent/`.
5. Register any custom tool display in `apps/web/src/components/session-detail/tool-strategy/`.

Use source-format fixtures and process contracts to verify messages, usage, tools, and incremental
updates. Registration checks cover icons, resume declarations, and custom tool strategies.


Local databases, model prices, and logs now default to `~/.codesesh/` (`%USERPROFILE%\.codesesh\`
on Windows). On the first migration, stop older CodeSesh instances and confirm the terminal prompt.
For non-interactive runs, pass `--migrate-data` after stopping older instances. Migration verifies data
before removing old files and reports every retained path. Existing `CODESESH_STATE_DIR` and
`CODESESH_LOG_DIR` overrides remain supported. See [data migration](docs/design/sqlite-storage.md#数据目录迁移).
