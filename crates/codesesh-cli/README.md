# CodeSesh

<p align="center">
  <img src="https://codesesh.xingkaixin.me/logo.svg" alt="CodeSesh" width="120" height="120">
</p>

<p align="center"><strong>One place to see every AI coding session you've ever had.</strong></p>

[Website](https://codesesh.xingkaixin.me/) · [Find Claude Code and Codex history](https://codesesh.xingkaixin.me/guides/session-history/) · [Installation guide](https://codesesh.xingkaixin.me/guides/getting-started/)

CodeSesh scans your local machine, finds sessions from supported AI coding agents, and shows them in one Web UI.

## Quick start

```bash
npx codesesh
```

Your browser will open at `http://localhost:4521`. If that default port is busy, CodeSesh automatically tries the next available port.

## Features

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
- **Local CLI & read-only MCP server.** Query local sessions, usage reports, and file history from the terminal (`codesesh search`, `codesesh show`, `codesesh usage`) or via a local read-only stdio MCP server (`codesesh mcp`)

**Under the hood:** zero configuration, local by default (no account or telemetry), live refresh, an SQLite cache with resumable history indexing, keyboard navigation, light and dark themes, and an English, Simplified Chinese, and Japanese UI.

## Multiple machines with Hub and Worker

Run `codesesh hub` for a query-only Web UI and pair an independent `codesesh worker` on each machine you want to collect from. The source-node panel guides pairing, shows collection health, and manages rescans and Worker replacement. User-level background service commands are available on macOS, Linux, and Windows. See the [Hub/Worker guide](https://github.com/xingkaixin/codesesh/blob/main/docs/guides/hub-worker.md) for setup, migration, and recovery.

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

oh-my-pi reads the default profile from `~/.omp/agent/sessions`, or from `$XDG_DATA_HOME/omp/sessions` on macOS and Linux when `$XDG_DATA_HOME/omp` exists. Subagent and advisor transcripts appear as child sessions. Named profiles and `model_usage` records (model calls outside the transcript, such as title generation) are not included yet.

Pi Roam reads multi-instance `server/store.sqlite` and per-session `workers/<id>/store.sqlite` WAL databases from `~/Library/Application Support/Pi/pis` (macOS), `${XDG_DATA_HOME:-~/.local/share}/pi/pis` (Linux), or `%LOCALAPPDATA%\Pi\pis` (Windows); set `PI_ROAM_DATA_DIR` to target a custom `pis` directory or single `--dir` instance. Subagent conversations appear as child sessions without double-counting forked prefixes. Resume commands are not supported. See the [compatibility notes](../../docs/agents/pi-roam.md).

Antigravity Desktop automatically reads `~/.gemini/antigravity/conversations/*.db`; `ANTIGRAVITY_CONVERSATIONS_DIR` selects another conversation directory. Desktop and CLI appear as separate agents and share the SQLite parser. Only local SQLite histories are supported; legacy `.pb` files and cloud-hosted sessions (which Antigravity does not persist to local disk) are not imported.

Antigravity CLI supports local SQLite conversations, titles, workspace metadata, tool calls, step times, and per-request token usage with model names; cost is estimated from model prices. It also discovers Antigravity ACP profiles under `~/.t3/userdata/providers/antigravity` (`T3CODE_HOME` selects another T3 home), using the same Antigravity agent entry. `AGY_CONVERSATIONS_DIR` selects a single conversation directory instead. Confirmed result text and explicit errors are preserved; numeric tool statuses remain unknown. IDE `.pb` histories are not supported. See the [compatibility notes](../../docs/agents/antigravity-cli.md).

OpenCode supports V1 SQLite history and the V2 `2.0.15` schema. Set `OPENCODE_DB` to select a custom database (relative to `XDG_DATA_HOME/opencode`, or `~/.local/share/opencode` by default). While OpenCode migrates V1 history to V2, sessions not yet copied are read from the V1 tables; session totals prevent copied fork history from being counted again. See the [compatibility design](../../docs/agents/opencode-v2.md) for supported messages and validation limits.

Droid reads Factory sessions from `~/.factory/sessions` and `~/.factory/projects`; set `FACTORY_HOME_OVERRIDE` to use another home directory. Droid stores usage per session, so the Dashboard counts a session's tokens and estimated cost, including its subagents, on the root session's last active day. Older sessions without a recorded model or working directory show no cost or project.

MiniMax Code supports CLI 0.4.12 `v2/sqlite/runtime-state.sqlite`, including session trees, reasoning, tools, and usage. Discovery selects the first database under `~/.minimax` or `~/.minimax-code`; `MINIMAX_DATA_DIR` takes precedence over `MAVIS_DATA_DIR`. Refresh detects updates and removals as well as new messages. Media retains available references; legacy ledger layouts and Desktop compatibility are unverified. See the [integration design](../../docs/agents/minimax-code.md).

Dim reads Rust channel SQLite stores (`rust/dimcode.sqlite`) across `~/.dimcode`, `~/.dimcode-alpha`, and `~/.dimcode-nightly`, including timelines, reasoning, tool results, token usage, and subagent session trees; set `DIMCODE_HOME` to target a single home directory. Resume commands are not supported. See the [compatibility notes](../../docs/agents/dim.md).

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

## Usage

```bash
# Start the web UI (default port 4521)
npx codesesh

# Choose a custom starting port
npx codesesh --port 8080

# Only show sessions active in the last 3 local calendar days
npx codesesh --days 3

# Jump directly to a session
npx codesesh --session claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8

# Filter to sessions from current project
npx codesesh --cwd .

# Only show specific agent
npx codesesh --agent claudecode

# Print the session index as JSON instead of starting the server
npx codesesh --json

# Search local sessions from the CLI (omitting --days searches all time; pass --json for JSON results)
npx codesesh search "auth middleware" --agent claudecode --cwd .

# Inspect a session's metadata and messages (replace with a reference from `codesesh search`; add --json for fileActivity)
npx codesesh show claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8 --limit 20

# Show daily, weekly, monthly, or per-session token and cost usage reports
npx codesesh usage daily --days 7 --breakdown

# Start a local read-only stdio MCP server (list_recent_sessions, search_sessions, get_session, get_file_history)
npx codesesh mcp

# Show performance trace logs
npx codesesh --trace
```

## CLI options (default command)

These flags and defaults apply when running `codesesh` without a subcommand (`search`, `show`, and `usage` define their own defaults and `--json` output shapes; `mcp` communicates over stdio JSON-RPC):

| Flag        | Alias | Default | Description                                                 |
| ----------- | ----- | ------- | ----------------------------------------------------------- |
| `--port`    | `-p`  | `4521`  | HTTP server starting port; falls back to the next available port if busy |
| `--host`    | —     | `127.0.0.1` | HTTP server bind address(es), comma-separated; non-loopback entries require `--remote-access` |
| `--auth` | — | `false` | Require an API access token for local access |
| `--no-auth` | — | `false` | Disable API access token authentication, including with `--remote-access` (conflicts with `--auth`) |
| `--remote-access` | — | `false` | Allow network or reverse-proxy exposure; requires an API access token unless `--no-auth` is set |
| `--tls-cert` | — | — | Path to a TLS certificate; serves remote access over HTTPS            |
| `--tls-key` | — | — | Path to the private key matching `--tls-cert`                          |
| `--trust-proxy` | — | `false` | A reverse proxy in front of CodeSesh terminates TLS                    |
| `--public-url` | — | — | Public HTTPS origin used with `--trust-proxy` for startup links       |
| `--days`    | `-d`  | `7`     | Only include sessions active in the last N local calendar days (`0` = all time) |
| `--cwd`     | —     | —       | Filter to sessions from a project directory                 |
| `--agent`   | `-a`  | all     | Filter to specific agent(s), comma-separated                |
| `--from`    | —     | —       | Sessions active on or after this date `YYYY-MM-DD`          |
| `--to`      | —     | —       | Sessions active on or before this date `YYYY-MM-DD`         |
| `--session` | `-s`  | —       | Directly open a session (`agent://session-id`)              |
| `--json`    | `-j`  | `false` | Print the session index as JSON and exit (metadata only)    |
| `--no-open` | —     | `false` | Don't auto-open the browser                                 |
| `--trace`   | —     | `false` | Print performance trace logs                                |
| `--cache`   | —     | `true`  | Use cached scan results when available (`--no-cache` disables persistent cache) |
| `--clear-cache` | — | `false` | Clear scan cache before starting                            |
| `-v`        | —     | —       | Print version number                                        |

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

A token authenticates the requester but does not encrypt traffic. Without TLS, the token and full
session content travel over the network in plaintext, and URL tokens may be recorded in proxy logs.
Use one of these protected transports:

```bash
# CodeSesh terminates TLS
npx codesesh --host 0.0.0.0 --remote-access --tls-cert ./cert.pem --tls-key ./key.pem

# A reverse proxy terminates TLS; CodeSesh stays bound to loopback
npx codesesh --host 127.0.0.1 --remote-access --trust-proxy \
  --public-url https://codesesh.example.com
```

`--trust-proxy` requires `X-Forwarded-Proto: https` on every API request. That header validates the
proxy configuration but cannot identify its sender, so CodeSesh enforces a loopback backend rather
than trusting the header as a network boundary. Startup links use the configured `--public-url`.

## Requirements

<!-- repo-fact:node-version:start -->

- Node.js 22+ for the npm launcher. The standalone native executable does not require Node.

<!-- repo-fact:node-version:end -->

## Links

- [GitHub](https://github.com/xingkaixin/codesesh)
- [Issues](https://github.com/xingkaixin/codesesh/issues)

## License

MIT

Supported native targets are macOS arm64/x64, Linux x64 GNU with **glibc 2.35 or later**, and
Windows x64. Linux CI and release validation run on Ubuntu 22.04. Older glibc, musl, and Linux arm64
are outside the supported targets for this release.

## Native implementation

The CLI uses Rust, Clap, Axum, Tokio, and SQLite. Web assets are embedded at release build time.
The npm package only selects the platform package and forwards arguments, environment, stdio,
signals, and exit status. It contains no application backend or fallback implementation.

Source builds require the Rust toolchain pinned in `rust-toolchain.toml`, plus Node and pnpm for
Web assets. See the repository's `docs/engineering/rust-packaging.md` for target-specific build and verification.
