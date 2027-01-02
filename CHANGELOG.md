# Changelog

## [1.6.5] - 2027-01-02

This release adds read-only **Dim** (`arcships/dim` / `dimcode`) multi-channel SQLite session discovery, parsing, and dedicated Web UI tool visualization, bringing supported agents to 22. (#1101)

### Features

- Add **Dim** (`dim`) multi-channel Rust SQLite discovery and parsing across `~/.dimcode/rust/dimcode.sqlite`, `~/.dimcode-alpha/rust/dimcode.sqlite`, and `~/.dimcode-nightly/rust/dimcode.sqlite` (with `DIMCODE_HOME` override and service environment passthrough): open SQLite databases strictly read-only across schema revisions (such as v68 and v75 without requiring optional columns like `archived_at_ms`), decode both `encoding: "event"` and streamed `encoding: "output"` timeline bodies, strip `<dim-*>` runtime blocks and T3 Code ACP wrappers (including truncated auto-titles), aggregate reasoning/text/tool calls per `request_id` with tool deduplication, split `output = completionTokens - reasoningTokens` to prevent double-counting, preserve positive USD recorded costs or estimate from model prices, and link `leader_session_id` and `agent` subagent session trees. (#1101)
- Add the Dim agent icon across `apps/web` and `apps/www` and implement a dedicated Web UI tool strategy (`tool-strategy/dim.ts`) covering `exec`/`exec_stop` (command, non-default cwd, exit code, signal, duration, background task ID), `read`/`write`/`edit` (line-number stripping, syntax highlighting, and structured unified-hunk / edit diffs), `grep`/`glob`, `ask_user` (array and object answers plus timeout/rejected states), `run_js`, `agent`/`member_approval_*`, `todo_write`, `skill`, `web_search`/`web_fetch`, `branch`, `goal_update`, `recall`, `wait`, `request_resource_access`, `browser`, and `generate_image`. (#1101)

### Documentation

- Document Dim support, multi-channel storage paths, `DIMCODE_HOME`, and compatibility boundaries across `docs/agents/dim.md`, `docs/README.md`, `docs/architecture.md`, `README.md`, `README_CN.md`, `crates/codesesh-cli/README.md`, and `apps/www/public/{index.md,llms.txt,llms-full.txt}`. (#1101)

## [1.6.4] - 2027-01-02

This hotfix release prevents a UTF-8 character-boundary panic in `search_text::scrub_blobs()` that could crash the SQLite writer thread and cause Hub write endpoints (including Worker `/api/worker/hello`) to return HTTP 503 when indexing messages containing `"data:"` near multi-byte UTF-8 text. (#1099)

### Bug Fixes

- Search the bounded byte slice `bytes[i + 5..bytes.len().min(i.saturating_add(70))]` with `.windows(8)` instead of slicing `&str` directly in `storage/search_text.rs::scrub_blobs()`, preventing panics when `"data:"` appears within 70 bytes of CJK, ellipsis, or other multi-byte UTF-8 characters during FTS text preparation, and add alignment regression tests covering multi-byte boundaries, trailing `"data:"`, and mixed UTF-8 `data:image/png;base64,...` URIs. (#1099)

## [1.6.3] - 2027-01-02

This release expands multi-root discovery and parser accuracy across Claude Code, Factory Droid, Kimi-Code, Pi, and DSH, delivers broad end-to-end performance improvements across incremental scanning, Solid 2 Web UI rendering, SQLite schema v43/v44 storage and search, CLI/MCP cold-start and `codesesh usage`, streaming Zstd HTTP/SSE delivery, and Worker-to-Hub uploads, and strips inline base64 images on capture with a one-time resumable schema v44 cleanup to reclaim cache disk space. (#1075, #1077, #1079–#1097)

### Features

- Expand Claude Code discovery and token accounting: support `CLAUDE_CONFIG_DIRS` (and trailing `/projects` paths without duplicating `projects/projects`), preserve isolation when `CLAUDE_CONFIG_DIR` or `CLAUDE_CONFIG_DIRS` is explicitly set, and otherwise auto-discover `~/.claude*/projects` siblings, `$XDG_CONFIG_HOME/claude/projects`, and macOS Claude Desktop `local-agent-mode-sessions` with `local_<id>.json` sidecar titles (ignoring `journal.jsonl`); fall back to `ephemeral_5m_input_tokens + ephemeral_1h_input_tokens` when `cache_creation_input_tokens` is absent, and price `usage.iterations` `advisor_message` entries independently per model (`rust-parser-v8`). (#1090)
- Expand Factory Droid support: parse Droid 1.38.0+ `agent_turn_figures` (`figures.tokenUsage.byModel` with custom model resolution and top-level fallback, excluding `childTokenUsage`) as a usage fallback when `.settings.json` is absent or empty, discover and watch `~/.factory/projects` alongside `~/.factory/sessions`, and support `workingDirectory`/`working_directory` headers, `type: "system"` session headers, top-level `tool_call`/`tool_result` records, case-insensitive message roles, and explicit `isError` / nonzero `exitCode` flags (`rust-parser-v7`). (#1089)
- Add Kimi-Code subagents, `forkedFrom` lineage, and injected-message handling: discover all `agents/<agent_id>/wire.jsonl` subagent wires as child sessions (`<session>:<agent_id>`) linked to `main` with titles from `state.json`, resolve `state.json` `forkedFrom` into `parent_reference`, mark `origin.kind == "injection"` user messages as automated so they do not override fallback titles, and enable `sessionTree` in the agent catalog (`rust-parser-v8`). (#1088)

### Bug Fixes

- Honor Pi 1.5.0+ cost provenance by ignoring local catalog estimates when `usage.cost.totalFromProvider` is `false` so CodeSesh pricing, user overrides, and unmatched-model tracking apply cleanly while preserving provider-reported and legacy costs; require a leading `type="session"` header in Pi transcripts so non-session extension logs are rejected cleanly without breaking OMP leading title records (Pi `rust-parser-v11`, oh-my-pi `rust-parser-v8`, Pi Roam `rust-parser-v7`). (#1087)
- Prefer `parentSessionId` before falling back to `parentSession` in DSH (trimmed, non-empty, ignoring self-references) and prioritize `(version, !compressed, mtime)` when choosing a DSH log so same-generation plaintext deterministically beats `.zstd` (`rust-parser-v7`). (#1086)

### Performance

- **Incremental scanning, Worker backfill, and SQLite agents**: Keep multi-page backfills in baseline-only mode across pages to stop re-parsing cold sessions, route `read_dirty()` through `targeted_items()`, reuse `read_live()` inventory on escalation, and retain warm `AgentScanner` state across transient scan errors; point-load Worker baselines via `WorkerStore::load_sessions_by_ids()` and skip no-op `worker_sessions` writes; add targeted incremental discovery for Pi and Grok and scope Antigravity parent-child fingerprints to dependent descendants; replace Cursor `LIKE` scans with B-tree indexed ranges, hash DeepChat image stamps, fast-skip unrelated OpenCode/DeepChat WAL writes via `dbstat` page probes, and eliminate `O(N^2)` Codex exec scans and oversized base64 scanning in `smart_tags`. (#1092)
- **Solid 2 Web UI rendering, memory, and boot**: Short-circuit find-in-session highlights and move Prism theme styling from inline attributes to CSS classes; scope `ExpandedItemsRegistry` signals per item key; cache `Intl` date/number formatters and batch `ScrollArea` DOM reads/writes; add an incremental fast path to `applySessionWindowChanges` in `@codesesh/contract` and cut redundant SSE tree/index rebuilds and cost-filter scans; append session detail display models, height indexes, TOC, and file changes incrementally, pixel-bucket the timeline minimap, and enforce a 48 MiB byte budget on inactive cached session details; remove `SmartMiddleText` sync Range reflows, lazy-load WAV audio chunks, unblock direct session boot fetches, and memoize `solid-query` getters. (#1093)
- **SQLite schema v43 storage, FTS/CJK search, find, and detail streaming**: Add `idx_sessions_pricing_state`, partial `idx_sessions_agent_activity_order`, `idx_file_activity_non_ascii_latest`, and `WITHOUT ROWID` `session_unreconciled_model_usage`, narrow `session_file_activity_path_au` to `AFTER UPDATE OF path`, drop dead indexes, raise read-only SQLite `cache_size` to `-32768` with `temp_store=MEMORY`, and hoist `invalidate_other_generation`; release detail semaphore permits before streaming to prevent slow-client 503 starvation, scan top-level image parts with SWAR instead of substring false positives, and stream unpaginated `/api/sessions` without cloning `SessionHead`; optimize `file_activity` trigram probes and non-ASCII path lookups, `cjk.rs` direct-scan folding and narrowed AND queries, base64/hex stripping with 128 KiB per-message FTS caps, `session_find` UTF-16 escape prefiltering and `parts_json` length gating, and `show --no-tools` row skipping via `has_tools`/`has_non_tool_parts`. (#1094)
- **Startup, pricing cache, CLI/MCP cold-start, and `codesesh usage`**: Stream-deserialize `models-dev-pricing.json` without a DOM and persist generation/checksum metadata so unchanged official catalogs skip full decoding on boot; cover `json_index` head/identity queries via `INDEXED BY idx_sessions_heads`; open read-only `QueryCache` first in standalone CLI and MCP commands before falling back to writable refreshes; query scoped session hierarchies and usage buckets directly in `codesesh usage`; skip macOS `MallocSpaceEfficient=1` self-exec and multi-threaded Tokio setup for one-shot CLI commands and avoid double-opening SQLite on server boot. (#1095, #1097)
- **HTTP compression, SSE resilience, Hub reads, and Worker upload packing**: Pool level-1 Zstd compressors, offload `>=128 KiB` compression to `spawn_blocking`, and stream Zstd for chunked and `>8 MiB` responses; emit `revision` on `sessions-updated`, scope `projectionRelatedSessionHeads` to hierarchy relatives, and collapse lagged SSE buffers into a single `connected` resync frame instead of killing stalled streams; serve `GET /api/nodes` from read connections with weak ETag/304, add a lock-free `dashboard_cache` hit path, and pause node polling in hidden tabs; add adaptive Worker `BatchSizer` with immediate post-drain `hello`, check Hub upload auth/permits before decompressing, parse uploads via a streaming `Visitor`, offload upload prep onto `spawn_blocking`, and replace `O(chunks^2)` chunk scans with a transaction-scoped `ChunkLedger`. (#1096)
- **Inline base64 image stripping and one-time schema v44 cleanup**: Add `WireImageOmittedPart` to the wire contract and strip multi-MB inline base64 image payloads at capture and Hub/local write time across agents (preserving remote `https://`/`file://` URLs, `mime_type`, and tiny `<1024`-char prose data URIs) while avoiding unnecessary disk reads/encoding in DeepChat and DSH; run a one-time, interruptible, resumable schema v44 cleanup (`inline_images_cleanup_v1`) on upgrade to strip historical inline base64 images, clear legacy `tool_metadata_json` while keeping `has_tools`, optimize `message_fts`, and physically `VACUUM` once. (#1097)

### Build

- Speed up CI and Vitest without dropping checks: share Vitest workers for non-mock web tests while isolating mock/stateful suites, stop redundant Rust `build.rs` reruns under `CODESESH_SKIP_WEB_ASSETS=1`, unify workspace `tokio/process` features, reuse preinstalled Chrome for CI E2E and split `CODESESH_E2E_TARGET` (`web`/`www`), switch Linux/macOS Rust CI caching back to `Swatinem/rust-cache`, build throwaway CI release binaries with `opt-level=0`, narrow CI path filters, and remove project-level `mbx` config from `mise.toml`. (#1083, #1091)
- Refresh Rust, npm, and GitHub Actions dependencies: update `zstd` to 0.14.6, `tokio` to 1.55.1, `uuid` to 1.30.0, `async-compression` to 0.4.56, `flate2` to 1.2.0, `astro` to 7.5.3, `@hugeicons/core-free-icons` to 4.5.2, `vite` to 8.4.6, `@fontsource/ibm-plex-mono` to 6.0.1, `@fontsource-variable/montserrat` to 6.0.1, `diff` to 10.0.1, `oxlint` and `@oxlint/plugins` to 1.100.0, `oxfmt` to 0.85.0, `turbo` to 2.11.18, `@astrojs/markdown-satteri` to 0.5.1, `typescript-eslint` to 8.79.0, and `softprops/action-gh-release` to v3.1.1. (#1075, #1077, #1079–#1081, #1084, #1085)

### Documentation

- Document Antigravity cloud-hosted session limitations (cloud sessions run in memory via `backend/cloudproxy` without local SQLite persistence) across `README.md`, `README_CN.md`, `crates/codesesh-cli/README.md`, `docs/agents/antigravity-cli.md`, and the English, Chinese, and Japanese Antigravity guides. (#1082)
- Update the Factory Droid storage path note in `README.md`, `README_CN.md`, and `crates/codesesh-cli/README.md` to include `~/.factory/projects`.

### Compatibility

- `cache.db` upgrades in place from schemas `36..=43` to schema `44`: installs schema v43 columns/indexes without rebuilding tables, then runs a one-time resumable cleanup (`inline_images_cleanup_v1`) that reclaims historical inline base64 images, clears legacy `tool_metadata_json`, optimizes `message_fts`, and runs `VACUUM` once; if interrupted mid-upgrade, startup resumes cleanly from the saved cursor without data loss and skips cleanup on subsequent boots. (#1094, #1097)
- Cached sessions for Claude Code (`rust-parser-v8`), Droid (`rust-parser-v7`), Kimi-Code (`rust-parser-v8`), Pi (`rust-parser-v11`), oh-my-pi (`rust-parser-v8`), Pi Roam (`rust-parser-v7`), and DSH (`rust-parser-v7`) reparse automatically on refresh to pick up the updated parsers. (#1086–#1090)
- Hub v1.6.3 remains backward-compatible with older Workers and defensively strips inline base64 images from legacy Worker uploads while preserving remote image URLs. (#1097)

## [1.6.2] - 2026-12-30

This release redesigns the Hub/Worker pairing workflow with inline topology guides, masked one-time tokens, token refresh revocation, stale pairing-file cleanup, and empty revoked node removal, completes the Web UI migration from React to Solid 2, fixes false missing-source warnings for transient empty sources while preserving Worker retention tracking, and expands the product site with new Antigravity, Pi, Factory Droid, and Kimi CLI guides, localized per-guide OG cards, mobile hero optimizations, and static 301 redirects. (#1069–#1073)

### Features

- Redesign the Worker pairing dialog (`NodePairing` / `PairingTopology`): replace Connection and Run mode dropdowns with full-width `SegmentedControl` tabs, add inline network topology diagrams for `This machine`, `LAN / Private`, and `Public HTTPS`, remove artificial scope lockouts when editing Hub origins (keeping commands visible with highlighted placeholders when empty), mask one-time pairing tokens by default with inline reveal/hide, full-token copy, and manual refresh actions, and accept `replaceToken` in `POST /api/nodes/pairing-token` to atomically revoke the previous unconsumed pairing token on refresh. (#1073)
- Support removing revoked empty remote Worker nodes via `Cache::remove_worker` and `DELETE /api/nodes/{node}` (protecting active nodes, `local`, and revoked nodes with archived history with `409 Conflict`), group revoked nodes separately beneath active nodes in `Source nodes` with a confirmed `Remove node` action, omit revoked zero-session nodes from `SourceFilter`, and clarify LAN / Tailscale private-network HTTP pairing in the pairing modal and `docs/guides/hub-worker.md`. (#1069)

### Bug Fixes

- Clear leftover `~/.codesesh/services/worker.pairing` files on `codesesh worker stop`, tokenless `codesesh worker start`, and after successful foreground/background Worker binds (while keeping pending tokens across `codesesh worker restart`), preventing unconsumed tokens from earlier failed background starts from silently creating duplicate nodes. (#1069)
- Skip false `Missing` source alerts when transient empty sources disappear with zero retained sessions across local runtime and Worker scanning, while tracking `WorkerStore` retained uploaded sessions separately from the active scanner baseline so removing the last collected session file still reports `Missing` immediately (both before and after `reset()`) and restores to `Available` when sessions return. (#1072)

### Refactor

- Migrate `apps/web` completely from React to Solid 2 (`solid-js`, `@solidjs/web`, `@solidjs/router`, `@solidjs/vite-plugin`) and remove all React ecosystem dependencies: introduce Solid 2 bindings over `@tanstack/query-core` (`solid-query.tsx`), self-owned `Dialog` and direct SVG icon primitives, HAST-to-Solid `MarkdownContent`, and `refractor` syntax highlighting (`PrismHighlighter`); clear the pre-hydration `#root` boot shell before Solid `render()`, memoize `SessionDetail` session slices during pagination loads, and refresh clamped scroll anchors in `useTranscriptScroll`. (#1070)

### Documentation & Product Site

- Add English, Chinese, and Japanese guides (plus `GuidePreview` entries, footer/hub links, `index.md`, `llms.txt`, and `llms-full.txt`) for **Antigravity**, **Pi**, **Factory Droid**, and **Kimi CLI** (growing the sitemap from 51 to 63 URLs), deepen the **OpenCode** and **Codex** guides, narrow `/guides/session-history/` into a cross-agent path hub, expand `/guides/usage-and-costs/` with `codesesh usage`, an agent telemetry/cost comparison table, and `FAQPage` structured data, and add direct guide links in `README.md` and `README_CN.md`. (#1071)
- Optimize mobile landing-page hero loading by skipping desktop WebGL/mask assets on narrow viewports (`<= 760px`), move `GuidePreview` directly beneath Quick Reference, preserve localized routes in footer navigation, generate static `301` trailing-slash rules in `assets/_redirects` for Cloudflare Workers Static Assets, and ship `scripts/www-og.mjs` with 28 optimized OG preview cards across English, Chinese, and Japanese (updating `/og-image.png` to 21 agents). (#1071)
- Update Web UI stack references from React to Solid across `README.md`, `README_CN.md`, `apps/www/public/llms-full.txt`, and `docs/engineering/performance.md`. (#1070)

## [1.6.1] - 2026-12-26

This release adds Pi Roam session support and widget visualization (bringing supported agents to 21), delivers broad end-to-end performance improvements across SQLite search, CLI/MCP incremental discovery, watcher startup, Zstd-compressed batched Worker-to-Hub sync, HTTP ETag/deep-link reads, and Web UI rendering/find/scrolling, introduces restrained number transitions, custom overlay scrollbars with track search marks, and paper/clip audio cues, offloads remote pricing catalog parsing off Tokio workers, and streamlines the product site with new Claude Code replay and token cost guides. (#1053–#1057, #1059–#1067)

### Features

- Add Pi Roam (`pi-roam`) SQLite discovery, parsing, and Web UI visualization: read multi-instance `server/store.sqlite` and per-session `workers/<id>/store.sqlite` WAL databases read-only across macOS, Linux, and Windows (plus `PI_ROAM_DATA_DIR`), link subagent conversations without double-counting forked prefixes, parse structured `widget · send` events, recover widget HTML and display names from the server catalog, retain mention image blocks, poll `.sqlite` WAL updates on macOS, and render the Pi Roam icon, HTML/Chord Delta widget views, and readable plugin tool labels. (#1053)
- Add restrained number transitions (`AnimatedNumber`) for Web UI KPIs, micro-counts, and product site `ProductShowcase` counters, alongside custom overlay scrollbars (`ScrollArea`), sticky horizontal scrollbars (`StickyHorizontalScroll`), and a session scrollbar track overlay (`SessionScrollTrackOverlay`) with search marks, ticks, and preview bubbles. (#1054)
- Upgrade Web UI receipt-feed and bookmark add/remove audio feedback in `@codesesh/sound` with dedicated paper and clip WAV samples (`receipt-feed.wav`, `bookmark-add.wav`, `bookmark-remove.wav`). (#1061)

### Bug Fixes

- Fetch `models.dev` remote pricing catalog bytes asynchronously and parse the multi-MB JSON inside `tokio::task::spawn_blocking` before acquiring the pricing write lock, avoiding Tokio worker stalls during background refreshes; seed fresh local pricing caches in `hub_worker` and `pricing_overrides` CLI integration tests (with `no_proxy` and 15s loopback timeouts) to prevent Windows CI timeouts. (#1066)
- Survive mid-body HTTP disconnects in Worker uploads (replacing fixed timeouts), normalize Pi Roam targeted paths on Windows, record creation timestamps in non-Unix MCP `DbIdentity`, and buffer virtualized row height updates before capturing reading anchors in `MessageList` to prevent scroll jumps. (#1053, #1063, #1064, #1065)

### Performance

- **SQLite queries, search, and CLI pagination**: Force primary-key seeks on `session_file_activity` detail queries, extend `idx_message_tools_filter` (adding `source_node_id`) and `idx_file_activity_kind` (`latest_time DESC, count DESC, path`) in place, probe `message_tools` for rare/empty tools before `EXISTS`, replace `search_files` double-joins with small-session seeks, trigram FTS fast paths, and ordered index walks, order multi-term FTS `AND` groups by selectivity, avoid cloning session snapshots in `/api/search`, release detail semaphore permits before streaming, accelerate in-session matches with pure-Han FTS narrowing and bounded parallel scanning, and push `codesesh show` role/offset/limit windows directly into SQL (`load_session_window`). (#1062)
- **Worker-Hub sync and storage**: Compress session snapshots and negotiate Zstd-compressed batched Worker-to-Hub uploads (up to 128 items per batch with bounded Zstd decompression on Hub), reject oversized snapshots before enqueuing chunks, add `O(1)` Worker outbox queue stats (`worker_outbox_meta` and `worker_queue_stats`), skip inline attachment extraction for non-DSH agents, update Hub snapshots incrementally while retaining data versions, and enable incremental cost-fact updates on priced appends. (#1063)
- **Incremental discovery, watcher, MCP, and pricing**: Guard `Cache::reprice` with global and per-agent `repriced_generation` markers and 256-session batches; track per-agent DB stamps and reuse Web/Hub `source_fingerprints` / `database_stamp` in incremental CLI/MCP `json_scan`; cache read-only `QueryCache` and `Pricing` across sequential `codesesh mcp` tool calls; defer initial macOS watcher `metadata_snapshot` to the background task, bound Cursor `workspaceStorage` (depth 2) and Gemini `tmp` `chats/` (depth 4) traversal, scope watch resets to affected roots, and evict `SessionHead` copies after live refreshes to prevent memory retention; remove the redundant `runtime.refresh_all()` rescan storm after pricing refreshes and stream-check `PricingManager::needs_refresh`. (#1064)
- **HTTP and Web UI scale**: Emit ETags on paginated `/api/projects` responses and check `If-None-Match` and catalog caches against `analytics_revision` before acquiring SQLite reader slots; support unbounded `days=0` windows, scoped session projections, and `messageTarget` targeted/windowed session detail loading (`x-codesesh-message-offset` + cursor parity); accelerate in-session find INP with `useDeferredValue`, cached highlight RegExps, single-pass raw text scanning, lazy tool JSON formatting, and isolated expand subscriptions; eliminate scroll thrashing and overlay DOM churn in `ScrollArea`, `SessionScrollTrackOverlay`, `StickyHorizontalScroll`, and `MessageList`; track SSE snapshot revision to skip no-op reconnect resyncs and cap hidden-tab delta accumulation. (#1065)
- **Product site**: Compress `og-image.png` (`775 KB` -> `92 KB`) and trim HTML payload size with external stylesheets (`inlineStylesheets: "auto"`) and a shared `/icons.svg` icon sprite. (#1067)

### Build

- Refresh Rust, npm, and GitHub Actions dependencies: update `icu_locale` to 2.4.1, `libc` to 0.2.192, `@base-ui/react` to 1.10.0, `@tanstack/react-query` to 5.108.9, `react-router-dom` to 7.18.8, `astro` to 7.5.2, `vite` to 8.4.4, `playwright` to 1.66.1, `turbo` to 2.11.17, `softprops/action-gh-release` to v3.1.0, and `jdx/mr-boxington-action` to v1.10.2. (#1055, #1056, #1057, #1059, #1060)

### Documentation

- Add English, Chinese, and Japanese product site guides for **Claude Code session replay** and **Claude Code token usage & costs**, cross-linked across the footer, related guides, `index.md`, `llms.txt`, and `llms-full.txt`. (#1067)
- Document Pi Roam support, storage paths, and compatibility notes across `docs/agents/pi-roam.md`, `README.md`, `README_CN.md`, `crates/codesesh-cli/README.md`, `docs/architecture.md`, and the product site. (#1053)

### Compatibility

- `cache.db` stays on schema 42 and replaces `idx_message_tools_filter` and `idx_file_activity_kind` in place on startup without rebuilding tables or re-scanning history. (#1062)
- `worker.db` upgrades in place from schema 3 to schema 4, migrating pending outbox rows into `worker_outbox_meta` and `worker_queue_stats` for `O(1)` queue status checks. (#1063)
- Hub v1.6.1 remains backward-compatible with older Workers (>= 1.1.1); v1.6.1 Workers enqueue Zstd-compressed snapshot payloads (`compression: "zstd"`) and should pair with a v1.6.1+ Hub (upgrade Hub before Workers). (#1063)

## [1.6.0] - 2026-12-21

This release adds the `codesesh usage` CLI subcommand for terminal token and cost reporting, overhauls parser fidelity across Codex, Antigravity, Grok, Pi, OpenCode V2, DeepChat, and Claude Code, speeds up scanning, FTS/CJK search, model analytics, Hub delta commits, and HTTP state reads, hardens Zstd decompression and Hub upload quotas, and upgrades the Web UI and landing page with decluttered layouts, tactile motion icons, procedural Web Audio feedback, and WCAG 2.2 accessibility improvements. (#1005–#1027, #1029–#1030, #1032–#1039, #1042, #1044–#1048)

### Features

- Add the `codesesh usage` CLI subcommand (`daily`, `weekly`, `monthly`, and `session` modes) with formatted terminal tables and `--json` output, `--breakdown` per-model rows, `--timezone`, `--agent`, `--cwd`, `--limit`, and `--days`/`--from`/`--to` filters backed by shared `codesesh-core` analytics so numbers match the Web UI Dashboard. (#1046)
- Reconcile Codex `event_msg.item_completed` tool items (`CommandExecution`, `FileChange`, `McpToolCall`, `ImageView`, `Extension`, `SubAgentActivity`, and `CollabAgentToolCall`) with V8 `exec` placeholders, background PTY PID pools, and async `cell_id`/`wait` scopes, while extracting plaintext multi-agent peer messages without inflating parent token/cost attribution (`rust-parser-v12`). (#1010)
- Parse Antigravity planner reasoning (step 15), automated notifications (step 101), and API error notices (step 17), map `pending` (1) to `running` and `canceled` (6) to `error`, reject Go zero summary timestamps, and enable reasoning in the agent catalog and docs (`rust-parser-v14` -> `rust-parser-v15`). (#1006)
- Add a lightweight zero-asset Web Audio interaction sound system (`@codesesh/sound`) across both the Web UI and product site, enabled by default with persisted Sound toggles in preferences and the site header plus automatic `prefers-reduced-motion` respect. (#1036, #1039)
- Apply UX and layout polish across the Web UI: pinned drawer headers with inner scroll dividers, flip-aware `PopupMenu` and `SessionTreeSidebar` overlays, separated user toasts and system notices, `Popconfirm` prompts, tiered `EmptyState` views with collapsible error details, decluttered Pricing, Nodes, Search, and Session panels, and tactile motion icons for empty states, search quick-filter stickers, and landing page sections; remove the unused daily token cache filter. (#1011, #1012, #1019, #1020)

### Accessibility

- Add a persisted **Single-key shortcuts** (`On` / `Off`) toggle in Web UI preferences and `ShortcutHelpDialog` to satisfy WCAG 2.2 SC 2.1.4 Character Key Shortcuts. (#1044)
- Extract a shared Base UI `MobileDockTray` dialog (`modal="trap-focus"`) for all five mobile dock trays (Projects, Quick Nav, Bookmarks, Filters, and Files), preventing overlapping dialogs and meeting WCAG 2.2 focus-order and ARIA naming criteria. (#1048)
- Update shared light-mode CSS tokens in `apps/web` and `apps/www` for WCAG 2.2 AA (>= 4.5:1) contrast, introduce shared high-contrast `--focus-ring` tokens and focus utilities (including `TriStateCheckbox`), and align accessible names with visible labels across sidebar, footer, and landing tour tabs. (#1030, #1033, #1035, #1047)

### Bug Fixes

- Read OpenCode V2 `session_part` rows (with fallback to `session_message.data.content`), include them in V2 fingerprints, skip `model-switched` records instead of rendering raw JSON blobs, and skip `api/t3-code`-only system notices (`rust-parser-v9`). (#1005, #1009)
- Fix Pi active-branch `context_edit` deletions and replacements, split `usage.reasoning` from output without double-counting, preserve user and tool-result images as `MessagePart::Image`, expand `codemode` nested calls into structured tool parts, and preserve unpruned error text while skipping zero-usage pricing (`rust-parser-v10`). (#1007)
- Reverse-link Grok subagent sessions from parent `subagent_spawned` events across full and incremental scans (including parent deletion reparsing), normalize `x_search` / `web_search` tool names and titles, compute head stats from surviving records after rewinds, ignore orphan `updates.jsonl` files, and fall back to microsecond timestamps (`rust-parser-v13`). (#1008)
- Strip T3 Code prompt wrappers (`<t3_code_instructions>`, `<runtime_info>`, `<user_request>`) cleanly across Antigravity, Grok, Claude Code, and OpenCode V2; skip pricing `<synthetic>` and zero-token Claude Code records (`rust-parser-v7`); resolve DeepChat `imgcache://` images safely with live watch/fingerprint tracking and link `live_delegations` subagent spawns (`rust-parser-v7`). (#1009)

### Performance

- Add the partial covering index `idx_session_usage_bucket_model` on `session_usage_bucket` and replace full-table scans with targeted model lookups and on-demand root session rollups for `model:` search and Dashboard model drill-downs; batch narrow-scope SQLite analytics queries with chunked `VALUES`. (#1023, #1045)
- Eliminate the duplicate full-history FTS5 scan in `search/cjk.rs`, add an adaptive direct-scan fast path and narrow-window rowid bounds, and enable UTF-8/CJK byte prefiltering in in-session find. (#1013)
- Move Codex and Claude Code parsing to single-pass typed deserialization with fast-skipped internal records, parallelize multi-file batch scans and post-scan projections with bounded worker pools, and cut hot-path allocations in smart tags and file activity. (#1014)
- Add an `O(Δ)` Hub `SnapshotCommit` fast path with `Cache::write_delta_session` and `reprice_delta_tail`, stream JSON and cursor chain hashes without intermediate DOM allocations, and collapse Worker upload auth + claim + receive into a single SQLite writer round-trip with bounded concurrency permits. (#1015)
- Offload synchronous SQLite `StateStore` reads in the HTTP layer to `tokio::task::spawn_blocking`, and stabilize Web UI sidebar callbacks and memo dependencies to avoid unnecessary re-renders. (#1021, #1034)

### Security

- Enforce bounded streaming Zstd decompression (`64 MiB` per frame, `256 MiB` per session) and single-line JSONL byte limits in the DSH and Codex parsers to guard against decompression bombs. (#1029)
- Enforce explicit per-chunk (`256 KiB` decoded), per-transfer, and per-node upper bounds on snapshot chunk storage and commit allocations in Hub receive. (#1032)

### Refactor

- Consolidate shared Rust agent infrastructure into `agents/parallel.rs`, `agents/jsonl.rs`, and `agents/message_text.rs`; unify session reference keys on `getSessionReferenceKey`; migrate `SearchControls` to React 19 `ref` props; and remove dead contract, Rust, and Web UI helpers. (#1022, #1024–#1027, #1037, #1038, #1042)

### Build

- Refresh Rust, pnpm, npm, and GitHub Actions dependencies: update `rusqlite` to 0.44.0, `walkdir` to 3.1, `pnpm` to 12.29.0, `astro` to 7.5.1, `vite` to 8.4.3, `@tanstack/react-query` to 5.108.7, `@hugeicons/core-free-icons` to 4.5.0, `oxlint` to 1.98.0, `oxfmt` to 0.83.0, `playwright` to 1.66.0, `eslint` to 10.17.0, `typescript-eslint` to 8.76.0, `jdx/mr-boxington-action` to v1.10.1, and `softprops/action-gh-release` to v3.0.6. (#1016)
- Streamline CI by keeping macOS runners focused on platform Rust checks while the Release workflow continues building, smoke-testing, and verifying all four native targets. (#1017)

### Documentation

- Tighten product site guide SEO metadata across English, Chinese, and Japanese, narrow the `session-history` overview to reduce keyword cannibalization, and add compact quick-reference blocks with conversion analytics. (#1018)
- Document `codesesh usage` across `README.md`, `README_CN.md`, `crates/codesesh-cli/README.md`, `docs/architecture.md`, and `docs/product.md`. (#1046)

### Compatibility

- `cache.db` stays on schema 42 and installs `idx_session_usage_bucket_model` in place without rebuilding tables or re-scanning history. (#1045)
- Cached sessions for Antigravity (`rust-parser-v15`), Grok (`rust-parser-v13`), Codex (`rust-parser-v12`), Pi (`rust-parser-v10`), OpenCode (`rust-parser-v9`), Claude Code (`rust-parser-v7`), and DeepChat (`rust-parser-v7`) reparse automatically on refresh to pick up the updated parsers. (#1005–#1010)

## [1.5.5] - 2026-12-11

This release adds read-only CLI query commands (`codesesh search`, `codesesh show`) and a local stdio MCP server (`codesesh mcp`), upgrades Web UI global search into a floating Instant Command Palette, adds Recent sessions and Work types panels to the Dashboard, compacts the Session Detail header into a Meta Ribbon with structured overflow handling, bounds SQLite WAL retention, adds `--json` output for Hub and Worker status, and trims redundant Git forks during project probing. (#983, #985–#992, #994–#1003)

### Features

- Add local read-only CLI query subcommands (`codesesh search`, `codesesh show`) and a stdio MCP server (`codesesh mcp` exposing `search_sessions`, `get_session`, `list_projects`, and `file_history`), opening SQLite caches and `state.db` pricing overrides read-only with safe incremental refreshes on idle standalone machines while leaving Hub/Worker homes and Agent histories untouched. (#1001)
- Upgrade `⌘K` / `Ctrl+K` and the sidebar Search button into a floating Instant Command Palette (`CommandPalette`) with debounced live `/api/search`, recent sessions, bookmarks, quick navigation, stable keyboard selection across async updates, a desktop live preview pane, and one-step escalation to full-page search. (#1000)
- Add `smartTagDistribution` (`DashboardSmartTagStat`) to `DashboardAggregate` and surface **Recent sessions** and **Work types** drill-down panels on the global Dashboard, while decoupling the **Pricing** trigger button in `SidebarFooter` and `MobileUtilityMenu` into a standalone control. (#1002)
- Merge the Session Detail KPI cards and Markdown copy/download row into a single compact top Meta Ribbon with aligned loading skeletons and touch-friendly press-to-toggle metric tooltips (`openOnPress`). (#999)
- Refine text and component overflow handling across the Web UI with shared `SmartMiddleText` path/model truncation, conditional `OverflowTooltip` / `OverflowTooltipGroup` tooltips, `ScrollFadeStrip` horizontally scrollable chip bars, collapsible `AppPageHeader` breadcrumbs (`···`), compact KPI numbers with exact tooltips, and `+N` project agent popovers. (#987)

### Bug Fixes

- Support machine-readable `--json` output for `codesesh hub status --json` and `codesesh worker status --json` (preserving valid `not-responding` JSON even if service manager probes fail) and reject invalid `--json` / `--watch --json` flag combinations. (#998)
- Configure `PRAGMA journal_size_limit = 8388608` (8 MiB) on all read-write SQLite WAL connections (`codesesh.db`, `worker.db`, `state.db`, and index-memory connections) while keeping passive checkpoints on shutdown so oversized `-wal` files truncate after checkpoints without blocking active readers. (#997)

### Performance

- Avoid redundant `git` subprocess forks during project identity probing when `.git/config` parses cleanly without `remote.origin.url` or when `extensions.worktreeConfig` is set without a `config.worktree` file, and cache Git root probes by `.git` ancestor root. (#996)

### Build

- Refresh Rust, npm, and GitHub Actions dependencies: switch `codesesh-cli` from deprecated `rustls::crypto::ring` to `aws_lc_rs` with `rustls` 0.23.48, update `icu_collator` to 2.4.1, `sha2` to 0.11.3, `windows-sys` to 0.101.0, `@tanstack/react-query` to 5.108.6, `tailwind-merge` to 3.7.3, `astro` to 7.4.14, `vite` to 8.4.1, and workspace dev/CI tooling (`oxlint`, `oxfmt`, `playwright`, `turbo`, `prettier`, `mbx`, `actions/setup-node`, `softprops/action-gh-release`). (#983, #988–#992, #994, #995)

### Documentation

- Align `README.md`, `README_CN.md`, `crates/codesesh-cli/README.md`, `docs/architecture.md`, and `docs/product.md` with the Instant Command Palette, Dashboard Recent sessions and Work types panels, CLI `search`/`show` queries, and `codesesh mcp` server. (#1003)
- Improve product site guide internal linking (`GuideLayout.astro`, `Footer.astro`, `llms.txt`, `llms-full.txt`, `index.md`) and tighten English, Chinese, and Japanese SEO metadata and archive guidance for Claude Code, Codex, Cursor, and OpenCode. (#986)
- Audit and prune agent/engineering documentation and enforce automated docs index and generated contract checks in CI. (#985)

## [1.5.4] - 2026-12-04

This release adapts the Web UI for mobile with a floating bottom navigation dock and installable PWA shell, adds multi-host binding, Tailscale remote access support, and an explicit `--no-auth` option, cuts backend query latency, wire bytes, and frontend bundle size, and eliminates layout shifts across the web console and product site. (#972–#981)

### Features

- Support comma-separated multiple bind addresses and hostnames in `--host` (preserving IPv6 scope IDs and deduplicating resolved targets on a shared port), and allow RFC 6598 shared address space (`100.64.0.0/10`) in Worker HTTP Hub checks for Tailscale networks. (#972)
- Add an explicit `--no-auth` flag (mutually exclusive with `--auth`) to disable browser and API `access_token` checks on trusted private networks or behind authenticating reverse proxies, emitting a stderr warning when paired with `--remote-access` while keeping cross-origin checks, `--trust-proxy` HTTPS rules, Worker credentials, and saved `services/hub.json` configs intact. (#974)
- Adapt the Web UI below `1025px` for mobile phones in Standalone and Hub modes with an installable PWA shell (`manifest.webmanifest`, app icons, dynamic `theme-color`, and safe-area touch defaults), a frosted floating bottom dock (`Search`, `Dashboard`, unified `Projects`/`Recent projects` tray, `Bookmarks` tray) that folds into a pill on scroll, a top-right `MobileUtilityMenu` popover, document-level scroll restoration (`useMobileScrollRestoration`), responsive project and timeline cards, and `SessionMobileDock` (`Navigation`, `Filters`, `Files`, and in-place `Find`). (#975)

### Bug Fixes

- Eliminate layout shifts across the Web UI and product site: enable `scrollbar-gutter: stable`, add fallback `@font-face` metric overrides and font preloads, align loading skeletons and pre-hydration shells, float async workspace notices (`AppToasts`) out of flow, lock swap/busy/copy button widths and reserve form error slots, synchronously parse intrinsic dimensions (including JPEG EXIF orientation 5–8) for inline `data:image/*` media, anchor `SessionTreeSidebar` scroll across live updates, pause off-screen showcase rotation, and stack showcase and install tab panels in shared grid cells. (#979)
- Move top padding inside the `overflow-x-auto` wrapper in `OverviewDailyTokens` and tighten bar value labels so Y-axis tick labels and near-cap stacked bars are no longer clipped at the top of the chart. (#981)

### Performance

- Reduce backend query latency and memory allocations across `/api/dashboard`, `/api/projects`, `/api/pricing/unmatched`, `/api/search`, and session detail endpoints via `CROSS JOIN` + `prepare_cached` unpriced-bucket lookups, dense `CompactCostFacts` with interned model strings and shared `all_facts_cache`, `OnceLock`-cached `SessionTreeIndex`, DST-safe `DateCache` / exact local 2-hour `SlotCache`, single-term FTS fast path with weak ETag `304`, single-transaction detail reads with pre-read ETag `304` and zero-copy `parts_json` `RawValue` streaming, borrowed session page serialization, and `x-codesesh-revision` headers on `200`/`304` responses. (#980)
- Shrink Web UI wire bytes and JavaScript bundles by keeping `/api/sessions` off `/` and `/projects` (and non-blocking on search/detail), replacing `@base-ui/react/popover` in `ScanStatusNotice` and `MobileUtilityMenu` with a lightweight portal popover (`usePopoverDialog`), lazy-loading mobile navigation, marking icon factories pure, stripping unused `remark-gfm` stringify code, preloading session route chunks, and connecting SSE after initial load settles with `x-codesesh-revision` reconciliation. (#980)

### Build

- Refresh Rust and npm dependencies, updating `anyhow` to 1.0.105, `zstd` to 0.14.5, `ryu-js` to 1.0.4, `async-compression` to 0.4.54, `@tanstack/react-query` to 5.108.4, `react-router-dom` to 7.18.7, `vite` to 8.4.0, `@types/node` to 22.20.7, and workspace lint, format, and test tooling (`oxlint`, `oxfmt`, `vitest`, `eslint`, `typescript-eslint`). (#976, #977, #978)

### Documentation

- Add English, Chinese, and Japanese Tailscale remote access guides (covering direct multi-`--host` MagicDNS, `tailscale serve` HTTPS proxies, loopback binding for userspace proxies, and `--no-auth`) and update CLI READMEs and `docs/guides/hub-worker.md`. (#972, #973, #974)

## [1.5.3] - 2026-11-29

This patch lowers background CPU and I/O overhead across macOS file watching, incremental source fingerprinting, SQLite database discovery, local Git identity resolution, and active transcript parsing. It also moves per-source fingerprints into dedicated SQLite tables with incremental delta updates and adds Cursor, OpenCode, and Gemini CLI session history guides to the product site. (#963–#970)

### Performance

- Index macOS active poll sets (`hot_files` and `sqlite_files`) in `ObservedState` instead of scanning the full watcher snapshot map every 2 seconds, pace cold SQLite directory sweeps to 30 seconds, promote fingerprint-changed Antigravity databases and their `-wal`/`-journal` siblings into 2-second hot polling via `WatchHandle::promote_paths`, and lengthen full-tree polling cadence to 10 minutes. (#968, #970)
- Cache normalized watch roots (canonical path, literal link path, and symlink ancestors) to avoid per-event canonicalization syscalls, recover safely from runtime reconcile errors without dropping live watches or leaving macOS FSEvents stopped, cap standalone scanner concurrency to `concurrency.min(3)` while keeping SQLite reader concurrency at 8, and raise non-test change debounce to 1000 ms. (#968)
- Move per-file, per-database-session, and empty-source fingerprints out of monolithic `sourceState` JSON blobs into dedicated SQLite tables (`source_fingerprints` in `cache.db` schema 42 and `worker_source_fingerprints` in `worker.db` schema 3) with in-place migrations, incremental per-key delta updates (`SourceStateDelta`), and full parity across `adopt_local_history` and `resume_local_worker`. (#969)
- Diff cached Antigravity `conversation_summaries.db` fingerprints on live WAL updates into targeted `.db` paths instead of falling back to full directory walks, and batch `conversation_summaries.db` and `history.jsonl` reads per store during targeted live refreshes. (#965, #969)
- Persist certified `databaseStamp` values in `sourceState` to skip opening unchanged SQLite databases on warm restarts and live refreshes while guarding against vanished OpenCode/ZCode databases mid-scan, stream SQLite row fingerprints directly into SHA-256 (`deepchat`, `cherrystudio`, `minimax-code`, `opencode`, `zcode`), cache Cursor `workspace_paths` by directory stamp, and borrow KV text without extra copies. (#967)
- Drop volatile Unix `st_dev` and `ctime` from `file_stamp()` so reboots or metadata-only permission touches do not invalidate cached file fingerprints, hash per-session summaries in `sessions-index.json` for `claudecode`, `qoder`, and `qoder-cn` so updating one summary does not re-parse sibling sessions, and expand active in-memory transcript checkpoints (`codex` threshold lowered to 1 MiB, max raised to 6; `claudecode` max raised to 6). (#966, #968)
- Add a direct filesystem fast path in `RealFs::git` for standard local `.git` directories, worktree `gitdir:`/`commondir` pointers, and `[remote "origin"]` URLs, falling back to spawning `git` for environment overrides, symlinks, includes, `config.worktree`, or multiline configs. (#965)

### Documentation

- Add English, Chinese, and Japanese session history guides with `FAQPage` JSON-LD for Cursor, OpenCode, and Gemini CLI, cross-linked from the session history hub (`sitemap.xml` expands to 42 URLs) with above-the-fold quick-start bars, lightweight agent guide previews, and companion links to Agent Dump. (#963, #964)
- Refine product site landing SEO titles, headings, conversion links, and Umami funnel telemetry (`install-copy`, `guide-copy`, `install-tab`, `tour-interact`, `open-demo`, `ecosystem-click`). (#963, #964)
- Update `docs/design/sqlite-storage.md` for schema 42 and `source_fingerprints`. (#969)

### Compatibility

- `cache.db` upgrades in place from schema 41 to 42 and `worker.db` upgrades in place to schema 3, migrating existing inline `sourceState` fingerprints into `source_fingerprints` and `worker_source_fingerprints` without rebuilding tables or re-scanning history. (#969)

## [1.5.2] - 2026-11-27

This patch maps Antigravity numeric tool statuses and adds structured Web UI input/output displays for Antigravity built-in and MCP tools, links `invoke_subagent` child sessions, and narrows Antigravity profile file watches to cut background watcher churn. It also redesigns the product site hero and footer with a WebGL topography reveal and refreshes Rust and JavaScript dependencies. (#954–#956, #958–#961)

### Bug Fixes

- Map Antigravity numeric tool statuses (`running`, `completed`, and `error`) while keeping unconfirmed codes `unknown` and explicit error details `error`, extract fallback native tool outputs such as fired `schedule` timers, link `invoke_subagent` child sessions alongside `swarm add`, map `view_file`, `replace_file_content`, and `write_to_file` into file activity tracking, and omit the partial-import notice when a session has no unsupported steps. Bump the Antigravity parser version to `rust-parser-v13`. (#961)
- Render structured input and output views with timestamp and envelope unwrapping for Antigravity built-in tools and MCP tool calls in the Web UI, keeping native errors visible and separating execution evidence from requested changes on failed or unconfirmed edits and writes. (#961)

### Performance

- Stop recursively watching entire Antigravity profile directories (avoiding high-churn `brain/` and `log/` trees). Dynamically watch only each profile's `conversations/`, `conversation_summaries.db`, and `history.jsonl`, suppress directory metadata and `-shm` watcher noise, and keep incremental targeted rescans on the fast path when unrelated non-`.db` files change. (#960)

### Build

- Refresh Rust and npm dependencies, updating `clap` to 4.6.9, `url` to 2.5.9, `regex` to 1.13.2, `walkdir` to 2.5.1, `@tanstack/react-query` to 5.108.2, `react-router-dom` to 7.18.6, `tailwind-merge` to 3.7.1, `astro` to 7.4.13, and workspace lint, format, test, and build tooling. (#956, #958, #959)

### Documentation

- Redesign the product site landing hero and monolith footer with AVIF/WebP topography artwork, a WebGL hero reveal animation, full-viewport sizing, refreshed web font subsets, and updated getting-started guides. (#954, #955)
- Update Antigravity parser documentation with verified tool status mappings and native output coverage. (#961)

### Compatibility

- Cached Antigravity Desktop, CLI, and T3 ACP sessions reparse on refresh (`rust-parser-v13`) to apply mapped tool statuses, extracted outputs, file activity, and `invoke_subagent` child links. (#961)

## [1.5.1] - 2026-11-24

This patch cuts end-to-end API latency, server CPU and memory overhead, and browser wire bytes across SQLite storage, HTTP transport, and the Web UI. It also compresses cached message text with zstd, reduces Worker-to-Hub sync overhead and service log noise, restores Kimi session message counts, and adds Claude Code and Codex session history guides to the product site. (#946–#952)

### Bug Fixes

- Preserve parsed message counts in Kimi session heads instead of resetting them to zero, and bump Kimi's parser version to `rust-parser-v7` so cached Kimi sessions reparse. (#946)
- Demote fast (`< 200 ms`) `2xx` `/api/worker/hello` and `/api/worker/upload` request logs to `debug` while keeping slow, non-2xx, incompatible-version, and other route logs at `info`. Throttle repeated identical per-agent Worker scan failures to once every 10 minutes until the error changes or a full scan recovers, and rotate `services/{hub,worker}.log` to `.log.1` above 5 MiB when starting managed background services. (#947)

### Performance

- Compress compressible `messages.content_text` rows with zstd in resumable batches, and add `sessions.has_unmatched_pricing_meta` with a partial index so unmatched-pricing checks avoid full scans of `sessions.meta_json` (schema v40). (#948)
- Inline single-chunk Worker snapshots (up to 256 KiB) inside `SnapshotCommit` to halve HTTP round trips and Hub write transactions for small updates while staying backward-compatible with older Workers (v1.1.1–v1.5.0). Skip redundant JSON re-serialization in Worker uploads and acknowledgments, reuse digest buffers, and avoid eager Antigravity `history.jsonl` parsing and SQLite blob copies. (#949)
- Add `message_locator` and covering indexes for file activity and unpriced usage buckets (schema v41), filter FTS hits in SQLite with safe ASCII prefiltering for `/matches`, serve analytics with window-first scoped cost-fact lookups and zero-clone session references, share `Arc<SessionHead>` snapshots across runtime readers with an 8-reader CLI pool, and cache `state.db` aliases, unmatched-pricing checks, and paginated session cursors. (#952)
- Embed precompressed Brotli/gzip Web assets and pre-built zstd/gzip HTML with inline `AppConfig` bootstrap to remove the initial unauthenticated `/api/config` round trip. Unify GET, HEAD, and 304 content negotiation with per-encoding strong ETags, add zstd dynamic API compression, lazy-load non-English i18n catalogs, replace entry-path menus with a lightweight accessible `PopupMenu`, and prevent redundant pricing hydration refetches. (#952)

### Documentation

- Add English, Chinese, and Japanese guides for Claude Code and Codex session history, expand the cross-agent session history hub, add guide FAQ sections with `FAQPage` JSON-LD, and add author blog links, JSON-LD person attribution, and Chinese further-reading links to the product site. (#950, #951)

### Compatibility

- The cache schema moves from version 39 to 41 in place without a full backup or table rebuild: existing `messages.content_text` rows are compressed with zstd in resumable batches, `sessions.has_unmatched_pricing_meta` is backfilled, and `message_locator` plus covering indexes are created. The first start can take longer on large histories. (#948, #952)
- Cached Kimi sessions are reparsed on refresh to restore their message counts. (#946)
- Hub remains backward-compatible with older Workers (v1.1.1–v1.5.0) sending separate `SnapshotChunk` and `SnapshotCommit` operations. (#949)

## [1.5.0] - 2026-11-20

This release adds Find in Session, parent-child session navigation, URL-persisted global search, Markdown downloads, project sorting, and Dashboard chart drill-down. Search matches code identifiers by prefix and camelCase or snake_case parts. Session detail scrolling, incremental discovery, search, and long-running Hub and Worker processes do less repeated work, and the Web UI ships about 31% fewer asset bytes. (#922–#930, #932, #933, #935, #937, #939–#944)

### Features

- Find text in the current session with `f`, including collapsed tool inputs and outputs, reasoning, plans, and messages that are not loaded yet. Step through matches with `Enter` and `Shift+Enter`; matched cards expand automatically. (#940)
- Open a parent session from a child session's header or with `Esc`, and list every child session from the parent, including children without an inline link. (#940)
- Keep the global search query, filters, and mode in the URL so browser Back restores the results after opening a session. Highlight matches in inline and fenced code and in tool outputs, expand collapsed cards that contain a match, and clear highlights from the transcript toolbar. (#935)
- Match code identifiers by prefix and by camelCase, acronym, digit, and snake_case parts, so `auth` finds `useAuth` and `auth_token`. Quoted phrases still match exactly, and Chinese substring search is unchanged. (#932)
- Copy a single message as Markdown, download a session as a `.md` file, and copy fenced code blocks from a header that shows the language. Explicit `http` and `https` links open in a new tab; other schemes and remote images stay blocked. (#939)
- Sort all projects by latest activity, session count, or cost before pagination, and keep sort, source node, and page in the URL. In Hub mode, filter project dashboards and timelines by source node. (#927)
- Drill down from Dashboard charts by pointer or keyboard: a day column narrows the time window to that day, an agent row toggles the agent filter, and a model row opens a scoped search. (#927)
- Update models and prices from the pricing drawer on demand, even when the 24-hour cache is fresh. The drawer reports an unchanged catalog, a failed download, or repricing in progress, and manual rates and remaps keep precedence. (#924)
- Keep expanded tool, reasoning, and plan cards open while scrolling long sessions, and expand or collapse them all from the session toolbar. (#929)

### Bug Fixes

- Return a retryable 503 when Hub shutdown interrupts a Worker request. Workers no longer treat the interruption as a credential rejection and stay paused; invalid or revoked credentials still return 401. (#923)
- Retry failed standalone scans with backoff from 5 to 60 seconds; shutdown, manual refresh, and new file changes cancel the wait. Report partial scan failures in status and clear recovered backfill failures. Saving or deleting a pricing rule returns immediately and reprices history in the background. (#928)
- Keep cached Dsh, Grok, Kimi-Cli, and Kimi-Code sessions when their source file is temporarily corrupt or still being written, and remove them only after the file is deleted. Wait up to five seconds for locked external SQLite sources, and keep raw bytes in Claude Code and Codex checkpoints that end in invalid UTF-8. (#925)
- Let focused buttons, links, and other interactive controls handle `Enter` instead of global shortcuts. List every session on an agent page, remove doubled diff markers in Pi edits, and show the Session Receipt on narrow screens and tablets. (#926)
- Show offline or degraded Hub nodes in the sidebar status and in the main view when the sidebar is collapsed, surface local scan errors on every route, and show pricing load failures instead of zero. Stop node polling outside Hub mode. (#926)
- Identify Pi `run-N/session.jsonl` subagent sessions by their header ID and resolve their parent from the directory layout when the header omits it. Declare Pi session tree support in the agent catalog. (#925, #941)

### Performance

- Coalesce scroll anchoring, avoid layout work while scrolling, and defer diff and output formatting until a tool card expands. (#929)
- Look up Cursor sessions by key and persist per-session fingerprints, fingerprint Antigravity summaries per conversation, scan only changed session files on live refresh, restore cached sessions in one query, and reset file watchers only when a watched root changes. (#930)
- Rank search candidates from FTS results instead of sorting the full session table, reuse message hits when building results, and build snippets without converting the whole message body. Fix `OR` precedence in snippet matching. (#932)
- Replace `@pierre/trees` with a native session tree that keeps expansion and scroll position across live updates. Ship Latin `.woff2` fonts only and lazy-load rarely opened dialogs, reducing Web assets from 2.26 MB to 1.56 MB. (#933)
- Share unchanged session heads between snapshots, batch snapshot refreshes, and reuse the published snapshot for search. Combine session upserts, read only needed message columns, release SQLite readers before slow clients, coalesce concurrent catalog cache misses, and answer unchanged catalog requests with `304 Not Modified`. (#937)
- Reclaim heap memory after Hub uploads, size SQLite reader caches at 4 MiB, and renew Worker leases without SQLite writes. Read dashboard and project data in one transaction, revalidate unmatched-pricing responses with ETags, and skip unrelated bookmark refreshes. (#942, #943)
- Pass watcher paths to Worker incremental scans, release idle parser checkpoints, skip unchanged source state, and remove 10 Hz idle outbox polling. Throttle unchanged scan-success writes and reclaim memory after large scan batches. (#944)
- Download the pricing catalog before startup repricing so history is repriced once, and commit repricing in batches of 32 sessions so Worker handshakes and uploads are not blocked. (#924)

### Build

- Write Cloudflare Build Output v1 for the product site so deployments work with cf 1.0. (#922)
- Remove the unused `@pierre/trees` and `date-fns` dependencies. (#933)

### Documentation

- Document schema 39 search storage, the Pi session tree capability, and the new search, export, and navigation features in the READMEs. (#925, #932)

### Compatibility

- The cache schema moves to version 39. Upgrading drops two redundant indexes and rebuilds the message and title search indexes in resumable batches without recreating tables; the first start can take longer on large histories. (#932)
- Cached Pi, Cursor, Antigravity Desktop, and Antigravity CLI sessions are reparsed as needed; the first refresh can take longer on large histories. (#930, #941)

## [1.4.7] - 2026-11-17

This release adds model pricing rules for aliases and unlisted models, imports Antigravity Desktop SQLite history, and keeps sessions grouped by their recorded project when a worktree disappears. Pricing rules load independently of unmatched-model counts, large-history pricing queries do less repeated work, and session timestamps show the full date and time. (#911–#920)

### Features

- Add model pricing rules in standalone and Hub modes: map an alias to a catalog model or set manual USD rates per million tokens, including zero rates. Recalculate cached local and Worker-uploaded estimates without rescanning source history; retain rules across cache clears and notify users when catalog pricing becomes available. (#911, #914)
- Discover Antigravity Desktop conversations from `~/.gemini/antigravity/conversations/*.db`, with `ANTIGRAVITY_CONVERSATIONS_DIR` support in foreground and background services. Desktop and CLI keep separate identities and share SQLite parsing and tool views. (#917)
- Show the full local date and time on message headers, session update times, thread-read turns, and exported receipts, while preserving relative update labels and unknown source times. (#920)

### Bug Fixes

- Preserve remap targets when applying fast/flex multipliers, apply manual one-hour cache-write rates, and distinguish absent usage from measured zero costs. Correct cached estimates from stored pricing inputs and reconcile unmatched usage by recorded message time and model, including merged Grok messages. (#912)
- Keep configured pricing rules available while unmatched models are counted in the background. Show pending, updating, failed, and confirmed-zero states with their time window and count context instead of presenting an unfinished count as zero. (#914)
- Keep T3 Antigravity sessions in their project when T3's shared attachment directory appears first in the workspace list. (#915)
- Recover Codex and Grok project identities from recorded Git remotes when working directories disappear, retain confirmed repository identities and names, and use consistent project names across Dashboard, session trees, and search. (#916)

### Performance

- Avoid repeated session-metadata scans in unmatched-pricing queries, group usage buckets before validation, and skip metadata that cannot affect the result. Read snapshot fields by their fixed projection to reduce repeated column lookups. (#913, #918)

### Build

- Refresh npm and Cargo dependencies, update pnpm to 12.21.0, `@pierre/trees` to 1.0.0, `reqwest` to 0.13.5, and `rusqlite` to 0.43.0, while retaining Rust 1.90 and Node 22 support. (#919)

### Documentation

- Document model pricing rules, Antigravity Desktop support, project identity recovery, and the API measurement workflow. (#911, #912, #916–#919)

### Compatibility

- Cached Pi, oh-my-pi, Antigravity CLI, Codex, and Grok sessions are reparsed as needed to apply corrected pricing inputs and project metadata. The first refresh can take longer on large histories. Antigravity Desktop supports the new SQLite format; legacy `.pb` history and resume remain unsupported, and missing evidence remains unknown. (#912, #915–#917)

## [1.4.6] - 2026-11-14

This patch preserves more of the recorded tool inputs, results, errors, and task context when replaying AI coding sessions. It also collects T3 Code's isolated Antigravity ACP history and fixes Antigravity project selection and Pi session lineage. (#898–#903, #905–#908)

### Features

- Discover Antigravity ACP profiles isolated by T3 Code alongside CLI history under the existing Antigravity agent. Honor `T3CODE_HOME`, retain the single-directory `AGY_CONVERSATIONS_DIR` override, and recover workspace and model metadata from native records when summary data is absent. (#898)

### Bug Fixes

- Preserve literal escape sequences in source text, diffs, patches, and terminal output. Show captured read, edit, and patch failures instead of hiding them behind empty output or proposed changes, and label tool-call completion separately from plan approval success. (#901)
- Keep complete delegation requests available for Claude Code and ZCode, and recognize Codex `agents.*` calls in the collaboration views. (#901)
- Restore Cursor's canonical read, edit, shell, and search views while retaining native-name compatibility, errors, and edit receipts. Show DSH read ranges and glob truncation with known totals. (#900)
- Recognize explicit Kimi-Code compatibility errors, native completed todos, replacement diffs, and ranged reads. Use the existing task and search views for Kimi delegation and web searches. (#902)
- Show Grok background launch receipts separately from task outcomes, open known task and MCP result envelopes, and render captured file changes, search results, directories, and todos. Retain recorded exit codes, stderr, and truncation metadata. (#903)
- Present DeepChat file, search, command, process, plan, and question results with their recorded context. Unwrap known child-agent results to show requests, identities, states, events, and paged replies, with the original envelope still available. (#905)
- Preserve Pi written content, Agent requests and results, edit failures, and recorded execution metadata. Resolve native fork/clone parent headers and refresh cached relationships when a parent is restored, renamed, or no longer matches, without treating lineage as subagent execution. (#906)
- Restore OpenCode V2 inline child-session links from recorded task metadata. Show recorded question answers, todo states, delegated requests and results, fetch context, and truncation metadata, and recognize explicit invalid-input errors. (#907)
- Select Antigravity's active workspace using recorded history and source context, with parent-session and native metadata fallbacks. Preserve confirmed result text, explicit errors, and native child-agent names, and add dedicated file, command, edit, and swarm views. Unresolved numeric tool statuses remain unknown. (#899, #908)

### Build

- Update `axum-server` to 0.9, refresh Rust, frontend, and development dependencies, and update pnpm setup and GitHub Release actions. (#892–#897)

### Documentation

- Update Antigravity and OpenCode compatibility notes, document Pi relationship cache invalidation, and make the image-content non-goal explicit. (#898, #899, #906–#908)

### Compatibility

- Cached Antigravity, Kimi-Code, OpenCode, and Pi sessions are reparsed after upgrading. The first refresh can take longer on large histories. Missing results and unresolved statuses remain unknown; referenced output files are not opened automatically. (#899, #902, #906–#908)

## [1.4.5] - 2026-11-11

This patch makes tool outcomes and plan approvals more accurate, keeps loaded sessions readable when a background refresh fails, and adds clearer search and sub-session navigation. It also fixes Hub/Worker collection states and reduces retained scan data. (#873–#890)

### Features

- Show sub-session counts and indent guides in the session tree, align parent session titles with their siblings, and keep session menu controls styled in every locale. (#888)
- Add a clickable Esc button to leave search mode. (#887)

### Bug Fixes

- Pair tool results through one shared rule across adapters: the first result settles the newest matching call, empty results still complete it, and later duplicate results are ignored. Unfinished calls before a later user turn become unknown; calls in the final turn can remain running. Codex exec-script calls settle with the script output, and Kimi failures are recognized instead of always appearing completed. (#880)
- Show plans as pending when the source records no approval decision. Preserve Codex plans in the turn that proposed them, including plan-only messages, and mark them approved only when an implementation request follows. (#881)
- Keep loaded session details visible after a failed background refresh, track message paging separately, and stop loading all messages after a page failure. (#877)
- Allow cancellation of dispatched rescans and cancel active rescans when a Worker is revoked, so abandoned tasks no longer remain active or block another request for the same scope. (#878)
- Keep backfill completion and pending lists consistent, retain earlier scan failures across scan rounds, and keep adopted history incomplete while a backfill is still in progress. Report a Worker as connecting until the Hub answers and as recovering until recovery resolves. (#879, #890)
- Stop marking a complete session list as incomplete during background refreshes, avoid showing a saved alias as a failed save when the view refresh fails, and clear node-operation errors on retry. (#890)
- Preserve the content's left gap when the sidebar is collapsed and prevent the node dialog's close icon from shrinking. (#885, #886)

### Performance

- Stop retaining per-request cost inputs in scan baseline records that never use them, reducing memory held by long-running Workers after a full reparse. (#889)

### Design

- Update the Claude Code, Codex, Kimi, and MiniMax Code icons to the corresponding product or brand marks. (#884)

### Refactor

- Define rescan, scan, tool, Worker, and session-detail states with Rust enums and derive the frontend contract from them, preserving existing serialized values. Reset the search-index cursor when stored search text changes. (#878–#880, #890)

### Build

- Update `rusqlite` to 0.41.1 and refresh frontend and development dependencies. (#874–#876)
- Retain tests of product behavior, logic assumptions, and release artifacts; remove redundant presentation and tooling tests, coverage thresholds, and bundle and growth-rate gates. (#873)

### Documentation

- Record project principles and constraints in `AGENTS.md`, update the testing guide, and remove stale bundle-test and source-access terminology. (#873, #883)

### Compatibility

- Cached sessions are reparsed after upgrading to apply the corrected tool and plan states. The first refresh can take longer on large histories. (#880, #881)

## [1.4.4] - 2026-11-03

This patch makes the Web UI catch up faster after the live event stream reconnects, keeps session refreshes out of session-open logs, and trims the product site's font downloads. CI on `main` no longer cancels pending runs, and dependencies are updated. (#853–#871)

### Performance

- After the live event stream reconnects, reload sessions and refresh the remaining cached queries in parallel, and stop fetching the active Agent catalog and Dashboard twice. In local measurements the median time until the synchronizing notice clears dropped by 14–33%. (#870)
- Serve product-site fonts subset to the characters the pages render, with a preloaded core file per font and an extended file loaded only when needed. Font bytes per page drop by about 44%. (#867)

### Bug Fixes

- Log session-detail refetches caused by live updates with `trigger: "refresh"` instead of `"route"`, so session-open counts and open latency no longer include incremental refreshes. (#871)

### Build

- Give each `main` commit its own CI concurrency group so pushes no longer cancel pending runs, skip code jobs for docs-only changes, add a single `CI OK` check, and cache Rust builds with `Swatinem/rust-cache`. Release builds are unchanged. (#868)
- Update `rusqlite` to 0.41 and other Rust, frontend, and development dependencies. (#853, #854, #856, #857, #861, #863–#866)

### Documentation

- Remove AI writing patterns from the project docs and fix stale facts in the storage, Hub/Worker, packaging, contract, and README docs. `README_CN.md` now lists the TLS and public URL options. (#862)

## [1.4.3] - 2026-10-25

This patch keeps Pi and oh-my-pi collection running when the Pi sessions directory contains subagent transcripts, and removes labels and descriptions that repeat what the Web UI and product site already show. (#858, #859)

### Bug Fixes

- Skip new files without a Pi session header during incremental Pi and oh-my-pi scans, such as the `subagent-artifacts/*_delegate_transcript.jsonl` files written by the pi-subagents extension. Previously one such file failed every incremental refresh and backfill page with `missing Pi session header`. A recorded session that becomes invalid still reports an error and is not treated as deleted. (#859)
- Stop rendering a stray `0` under messages with zero cost and no token usage, and fix mismatched brackets in the tool filter quick actions. (#858)

### Design

- Remove secondary labels and descriptions that repeat the layout in the Overview, project, session, search, content filter, error, and dialog views, and on the product site. The tool count appears only when tools are partially selected, the filter summary only when filters hide content, and the search limit note only when the 50-result limit is reached. (#858)

## [1.4.2] - 2026-10-21

This patch stops trusting eight eMudhra intermediate certificates whose private keys were disclosed, and removes the temporary databases left behind by `--no-cache` runs. The remaining changes reorganize internal modules without changing behavior. (#827–#851)

### Security

- Update the bundled TLS trust data (`rustls-webpki` 0.103.16, `webpki-roots` 1.0.10) to distrust eight eMudhra intermediate CAs whose private keys were disclosed. Pricing refreshes from `models.dev` and Worker-to-Hub sync over `https://` now reject certificates issued by them. Earlier binaries remain affected until upgraded. (#851)

### Bug Fixes

- Remove the temporary database directory created by `--no-cache`, and the fallback cache directory, on every exit path that unwinds: startup errors such as an occupied port, cancelled startup, failed shutdown, and panics. A failed removal now prints a warning instead of failing the command, so `--json` still prints its result. A process killed with SIGKILL can still leave the directory behind. (#827)

### Refactor

- Serialize HTTP responses directly through the Rust wire types that generate the TypeScript contract. Response fields and values are unchanged. Session objects in search, bookmark, and Dashboard responses now use the same key order as `/api/sessions`, and session-detail file-activity counts are emitted as integers. (#840)
- Organize core and CLI modules by role: enforce named module files, rename modules to `storage::hub`, `model`, and `wire`, move the JSON scan, bookmark materialization, and Codex adapter to their owners, split CLI startup and service dispatch into named phases, and limit `codesesh-core` visibility to what the CLI uses. (#832, #835, #837, #838, #843–#847, #849)
- Import Web contract types only from `@codesesh/contract`, enforce one file naming convention in `apps/web/src`, and remove dead files and uncalled functions. (#830, #831, #833)

### Build

- Match the performance benchmark's expected startup URL to the CLI host so iterations no longer time out, let benchmark and e2e runs stop the CLI with SIGTERM so it can clean up, and group benchmark scripts under `scripts/bench`. (#827, #828, #842)

### Tests

- Split the largest Rust test files by topic. (#848)

### Documentation

- Trim `AGENTS.md` to agent-facing rules and point new-Agent instructions at the shared source rules. (#829, #841)

## [1.4.1] - 2026-10-17

This patch reduces idle memory use, repeated Worker scans, and pricing-refresh overhead. It also speeds up Chinese session search and preserves DeepChat session references. (#812–#825)

### Performance

- Confirm literal Chinese search terms only for the sessions needed to fill the result limit, avoiding reads of every matching message while preserving exact substring matching and result order. (#825)
- Scan Worker sources after file changes instead of polling every Agent every five seconds. Unfinished history continues paging, failed scans retry, and a watcher startup failure falls back to polling. Handle filesystem rescan notifications so reported dropped events trigger a full scan. The last successful scan time stays unchanged while sources are idle. (#823)
- Skip repricing when the current pricing generation has already been applied, and leave sessions untouched when a new table does not change their costs. Routine refreshes with current prices no longer queue behind the SQLite writer. (#821, #822)
- Release idle Codex and Claude Code parser checkpoints, including in standalone mode without another file change. Expire server pagination snapshots during inactivity and discard Dashboard and project cache results from older data revisions. (#812, #814, #815, #817)

### Bug Fixes

- Merge live events received during a slow update into one follow-up, preventing repeated session-detail requests from accumulating. Bound inactive session-detail caches even when a refetch fails and retains the previous transcript. (#813, #818)
- Include DeepChat session references stored in user messages as text, with the saved title and session ID, without duplicating file attachments. (#824)

### Build

- Update frontend, Rust, development, and GitHub Actions dependencies, and prevent product-site tests from navigating to external GitHub pages. (#799–#804, #819, #820)

## [1.4.0] - 2026-10-15

This release refreshes the Web UI and product site, with a token-focused Dashboard, search previews, and clearer project and session layouts. (#805, #807, #808)

### Features

- Rebuild the Dashboard around total tokens, API value, and sessions, with period comparisons, token composition, daily usage, model and Agent shares, and active hours. Estimated API value is labeled explicitly. (#805)
- Add a search preview on wide screens that follows keyboard selection, and a project table sortable by latest activity, sessions, or cost. Sorting applies to the loaded project page. (#805)
- Move search, recent projects, bookmarks, source status, and preferences into the sidebar. Organize project sessions by day and show sub-sessions as indented rows. (#807)
- Refresh session replay with a single message rail, expandable tool cards, a right-side inspector, and clearer session statistics and resume actions. Message and tool counts indicate when only part of a session is loaded. (#805, #807)

### Design

- Apply the Forest design with CodeSesh's orange brand across the app, including typography, light and dark surfaces, controls, dialogs, and empty states. (#805, #807)
- Rebuild the product site with interactive product previews, easier guide navigation, copyable terminal blocks, and a release timeline. Update multi-machine setup instructions to follow the Hub UI. (#808)
- Remove unused product-site assets and refresh the website and GitHub sharing images. (#810, f3882e9a)

## [1.3.4] - 2026-10-13

This release brings local history from 19 Agents into CodeSesh, fills gaps in session replay and token usage, and improves cost estimates for model versions, cache writes, and request tiers. (#775–#797)

### Features

- Add Qoder, Qoder CN, Gemini CLI, Factory Droid, and oh-my-pi sessions, including tool calls, reasoning, usage, and session trees. Droid provides session-level usage; oh-my-pi currently reads the default profile. (#783, #788, #789, #792)
- Read Antigravity CLI per-request token usage, model names, and step timestamps, with estimated costs and usage attributed to the step's day. Tool outcomes and IDE `.pb` histories remain unsupported. (#787)
- Estimate long-context requests using the available context-tier rates, Claude Code one-hour cache writes using their distinct rate, and recorded Codex priority/flex and Claude Code fast requests using service-tier multipliers. Aggregated usage does not trigger long-context pricing. (#780, #790, #794)

### Bug Fixes

- Avoid counting identifiable replayed parent usage again in Codex forks, include remote compaction usage, and preserve subagent nicknames. Show built-in web search, tool search, and image-generation calls in the timeline. (#791, #795)
- Read Claude Code workflow subagents and use custom or AI-generated session titles, including titles appended during incremental updates. (#784, #785)
- Include Kimi-Cli subagent usage, resolve the configured model correctly, and price `kimi-for-coding` by each request's date across the K2.5/K2.6 transition. (#776, #782, #797)
- Preserve model-version boundaries during price lookup and correct the Claude Opus 4 and GPT-5.1 Codex aliases. Estimate missing or zero costs in OpenCode V2, Grok, MiniMax Code, and Cherry Studio while preserving positive recorded costs. OpenCode V2 input totals now include cache tokens so daily usage can reconcile with message totals. (#778, #793)
- Keep uncopied OpenCode V1 sessions visible during V2 migration, read newer versioned DSH transcripts, and prevent one invalid DSH session from hiding the whole source. (#779, #781)
- Discover Pi sessions through `PI_CODING_AGENT_DIR`, `PI_CODING_AGENT_SESSION_DIR`, and absolute `sessionDir` settings. Tolerate invalid UTF-8 in JSONL transcripts so one damaged line does not fail the whole source. (#777, #786)

### Performance

- Stop retaining parser checkpoints for idle Codex and Claude Code transcripts, and reuse the last project identity after a git timeout to avoid unnecessary project-wide reparsing and Worker uploads. (#775)

### Documentation

- Update supported Agent lists, capability notes, and product-site counts to cover all 19 Agents. (#783, #787, #788, #789, #792, #796)

### Compatibility

- Cached sessions are reparsed after upgrading to apply the corrected titles, usage, tool calls, and pricing inputs. The first refresh can take longer on large histories. (#776, #780, #782, #785, #787, #790, #791, #793, #795)
- Droid usage is assigned to the root session's last active day, including subagent usage. oh-my-pi named profiles and out-of-transcript `model_usage` records are not included yet. (#789, #792)

## [1.3.3] - 2026-10-11

This patch fixes blocked Worker uploads, incomplete Agent history and usage, search edge cases, and Dashboard dates across time zones. (#752–#773)

### Bug Fixes

- Sign Worker uploads using the same serialization as the Hub, so payloads with nullable fields no longer fail checksum verification on every retry and block the queue. Track sessions whose incremental upload lost its base as missing until a full snapshot restores them. (#771, #773)
- Count Codex reasoning tokens only once; read Kimi string replies and recorded token usage; include OpenCode V1 reasoning and cache tokens; mark failed Claude Code tool results as errors. (#753, #763, #768, #770)
- Rebuild a missing message search index, preserve parent references in search results, count file-query limits in characters, and match descendants of filesystem root scopes. (#754, #762, #764, #767)
- Use the requested time zone for Dashboard daily buckets, sparklines, window days, and comparison periods. (#772)
- Resolve Agent links against the full catalog even without recent sessions, allow deeply nested tool JSON to expand, and prune cached session details after copying Markdown. (#757, #758, #761)
- Validate proxied writes against the configured public URL so HTTPS writes work behind a trusted reverse proxy. Filter unsafe entries from saved service PATH values when loading them. (#755, #759)
- Retry publishing downloaded prices after a cache-write failure, keep watching the standard OpenCode database path unless a development fallback exists, and restrict the special watcher create-event queue to macOS. (#765, #766, #769)

### Development

- Keep cold benchmarks away from the real user cache and accept the native CLI version format in backend benchmarks. (#752, #756)

### Documentation

- Correct cache schema, pricing refresh, and Hub upload documentation, and update the landing page's supported Agent count to 14. (#760)

## [1.3.2] - 2026-10-10

This patch avoids repeated scans caused by unrelated database writes and makes Worker pauses, recovery, and failures easier to diagnose. (#749, #750)

### Bug Fixes

- Detect database-backed session changes from session content instead of the whole database timestamp in DeepChat, Cherry Studio, MiniMax Code, OpenCode, and ZCode. Unrelated writes no longer trigger full session re-parsing and back-to-back Worker scan rounds. OpenCode and ZCode child-session changes still refresh their root session. (#750)

### Diagnostics

- Add timestamped structured Worker events for connections, pauses, recovery, request and scan failures, and unreleased leases. Record Hub error codes and recognize all catalog Agent names, including Antigravity CLI, while preserving existing error-text fingerprinting. (#749)

## [1.3.1] - 2026-10-09

This release shrinks the local cache, lowers the cost of live refresh, Dashboard and project statistics, and Hub sync on large histories, and fixes file filters across nodes and `--json` scans of active Agents. (#730–#747)

### Performance

- Store message parts zstd-compressed. On a real 11.1 GB cache, the result is 7.8 GB. Existing caches are compressed in place in resumable batches instead of being rebuilt. (#736)
- Aggregate Dashboard and project statistics from per-session 15-minute usage buckets instead of reading every message. On a real cache, requests that miss the response cache during live updates dropped from 208 ms to 108 ms for a 7-day Dashboard and from 1.36 s to 0.33 s for all time, and peak memory during the first requests dropped from 234 MB to 70 MB. A raw API `from`/`to` not aligned to 15 minutes can shift a window edge by up to 15 minutes. (#744, #745, #747)
- Resume appended Claude Code transcripts from a checkpoint instead of re-parsing the whole file. (#743)
- Derive smart tags once per session, match payload tag rules in one pass, and reuse Codex subagent summaries until a child rollout changes. Refreshing a sample active Codex session with 7 subagents dropped from about 440 ms to 130 ms. (#740)
- Workers upload only the messages after an unchanged prefix. The Hub rebuilds the full session from its own copy and queues a rescan when the base does not match. For a sample 8.6 MB transcript, each change uploads about 16 KB instead of 5.3 MB. (#746)
- Make idle Worker rounds cheaper: keep scanner baselines between rounds, write source state only when it changes, stat each source file once, and reuse database inventories while the database is unchanged. An idle round writes about 4 KB instead of 2.5 MB and uses about half the CPU. (#734, #735)
- Compress Web assets and cache fingerprinted files as immutable. A first visit downloads about 320 KB instead of 1 MB, and a repeat visit about 5 KB. (#737)
- Load the sidebar session tree on demand, cutting initial JavaScript from about 300 KB to 225 KB gzip. (#738)
- Hold live updates while the page is hidden and apply them once when it becomes visible, so a background tab no longer refreshes the Dashboard and projects. (#739)

### Bug Fixes

- Match `file:` and `kind:` filters on the session's own source node, so a session no longer matches file activity recorded by another Worker. These filters now use the primary key; on a real cache they dropped from 5–15 s to under 0.5 s. (#733)
- Drop empty, relative, and temporary-directory entries from the `PATH` written into background service definitions. Existing services are cleaned the next time they start. (#741)
- `--json` no longer fails when an active Agent writes to its history during the scan. It returns the scanned sessions, and the next run scans that source again. (#742)

### Build

- Updated React Query, Vite, Tokio, uuid, libc, async-compression, and development dependencies. (#730, #731, #732)

### Compatibility

- The cache moves to schema 38. The first start after upgrading compresses existing messages and builds usage buckets. On large caches this can take several minutes, and the following compaction temporarily needs free disk space for a copy of the cache. Earlier versions refuse to open the upgraded cache. (#736, #747)
- Worker state moves to schema 2. Upgrade the Hub before its Workers; a Hub still rejects Workers newer than itself. (#746)

## [1.3.0] - 2026-10-07

This release makes search and live refresh much lighter on large histories, shows which machine and Agent each source comes from in Hub mode, and declares what each Agent adapter can actually read. (#713–#728)

### Features

- Declare a support tier and capability matrix for every Agent: usage, recorded cost, tool results, reasoning, and session tree. The README matrix is checked against the Agent catalog; the `/api/agents` response is unchanged. (#715)
- Improve Worker details in the source node panel. Workers report host name, OS, and architecture, and pairing without `--name` defaults to the short host name. Each Agent source shows session count and last activity. A missing source can be ignored until the Worker finds it again, and the toolbar counts only missing sources that are not ignored. The Projects page adds a source node filter, and sidebar sessions show the node name when the list spans several nodes. (#717)
- Simplify sidebar project navigation: show the 8 most recently active projects plus the selected one, link to the full project list, and scroll the sidebar as one region. (#713)

### Performance

- Exclude inline base64 and data-URI content from search text, and keep only the first and last 64 KB of each tool's state text. On a sample of large Codex rollouts, cold scans took less than half the time and the cache shrank by more than half. Matches deeper than 64 KB inside a single tool output are no longer searchable. (#720)
- Index search text per message instead of per session, so appending a message no longer re-indexes the whole session. Chinese terms use the index instead of scanning every document. Title matches still rank first. (#721)
- Resume parsing of large, actively written Codex rollouts from a checkpoint instead of re-reading the whole file on every change. (#722)
- Compact the session cache and the Worker queue file on open when at least a quarter of pages and 64 MB are free. A failed compaction is reported and does not block startup. (#723, #724)
- Read only the needed session columns for file activity, reducing Dashboard cache-miss time on large histories. (#725)
- On macOS, poll only recently changed and newly created files between full passes, which run once a minute. A file idle for more than 10 minutes that starts receiving writes is picked up by the next full pass. (#726)

### Documentation

- Reorganize docs around product scope and architecture, and organize README features around finding, seeing, and reusing sessions. (#714, #716)
- Redesign the product landing page with an animated search hero, an interactive product tour, and new data-boundary and Hub/Worker sections. (#719)

### Build

- Shorten the native Rust CI critical path by building Web assets once, running clippy and platform tests on macOS arm64 only, and reducing the Rust cache size. Stabilize two timing-sensitive tests. (#718, #727, #728)

### Compatibility

- The first start after upgrading rebuilds the search index and may compact the cache. This can take minutes on large caches, and compaction temporarily needs free disk space for a copy of the cache. (#720, #721, #723)

## [1.2.9] - 2026-10-06

This release shows collection status for local and Worker sources, keeps archived and compressed Codex history available, and adds partial support for Antigravity CLI conversations. (#709–#711)

### Features

- Show per-Agent source discovery, collection progress, completion, missing sources, and failures. Standalone mode adds a header status popover; Hub mode adds source details to Workers. Older Workers report unavailable details without implying missing sources. (#709)
- Read Antigravity CLI SQLite conversations, including prompts, assistant messages, titles, workspace metadata, parent relationships, and tool calls. Support `AGY_CONVERSATIONS_DIR` overrides. Tool outcomes and model/token usage remain unknown; message timestamps use the session update time, and IDE `.pb` history is not supported. (#711)

### Bug Fixes

- Discover Codex history in both `sessions/` and `archived_sessions/`, including `.jsonl.zst` rollouts and compressed subagent summaries. Preserve session and message identities across compression and resume, prefer plain JSONL when both formats exist, and reject corrupt replacements without overwriting cached history. (#710)

### Build

- Migrate the product site from Cloudflare Pages to Workers, cache only existing assets, and serve the custom domain without public Worker preview endpoints. (#706–#708)

## [1.2.8] - 2026-10-05

This patch reduces unnecessary reads when loading Dashboard activity statistics and restores Worker synchronization promptly after a Hub restart. More detailed timing logs help diagnose slow startup and Dashboard requests. (#703, #704)

### Bug Fixes

- Clear stale Worker leases before the restarted Hub accepts requests, and honor the Hub's short retry hint for instance conflicts instead of waiting a fixed minute. Preserve Worker credentials, stream identity, confirmed progress, queued uploads, and duplicate-instance protection while the Hub is running. (#704)

### Performance

- Use the existing covering user-activity index with explicit date bounds for Dashboard activity-hour queries. Avoid scanning unrelated history and reading message payloads while preserving source, project, publication, parent-session, and automated-message filters. (#703)

### Diagnostics

- Record separate Dashboard aggregation, activity-hour, and file-activity timings, plus startup preparation, pricing, and database timings, to locate delays more precisely. (#703)

## [1.2.7] - 2026-10-04

This patch keeps archived and remote Agent history visible in Hub queries even when the Agent is not installed locally, and keeps default date ranges moving with the current day. The product site adds localized usage guides and a redesigned introduction to installation, search, and multi-machine workflows. (#696–#701)

### Bug Fixes

- Build the Hub query scope from supported Agents and the explicit `--agent` selection instead of local source directories. Restore archived and remote Agent visibility in projects and dashboards, including the existing full-scope analytics query path. (#696)
- Resolve default 7/14/30/90-day ranges from the current local date when no explicit end date is configured. Long-running servers no longer leave the UI on an old startup range; explicit fixed ranges remain fixed. (#700)

### Documentation

- Add English, Chinese, and Japanese usage guides for installation, session search, LAN access, Hub/Worker setup, background services, and token/cost interpretation, with navigation and related articles. (#697)
- Redesign the product landing page with a clearer product tour, interactive previews, coordinated light/dark themes, and responsive navigation. Improve history-storage answers and search metadata, and track installation-command copies and outbound visits. (#698, #699)

### Build

- Retire completed migration comparisons and redundant assertions. Run the full Rust suite on Linux and platform-dependent subsets on macOS/Windows while retaining native builds, process contracts, packaging, and installation checks across all four targets. (#701)

## [1.2.6] - 2026-10-03

This patch reduces idle time while Workers collect and upload history, and explains why a rescan started and how far it has progressed. Upload confirmation, retry backoff, and durable queues remain in place. (#694)

### Performance

- Send the next queued upload immediately after a matching acknowledgment instead of waiting 100 ms between requests. Keep one upload in flight, heartbeats, graceful shutdown, and failure backoff. (#694)
- Continue bounded scan rounds while history remains, keeping the five-second interval once collection completes or an Agent reports an error. Faster scanning can temporarily increase queue occupancy. (#694)

### Features

- Show whether a rescan was triggered manually, by Hub recovery, or by Worker replacement. Display committed source-item counts for a pending Agent, hide stale or mismatched reports, and retain the pending-Agent display for older Workers. Scanning and upload confirmation remain separate phases. (#694)

## [1.2.5] - 2026-10-03

This patch lets Workers recover when the Hub changes again during a pending recovery, preventing stale recovery state from keeping synchronization paused across restarts. Queued session content is preserved. (#692)

### Bug Fixes

- On a `HUB_EPOCH_CHANGED` recovery conflict, repeat the handshake with the pending recovery epoch and verify the Hub identity before updating recovery. Replace the stale recovery stream atomically while preserving queued payloads and the original previous stream, including when an earlier recovery acknowledgment was lost. (#692)

## [1.2.4] - 2026-10-03

This patch improves Chinese search, opens message matches at their recorded position, and loads long conversations in pages with clearer progress and source details. It also reduces repeated reads, message writes, and temporary memory use across local history and Hub/Worker sync. (#676–#690)

### Features

- Open message search results at the first matching message, with links that preserve the position on reload. Explain the active search scope, time range, and 50-session display limit. (#681, #682)
- Identify the source machine in search results and session details, show its last confirmed sync and collection state, and explain where to run copied resume commands. (#683)
- Load long transcripts in pages, fetch the next page near the bottom, and provide retry controls and a top-level **Load all messages** action. Preserve the reading position, load through search targets, and fetch complete content for Markdown copying and receipts. (#684, #690)

### Bug Fixes

- Match Chinese substrings inside continuous text, including short terms, quoted phrases, and mixed Chinese/English queries, while preserving filters and highlighted snippets. (#680)
- Release retained SQLite index allocations after large-document indexing and maintenance, and avoid reindexing unchanged titles during metadata updates. (#676)

### Performance

- Reduce Hub snapshot input copies and stream Worker snapshot serialization into upload chunks, lowering temporary memory use while preserving hashes, retries, and durable queue behavior. (#677, #687)
- Reuse retained session and project list pages before rebuilding lists. Restrict analytics reads to the requested sessions and request global Dashboard statistics only on the Dashboard route. (#678, #679)
- Reuse unchanged message summaries when preparing the timeline and preserve unchanged SQLite message rows during session updates. Session aggregates and full-text search documents still rebuild as needed. (#685, #686)
- Avoid repeated scans of already assigned Codex usage and generate full-session fallback snippets only when title and individual-message matches do not supply a result. (#688, #689)

## [1.2.3] - 2026-10-01

This patch improves session replay with Markdown tables, clearer Code Mode output, and Codex thread excerpts and question answers. It also keeps opening an old Codex chat from changing its recorded activity time. (#671–#674)

### Features

- Show Codex thread excerpts with user messages and final replies, expandable turns, and on-demand activity and original output. Match decoded thread calls to their own results and display asynchronous questions with the recorded user answers. (#672)
- Display DeepChat, Codex, and Pi Code Mode results with ordered text and images, available descriptions, and expandable source with full-source copying. Preserve failure details and expose recorded Pi execution time and internal call failures. (#673, #674)

### Bug Fixes

- Advance Codex activity time only for conversation, usage, and supported turn lifecycle records. Opening an old chat or appending settings and other metadata no longer moves it into recent activity; the next scan corrects cached timestamps. (#671)
- Resolve Codex tool completion events, empty outputs, script failures, and yielded scripts without losing repeated output or treating question acceptance as a user answer. Refresh existing Codex cache entries through the updated parser. (#672, #673)
- Render GFM tables in agent replies and contain wide tables within the message area. (#674)

## [1.2.2] - 2026-10-01

This patch reduces Dashboard loading work for large local and Hub archives, improves loading diagnostics, and makes npm releases wait for verified platform package availability. (#666–#669)

### Performance

- Add covering read indexes for session metadata, usage, and user activity. Load only bookmarked sessions when resolving bookmarks, avoiding a full archive read during page loading. (#669)

### Bug Fixes

- Include projects, Dashboard, and bookmarks in initial loading telemetry, and report their loading failures. Add query phase timings to diagnose slow project and Dashboard responses. (#669)

### Build

- Publish all missing npm platform packages before polling their exact-version metadata and tarball integrity, then publish the main package. Allow up to five minutes for each publication stage and safely skip matching versions on reruns. (#666)
- Update React Query, Astro, Vite, Vitest, coverage tooling, Turbo, Prettier, and the Astro formatting plugin. (#667, #668)

## [1.2.1] - 2026-09-29

This patch fixes Worker synchronization when a session's message count changes without changing its replayable messages. (#664)

### Bug Fixes

- Accept metadata-only updates with a changed message count at the Hub, avoiding an unnecessary `SNAPSHOT_REQUIRED` rejection that blocks queued uploads. Update the stored count while preserving existing messages and search content. (#664)

## [1.2.0] - 2026-09-29

This release adds self-hosted Hub/Worker deployment to collect AI coding history from multiple machines, with source-aware browsing, guided pairing, collection health, and persistent rescan tasks. It also consolidates local data and adds native installation channels. (#651–#662)

### Features

- Add a query-only Hub and independent Workers, source filters, source-scoped session identities, offline upload queues, and user-level background service commands for macOS, Linux, and Windows. Keep standalone mode available. (#653)
- Guide Worker pairing for the same machine, a trusted LAN, or a public HTTPS Hub. Show actionable collection health, queue status, per-Agent errors, and stale reports. (#659, #661)
- Queue rescans for selected Agents, cancel undispatched tasks, and browse paginated task history. Replace a Worker while preserving its source identity, archived sessions, bookmarks, aliases, and project groups. (#660, #662)
- Consolidate databases, pricing cache, and logs under `~/.codesesh/`, with migration from legacy locations. (#651)
- Add curl installation, Homebrew tap and Scoop bucket support, plus release checksum generation and distribution synchronization. (#652)

### Bug Fixes

- Preserve Worker progress across restarts and release active leases on graceful shutdown. Keep scans off the sync loop so collection does not block heartbeats or queued uploads. (#654, #655, #658)
- Distinguish service stdout/stderr from structured application logs in background service output. (#657)

### Compatibility

- Local API authentication is now opt-in with `--auth`; `--remote-access` still requires authentication. Without local authentication, other users and processes on the same machine can access indexed sessions and write APIs. (#656)
- Upgrade the session cache to schema 36 and user state to schema 4. Legacy-directory migration requires confirmation; non-interactive upgrades use `--migrate-data`. Restore the complete pre-upgrade backup before returning to an older release. (#651, #653)
- Workers upload session content and metadata to the Hub you configure. Attachments and source files are not transferred. Public Worker connections require HTTPS; trusted local and LAN HTTP connections still require pairing credentials. (#653, #661)

## [1.1.1] - 2026-09-27

This release adds model and usage details to session receipts, exports complete receipt PNGs, and reduces the metadata read when restoring cached session lists. (#648, #649)

### Features

- Show receipt usage and costs by model and provider, with uncached input, output, cache read, and cache write categories. Mark estimated costs and leave unavailable breakdowns unspecified rather than treating them as zero. (#648)
- Add CodeSesh branding and export the complete session receipt as a PNG, including receipts longer than the visible drawer. (#648)

### Performance

- Store session-head metadata separately from pricing metadata so startup snapshots read only the fields needed to restore session lists. (#649)

### Compatibility

- Upgrade the session cache to schema 35. Schema 34 migrates in place without rebuilding messages or FTS; older releases using schema 34 cannot reopen the upgraded cache. (#649)

### Build

- Pin Rust 1.90.0 in mise and enable Mr. Boxington for toolchain management. (#647)

## [1.1.0] - 2026-09-26

This release moves CodeSesh to a native Rust backend with an embedded Web UI, keeps model pricing updates from blocking session loading, and reduces startup snapshot decoding work. (#636, #643, #644, #645)

### Features

- Replaced the Node.js backend with a native Rust CLI and server, preserving all 13 supported Agent integrations, session search and replay, dashboards, bookmarks, aliases, and live updates. (#636)
- Added standalone native distributions with embedded Web assets. The npm launcher selects the matching platform package and forwards arguments, signals, and exit status. (#636)

### Performance

- Restore cached session metadata and scan history in bounded batches, with persistent checkpoints and incremental source fingerprints to reuse completed work. (#636)
- Recalculate estimated costs from cached usage when model prices change, without rereading source transcripts. Unrelated model price changes no longer invalidate session scans. (#643, #644)
- Refresh model pricing in the background so slow or failed downloads do not block server startup and session loading. (#644)
- Skip unused metadata when decoding startup snapshots and add startup phase timings for diagnostics. (#645)

### Compatibility

- Native targets are macOS arm64/x64, Linux x64 GNU with glibc 2.35 or later, and Windows x64. Standalone executables do not require Node.js; the npm launcher requires Node.js 22+. Older glibc, musl, and Linux arm64 are not supported. (#636)
- Retain local cache and user-state migration support. The legacy Node backend is removed; the pinned reference package is used only for compatibility testing. (#636)

### Build

- Added native artifact packaging, embedded Web validation, platform installation smoke checks, and artifact-set verification to CI and the tag-triggered release workflow. (#636)
- Updated HMAC, SHA-2, Base64, Zstandard, React Query, and development dependencies. (#637, #639, #640, #641, #642)

## [1.0.12] - 2026-09-24

This release adds OpenCode V2 session history alongside existing V1 support, preserves session usage without double-counting copied fork history, refreshes cached sessions when the source database path changes, and updates workspace dependencies. (#631, #632, #633, #634)

### Features

- Added OpenCode V2 history based on the `2.0.15` schema, including ordered message replay, reasoning, tool results, attachment references, child sessions, and compaction records. Shell commands and edit diffs use the existing tool views, and resume commands remain `opencode -s <sessionId>`. (#633)
- Support custom OpenCode databases through `OPENCODE_DB`, with relative paths resolved against `XDG_DATA_HOME/opencode` or the default `~/.local/share/opencode`. Database and WAL changes refresh session details and search, including edits and deletions. (#633)
- Use OpenCode V2 session totals for usage and costs to avoid counting copied fork history or child-session usage again. Preserve explicit zero costs and omit model breakdowns when message usage cannot reliably account for session totals. (#633)

### Bug Fixes

- Refresh database-backed session caches when the source database path changes, even if the selected database is older than the last scan, so cached history follows the selected source. (#634)

### Compatibility

- Retain OpenCode V1 support and read V2 databases without modifying them. Incomplete V1-to-V2 migrations or unreadable data report a scan failure while retaining cached history. V2 compatibility targets the `2.0.15` schema and is validated with constructed SQLite fixtures; older development schemas are not supported. (#633)

### Build

- Updated React Query, Astro, Hugeicons, and Node.js type definitions. (#631)
- Updated Turbo, ESLint, Astro lint and formatting plugins, Prettier, and shadcn lint rules. (#632)

## [1.0.11] - 2026-09-21

This release removes misleading session refresh and backfill errors when Ctrl+C interrupts background work during shutdown.

### Bug Fixes

- Treat scan and search-index worker shutdown as cancellation, preventing expected cancellation from being reported as `Session refresh failed`, `Backfill failed`, or a publication failure. Active and queued work still settles, previous session snapshots are retained, and genuine failures remain visible.

## [1.0.10] - 2026-09-21

This release adds MiniMax Code session history with session trees, reasoning, tool details, usage statistics, and resume commands, and reduces the product site's mobile hero artwork height. (#627, #628)

### Features

- Added MiniMax Code sessions from CLI 0.4.12's `v2/sqlite/runtime-state.sqlite`, including parent and child sessions, message replay, reasoning, tool details, model usage, and costs. Resume commands use `mcode --session <sessionId>`. (#627)
- Discover the first database under `~/.minimax` or `~/.minimax-code`, with `MINIMAX_DATA_DIR` taking precedence over `MAVIS_DATA_DIR` for custom data directories. Refresh detects message edits and deletions as well as new messages. (#627)

### Bug Fixes

- Detect MiniMax Code database and WAL updates through open file handles so automatic refresh works when directory watchers miss writes. (#627)
- Reduced the product site's hero artwork height on mobile screens to leave more room for page content. (#628)

### Compatibility

- MiniMax Code support targets CLI 0.4.12. Legacy ledger layouts are not supported, Desktop compatibility is unverified, and media retains available references. (#627)

## [1.0.9] - 2026-09-19

This release adds DeepChat and Cherry Studio session support, improves session readability and small-cost displays, removes stale Claude Code entries after data-root changes, and adds session history guides in English, Chinese, and Japanese. (#619, #622, #623, #624, #625)

### Features

- Added DeepChat native and ACP sessions from the current unencrypted `app_db/agent.db`, including message replay, usage statistics, and live updates. Custom data directories can be set with `DEEPCHAT_USER_DATA_DIR`. (#622)
- Added Cherry Studio 2.x Agent sessions and the selected branch of assistant chats from `Data/cherrystudio.sqlite`, preserving Agent workspaces and stored message usage. Custom data directories can be set with `CHERRYSTUDIO_USER_DATA_DIR`. (#624)

### Bug Fixes

- Removed cached Claude Code sessions outside the active data root during refresh and reload, without deleting the original session files. (#623)
- Improved dense session layouts with date separators, wrapping message metadata and tool names, and a filter drawer on narrower screens; aligned responsive product previews. (#619)
- Displayed positive costs below one cent as `<$0.01` and preserved fractional cost chart labels instead of rounding them to whole dollars. (#619)

### Compatibility

- DeepChat legacy `chat.db` and SQLCipher-encrypted databases are not supported. Cherry Studio support requires 2.x; legacy `agents.db` and independent subagent session trees are not supported. Neither integration provides resume commands or cross-agent deduplication. (#622, #624)

### Build

- Upgraded workspace dependencies, pnpm to 12.4.2, and `pnpm/action-setup` to 6.1.0. (#620, #621)
- Enforced Web theme color and class-name lint rules. (#618)

### Documentation

- Added English, Chinese, and Japanese guides for locating, searching, and replaying local Claude Code and Codex history, including troubleshooting missing sessions and explaining storage boundaries. (#625)

## [1.0.8] - 2026-09-13

This release adds model token shares to dashboards, aligns model usage with the selected date range, introduces consistent navigation hover feedback, and refreshes the product site's celestial visuals and asset loading. (#610, #611, #613, #614, #616)

### Features

- Added model token totals and percentage shares to overview and project dashboards, including cache tokens, with pointer and keyboard interaction. (#616)
- Added consistent animated hover feedback to the app sidebar, segmented controls, and product site navigation. (#611)
- Updated the product site's interactive globe and celestial bodies with new surface textures and materials. (#610)

### Performance

- Lazy-loaded agent landing pages to reduce initial Web app loading work. (#614)
- Added long-lived caching for fingerprinted product site assets and preloaded the homepage artwork; avoided duplicate Cloudflare analytics loading. (#613)

### Bug Fixes

- Aligned model token aggregation with the dashboard's selected date range instead of including whole-session usage outside that range. (#616)

### Build

- Upgraded workspace dependencies and made node-gyp available to workspace installs. (#614)
- Added reviewed anti-slop lint rules and updated source code and test fixtures to comply. (#612)
- Cleared the product site's clipboard API deprecation hint while retaining the copy fallback. (#615)

## [1.0.7] - 2026-09-08

This release introduces an active hours breakdown on the Overview dashboard to visualize coding activity across the day, ensures live session updates and reconnection recover cleanly from errors, keeps unavailable session details retryable, refreshes aggregate metrics after overlapping updates, preserves session aliases through live events, leverages the user activity database index on startup, and upgrades pnpm to 12.3.4.

### Features

- Added an active hours chart on the Overview dashboard showing user interaction distribution across time of day, grouped into day periods with shaded activity levels. (#598, #603)

### Performance

- Utilized the user activity database index during startup scans to accelerate initial dashboard metric calculations. (#604)

### Bug Fixes

- Recovered from failed live session updates and retried state recovery after SSE reconnection to maintain reliable real-time synchronization. (#601, #607)
- Kept unavailable session details retryable so temporary load failures can be recovered without reloading the page. (#606)
- Refreshed dashboard aggregate metrics after overlapping updates to prevent stale counts. (#605)
- Preserved custom session aliases during live updates and properly expired shared alias views to prevent stale alias displays. (#599, #600)

### Build

- Upgraded pnpm to 12.3.4. (#597)

## [1.0.6] - 2026-09-05

This release adds full UI localization in English, Simplified Chinese, and Japanese with persistent preferences, fetches and caches up-to-date model pricing from models.dev before scanning, redesigns the product site with a product changelog and interactive session globe, accelerates all-time analytics reads and session tree traversals, ignores non-session Cursor watch events, keeps background refresh notices quiet, and fixes dashboard chart tooltips, pagination snapshot retention, and bookmark synchronization.

### Features

- Added complete UI localization across English, Simplified Chinese, and Japanese with automatic browser language detection, persistent user preferences, and localized tool fallbacks and summary labels. (#588)
- Added cached model pricing from models.dev, refreshed before session scanning to keep token cost estimations current. (#581)
- Redesigned the product landing page with an interactive WebGL session globe, structured section artwork, and a dedicated product changelog in English, Chinese, and Japanese. (#568, #569, #572)

### Performance

- Covered message usage reads with a database index and shared all-time cost calculations across API routes, speeding up full-history analytics requests. (#586)
- Ignored Cursor shared-memory file watch events and skipped unchanged full-scan publications, eliminating redundant session refresh cycles. (#587)
- Skipped unnecessary session window trees and visited shared ancestors only once during hierarchical traversals. (#584, #585)
- Resolved model pricing lookups using boundary prefix matching to streamline price resolution. (#583)

### Bug Fixes

- Repaired dashboard chart tooltips by constraining daily tooltips within chart bounds and adding tooltips to the agent distribution chart. (#595)
- Kept background refresh notices quiet so automated refreshes run without unnecessary interruption. (#582)
- Retained snapshots across pagination requests to prevent inconsistent views during cursor traversal. (#580)
- Refreshed bookmark views during live synchronization and preserved confirmed bookmark writes against concurrent loss. (#577, #579)
- Surfaced bookmark storage read failures explicitly rather than masking them. (#578)

### Refactor

- Removed unused UI helpers, route decoding wrappers, file classification wrappers, scan progress formatters, Codex text helpers, and path extraction utilities. (#589, #590, #591, #592, #593, #594)

### Build

- Upgraded pnpm to 11.25.0 and Vitest to version 5. (#575, #576)
- Upgraded production dependencies `hono` to 4.13.5, `@tanstack/react-query` to 5.102.8, `react-router-dom` to 7.18.3, `astro` to 7.2.9, `vite` to 8.2.2, and `open` to 11.0.2. (#571)
- Upgraded development dependencies `oxfmt` to 0.65.0, `oxlint` to 1.80.0, `turbo` to 2.10.12, and `typescript-eslint` to 8.68.0. (#573)
- Upgraded GitHub Action `softprops/action-gh-release` to 3.0.3. (#570)

### Documentation

- Refreshed agent instructions and workflow documentation. (#574)

## [1.0.5] - 2026-08-31

This release adds copying sessions as Markdown from action menus and Umami analytics on the landing page, avoids full search-index rebuilds during refresh, loads cold session details in background workers, correlates and protects local diagnostic logs, and improves live session and project state consistency across reloads.

### Features

- Added copying sessions as formatted Markdown from the session actions menu and sidebar. (#547)
- Added Umami analytics integration to the product landing page. (#546)

### Performance

- Incremental scan refreshes now update only changed documents rather than rebuilding the full text search index, keeping publication progress counts accurate. (#566)
- Moved cold session detail loading into dedicated background workers to avoid blocking the main thread. (#540)
- Reused session lookups within the search index maintenance scheduler, removing duplicate queries. (#544)

### Diagnostics & Logging

- Hardened local diagnostic logging with bounded memory and disk allocations, process exit flushing, request correlation, and worker context retention with full log draining. (#557)

### Bug Fixes

- Preserved parent session references for Claude Code child sessions. (#565)
- Coordinated live project queries during concurrent updates and bounded recovery to the active time window. (#564)
- Read cached session details from a single snapshot to prevent inconsistent concurrent reads. (#563)
- Preserved visibility for newly created session content under active filter changes. (#562)
- Preserved instance query scopes across search, session filtering, and file activity queries. (#561)
- Preserved pricing snapshot identity across refresh generations. (#560)
- Reconciled final Claude Code request usage and tokens even when no visible content was emitted. (#559)
- Published refresh state only after persistence succeeds, preventing live status from diverging from storage. (#548)
- Aligned calendar day range semantics and boundary calculations across the CLI and Web interface. (#549)
- Preserved live session and project updates during reloads and initial fetch phases. (#541, #550)
- Surfaced incomplete session load states explicitly in the Web UI. (#542)
- Refreshed active dashboard scopes on live events. (#543)
- Decoupled session readiness from statistics calculation so aggregate metrics do not delay session interaction. (#545)

### Refactor

- Split CLI API handlers by resource domain into modular endpoints (session, dashboard, catalog, search, bookmark, and client logs). (#552)
- Unified session source parsing logic in the agent base class, removing duplicate child implementations. (#555)
- Centralized refresh commit planning and state finalization in discovery scanning. (#553)
- Split Web shell rendering responsibilities and scoped models and state by route. (#551, #554)
- Bound API clients to access context and telemetry. (#556)

### Build

- Dropped unused PostCSS dependencies from the Web application. (#558)
- Upgraded production dependencies `@hugeicons/react` to 1.1.10 and `@tanstack/react-query` to 5.102.1. (#538)
- Upgraded development dependency `eslint` to 10.9.0. (#539)

## [1.0.4] - 2026-08-24

This release adds a Japanese landing page, authenticates the loopback API and tightens trusted-proxy deployment, makes scan publication and cache migrations preserve the last known-good state, and reduces indexing and rendering work on large histories. It also narrows the internal core runtime and contract APIs; consumers of `@codesesh/core` should review the compatibility notes below.

### Features

- Added a complete Japanese product landing page and centralized localized landing-page content. (#485)
- Exposed scan-pipeline timings and publication stages so long-running refreshes report meaningful progress. (#507)

### Security

- Authenticated loopback API requests, including packaged-artifact smoke checks. (#437)
- Restricted `--trust-proxy` to a loopback `--host` with an HTTPS `--public-url`, preventing unsafe direct exposure behind a trusted proxy. (#438)
- Sanitized public session heads before they cross the browser-safe contract. (#515)

### Bug Fixes

- Preserved the last committed scan and refresh baseline across unavailable agents, failed change checks, partial backfills, I/O failures and publication failures; refresh checks are now committed only after publication succeeds. (#426, #427, #428, #433, #460, #462, #473, #477, #496, #508, #528, #533)
- Made cache schema changes explicit and failure-safe, removed obsolete SQLite tables without backing them up, unified row deletion and separated transient publication payloads from the durable database. (#467, #492, #495, #497, #517, #535, #536)
- Corrected Codex token accounting, Grok message grouping, Kimi Code head scans and file-operation classification. (#461, #509, #510, #512)
- Reindexed sessions after project identity changes, unified dashboard date parsing and isolated concurrent pricing-miss capture. (#475, #516, #529)
- Kept Web aggregates, projects, aliases and bookmarks consistent after concurrent or trailing updates, reused dashboard query data and surfaced resource and project reload failures. (#434, #435, #436, #493, #531, #532)
- Made the one-shot `--json` path shut down workers and SQLite connections before exiting. (#466)

### Performance

- Reused parsed agent metadata and materialized session data, streamlined search freshness checks, and added a covering SQLite index so unchanged histories no longer reread transcript bodies. (#468, #507)
- Bounded project identity work, SSE connections, project pagination, timeline rendering and large-content rendering, while indexing child lookups and releasing inactive projections. (#439, #440, #443, #444, #445, #446)
- Batched session-detail invalidation and derived session requests directly from the active time window, reducing redundant Web queries and refreshes. (#520, #526)
- Staged publication payloads in SQLite's temporary schema so interrupted publications cannot leave multi-gigabyte durable copies behind. (#467)

### Compatibility

- `--trust-proxy` now requires a loopback `--host` and an HTTPS `--public-url`. (#438)
- The `@codesesh/core` package root is limited to one-shot scanning, and the former catch-all runtime entry point has been replaced by focused runtime subpaths. (#491, #534)
- Session identity is exposed through structured references, `SessionsUpdatedEvent` uses `newSessionRefs`, and file-system sources synchronize through `sessionSourceAccess.synchronize`. (#494, #519, #521)
- `loadCachedSessions` was replaced by `readCachedSessions`, which returns an explicit result that callers must handle. (#496)

### Refactor

- Split agent record conversion, cache schema and search-index responsibilities, scan planning, synchronization finalization, Web session state, timeline behavior and product-demo scenes into focused modules. (#463, #464, #469, #470, #471, #472, #476, #478, #479, #480, #481, #483, #484, #498, #499, #500, #501, #503, #504, #506, #522, #524, #525, #527, #530)
- Centralized the Agent catalog, session reference keys, smart-tag policy and file-source capabilities, and removed production import cycles. (#457, #458, #459, #482, #502, #503, #518)

### Build

- Upgraded production and development dependencies, centralized shared dependency versions, retained the Node 22 type contract and verified the CLI against Node 22.0.0. (#448, #449, #450, #451, #452, #453, #487, #489, #490)

### Documentation

- Corrected documented repository paths and refreshed the live runtime, scan, cache and SQLite architecture documentation. (#455, #456)

## [1.0.3] - 2026-08-16

This release attributes dashboard and project usage to the time of each message instead of the whole session, stops scan, cache and CLI failures from silently degrading published state, and removes repeated parsing, query and render work across agents, the cache and the web UI.

### Bug Fixes

- Attributed usage, tokens and cost to the time of each message rather than the session, so a session spanning several days is no longer charged entirely to one of them. (#424)
- Stopped agent adapters from reporting database read failures as empty session lists, and gave every scan step a single error taxonomy. (#416)
- Committed the database change baseline only after a scan succeeds, so an interrupted scan no longer marks changed sources as already processed. (#398)
- Preserved committed partial scan outcomes and exposed them in scan status. (#382)
- Preserved scan state when a scan worker is unavailable, and retained the cache baseline after failed writes. (#380, #381)
- Recorded full-sync completion on a fresh cache, cleared orphaned cache tables, and surfaced cache marker and persistence failures to the CLI instead of continuing silently. (#396, #399, #404)
- Kept the index batch running past non-fatal jobs, isolated listener fan-out failures, bounded the smart-tag worker lifecycle, and hardened unhandled rejection paths around backfill probes, timer-scheduled refreshes and shutdown. (#397, #402, #403, #405)
- Covered every session signature field so metadata-only changes are detected, and normalized environment data-root overrides while keeping absolute paths verbatim. (#390, #409)
- Rejected unknown agents on state writes. (#406)
- Hardened loopback project identity resolution, normalized Windows scope paths, and handled malformed legacy sessions. (#379)
- Distinguished session from project load failures in the web UI, and hardened retry, menus and dead-end routes. (#393, #412)
- Made message collapsibles keyboard accessible and unified the landing agent panel on session detail. (#395)

### Security

- Logged parsed startup flags instead of raw argv, keeping the one unredacted logging sink from capturing future credential-bearing flags. (#417)

### Performance

- Aggregated dashboard model cost from a per-session rollup table and cached dashboard storage aggregates across requests. (#385, #408)
- Indexed sessions by bare activity time and reused snapshot session trees. (#388, #407)
- Streamed cached message suffixes over persisted cursor hash chains instead of re-reading whole transcripts. (#386)
- Cached Codex thread metadata by file fingerprint and Codex child final messages, and avoided duplicate Kimi detail transcript reads. (#383, #384, #401)
- Tracked transcript part kinds while building instead of rescanning parts. (#420)
- Resolved session-detail identity off the event loop. (#400)
- Reduced live session render work by localizing search input and sidebar selection state and splitting live projections. (#394)
- Repainted the interactive receipt without rebuilding its simulation. (#421)

### Refactor

- Split API handlers into focused modules and extracted the CLI status reporter and index publisher. (#422, #423)
- Unified four drifted agent timestamp parsers into one shared utility. (#410)
- Shared the agent tool argument parser and centralized session slugs. (#389, #391)
- Narrowed the contract change boundaries, named persisted changes, and isolated test fixtures. (#392)
- Pruned dead exports from the core public barrel. (#419)

### Tests

- Closed coverage gaps around the web api client, theme bootstrap and degraded-server retry. (#413)
- Guarded session tree titles against HTML injection. (#411)
- Benchmarked message scan tradeoffs for search. (#387)

### Build

- Patched nanoid, aligned `@types/node` across the workspace, and moved the landing page analytics token into an environment variable. (#418)
- Added a dedicated typecheck task, split bundle tests out of the default suite, cancelled superseded CI runs and cached Playwright. (#414)

### Documentation

- Added the verification commands to `AGENTS.md` and recorded the dependency decisions. (#415, #418)

### Changelog Detail

- #424 fix(analytics): attribute usage by message time @xingkaixin
- #423 refactor(cli): Extract status reporter and index publisher @xingkaixin
- #422 refactor(api): Split handlers into focused modules @xingkaixin
- #421 perf(web): Repaint receipt without rebuilding the sim @xingkaixin
- #420 perf(agents): Track part kinds instead of rescanning @xingkaixin
- #419 chore(core): Prune dead exports from the public barrel @xingkaixin
- #418 chore(deps): dependency and manifest hygiene @xingkaixin
- #417 chore(cli): Log parsed startup flags instead of argv @xingkaixin
- #416 refactor(agents): codify the adapter error taxonomy and stop masking db failures @xingkaixin
- #415 docs: Add verification commands to AGENTS.md @xingkaixin
- #414 chore: tighten the DX feedback loops (typecheck task, bundle-test split, CI concurrency) @xingkaixin
- #413 test: close the coverage gaps around the api client, theme bootstrap, and degraded-server retry @xingkaixin
- #412 fix(web): robustness details across retry, menus, and dead-end routes @xingkaixin
- #411 test(web): Guard tree titles against HTML injection @xingkaixin
- #410 refactor(agents): unify the four drifted timestamp parsers @xingkaixin
- #409 fix(discovery): normalize env data-root overrides @xingkaixin
- #408 perf(cache): aggregate dashboard model cost from a per-session rollup @xingkaixin
- #407 perf(cache): index sessions by bare activity time @xingkaixin
- #406 fix(api): Reject unknown agents on state writes @xingkaixin
- #405 fix(cli): Continue index batch past non-fatal jobs @xingkaixin
- #404 fix(cache): surface cache marker write and read failures @xingkaixin
- #403 fix(cli): Isolate listener fan-out failures @xingkaixin
- #402 fix(discovery): Bound smart-tag worker lifecycle @xingkaixin
- #401 perf(codex): Cache thread meta by file fingerprint @xingkaixin
- #400 fix(api): resolve session-detail identity off the event loop @xingkaixin
- #399 fix(cache): Record full-sync completion on fresh cache @xingkaixin
- #398 fix(agents): commit database change baseline only after the scan succeeds @xingkaixin
- #397 fix(cli): harden unhandled rejection paths @xingkaixin
- #396 fix(cache): Clear orphaned cache tables @xingkaixin
- #395 fix(web): align detail landing interactions @xingkaixin
- #394 refactor(web): reduce live session render work @xingkaixin
- #393 fix(web): distinguish API load failures @xingkaixin
- #392 refactor(contract): narrow change seams @xingkaixin
- #391 refactor(agents): share tool argument parser @xingkaixin
- #390 fix(discovery): cover session signature fields @xingkaixin
- #389 refactor(agents): centralize session slugs @xingkaixin
- #388 fix(api): reuse snapshot session trees @xingkaixin
- #387 perf(search): benchmark message scan tradeoffs @xingkaixin
- #386 fix(discovery): stream cached message suffixes @xingkaixin
- #385 fix(api): cache dashboard storage aggregates @xingkaixin
- #384 fix(codex): cache child final messages @xingkaixin
- #383 Avoid duplicate Kimi detail transcript reads @xingkaixin
- #382 Fix committed partial scan status @xingkaixin
- #381 Fix cache persistence baseline handling @xingkaixin
- #380 fix(scan): preserve state on worker unavailability @xingkaixin
- #379 fix(projects): harden loopback identity resolution @xingkaixin

## [1.0.2] - 2026-08-14

This release adds DeepSeek Harness (DSH) as the tenth supported agent.

### Features

- Discovered and read DeepSeek Harness sessions from `DSH_HOME/sessions` (default `~/.dsh`) on macOS, Linux and Windows, decoding its multi-frame Zstandard logs frame by frame without writing to the artifact; compressed logs need Node `^22.19.0 || >=24.0.0` for the native Zstandard decoder. (#377)
- Registered DSH with its own tool display strategy, preferring the contextual hunks DSH attaches to edit results; it declares no resume command because its launcher takes profile-specific arguments. (#377)

### Documentation

- Listed DSH among the supported agents across the READMEs, architecture docs and the landing page. (#377)

### Changelog Detail

- #377 feat: support DeepSeek Harness session discovery @xingkaixin

## [1.0.1] - 2026-08-13

This release hardens the scan, cache and sync pipelines against partial or failed runs, closes a set of remote-access and browser security gaps, removes startup and rendering bottlenecks on large histories, and redesigns the dashboard charts.

### Features

- Redesigned the dashboard charts around shared tiled canvas primitives: daily usage as a stacked token bar with a cost area, agents as bars, and model cost as a ring; the project ranking card was removed in favor of the projects page. (#303)
- Added cursor-based pagination for session snapshots and progressive page loading in the web UI. (#355)
- Streamed live session detail updates incrementally instead of refreshing whole sessions. (#357)

### Security

- Added Content-Security-Policy and other browser security headers, and moved theme bootstrap out of inline scripts. (#345)
- Required authentication for loopback proxies, enforced loopback request authority, and rejected cross-site writes on both remote and loopback transports. (#279, #293, #308, #315, #344)
- Blocked agent scans from following symlinked session files and linked Cursor workspace directories. (#343)
- Minimized credential and path exposure in CLI output. (#353)
- Hardened CI supply-chain controls and verified the published npm artifact before release. (#288, #347)

### Performance

- Removed startup delays by deferring orphan cache cleanup to index writes. (#371)
- Reused SQLite connections, refresh cache snapshots, the search index worker, and analytics session trees across requests. (#354, #356, #360, #361)
- Derived restored session order from the cache instead of re-sorting, and preserved the Claude Code child index across scans. (#362, #363)
- Bounded recent session search, per-session message FTS lookups, OpenCode related-session queries, the Cursor composer scan cache, and scan status delivery across the live pipeline. (#284, #285, #286, #299, #359)
- Stabilized web render hot paths with memoized transcript work and throttled live aggregate refreshes. (#357, #358)
- Pre-staged large search-index backlogs in durable chunks and reused cached smart tags across full rescans. (#305, #326)

### Bug Fixes

- Decoupled full-history maintenance from publishing so background indexing no longer blocks visible session state. (#374)
- Preserved published state across partial, failed or interrupted scans: durable-only publication, atomic commits, partial snapshot facts, failed scan outcomes, and cache outside the scan window. (#275, #277, #294, #295, #296, #334)
- Retained sessions whose sources fail to parse, and stopped permanent startup rescan and Codex source-failure loops. (#278, #324, #326)
- Made session detail publication atomic and versioned persisted detail and derived projections so stale caches re-heal. (#276, #282, #290, #333)
- Corrected cost and pricing: healed missing pricing across agents, kept worker pricing generations consistent, preserved stale pricing caches, re-parsed cached heads when pricing arrives, attributed surplus Codex usage to models, and used inclusive session cost in search. (#304, #307, #316, #325, #327, #330, #337)
- Fixed agent parsing across Cursor, Codex, Claude Code, Kimi, Kimi-Code, Grok, Pi and OpenCode, including composer session ids, session metadata models, oversized rollout headers, timestamp offsets, descendant detail stats, and sessions or local commands with no visible content. (#281, #329, #335, #336, #339, #372, #373)
- Unified session hierarchy consumers and deduplicated session-tree route keys. (#280, #338)
- Kept live updates inside the active window and released deleted fallback trees. (#298, #339)
- Validated and rejected invalid session query parameters and inverted or malformed date windows. (#297, #321, #340)
- Recovered web app surfaces from failures, surfaced sustained live disconnects and detail stream failures, and preserved sidebar keyboard selection. (#340, #341, #342)
- Fixed dashboard chart interaction: bounded stagger progress, stopped resting canvas loops, deduplicated hover updates, and restored keyboard access. (#311, #312, #313, #314)
- Recovered rejected scan worker queues, kept the backfill queue advancing, persisted backfill checkpoints, bounded shutdown with active SSE clients, and serialized worker log writes. (#309, #310, #318, #328)
- Normalized project identity inputs, preserved database scan windows, and preserved omitted session metadata in the cache. (#317, #331, #332)

### Build

- Enforced the Node 22 runtime surface in types, Astro source quality in `apps/www`, and quality-gate coverage for tooling, root sources and agent adapters. (#289, #292, #319, #367, #369)
- Required a web build before bundle tests and made e2e specs discoverable by default. (#323, #368)
- Bumped `actions/checkout`, `actions/upload-artifact`, `actions/download-artifact`, `pnpm/action-setup` and `softprops/action-gh-release`. (#348, #349, #350, #351, #352)
- Removed unused chart dependencies. (#322)

### Documentation

- Derived the Node baseline from `engines`, enforced repository fact consistency and the required CI checklist, refreshed and gated the agent map, and documented remote access security, the cache connection lifecycle and the scan synchronization seam. (#291, #293, #302, #320, #354, #370)

### Changelog Detail

- #375 refactor(sqlite): remove duplicate message FTS @xingkaixin
- #374 fix: decouple full-history maintenance from publishing @xingkaixin
- #352 build(deps): bump actions/download-artifact from 4.3.0 to 8.0.1 @dependabot
- #351 build(deps): bump actions/checkout from 4.4.0 to 7.0.1 @dependabot
- #350 build(deps): bump actions/upload-artifact from 4.6.2 to 7.0.1 @dependabot
- #349 build(deps): bump pnpm/action-setup from 4.3.0 to 6.0.10 @dependabot
- #348 build(deps): bump softprops/action-gh-release from 2.6.2 to 3.0.2 @dependabot
- #371 Fix startup delays caused by cache cleanup @xingkaixin
- #372 fix(grok): filter sessions without visible messages @xingkaixin
- #373 fix(claude): filter empty local commands @xingkaixin
- #370 docs: enforce Node and CI facts @xingkaixin
- #369 chore(ci): close quality gate blind spots @xingkaixin
- #368 fix(ci): require web build for bundle tests @xingkaixin
- #367 test: cover agent adapters and route recovery @xingkaixin
- #366 refactor: consolidate shared failure and tool logic @xingkaixin
- #365 test(web): characterize tool strategies @xingkaixin
- #364 refactor(cache): unify search index planning @xingkaixin
- #363 perf(claudecode): preserve valid child index @xingkaixin
- #362 perf(cache): derive restored session order @xingkaixin
- #361 perf(analytics): reuse session trees per request @xingkaixin
- #360 perf(cli): reuse search index worker @xingkaixin
- #359 fix(cursor): bound composer scan cache @xingkaixin
- #358 perf(web): stabilize render hot paths @xingkaixin
- #357 perf(web): stream incremental live session updates @xingkaixin
- #356 perf(cli): reuse refresh cache snapshots @xingkaixin
- #355 feat(api): paginate session snapshots @xingkaixin
- #354 refactor(cache): reuse SQLite connections @xingkaixin
- #353 fix(cli): minimize credential and path exposure @xingkaixin
- #347 chore(ci): harden supply chain controls @xingkaixin
- #346 refactor(search): return structured highlights @xingkaixin
- #345 Add CSP and browser security headers @xingkaixin
- #344 fix(server): guard remote writes from cross-site requests @xingkaixin
- #343 Block agent scans from following symlinks @xingkaixin
- #342 fix(web): preserve sidebar keyboard selection @xingkaixin
- #341 Fix web failure recovery paths @xingkaixin
- #340 fix: harden API and bookmark edge cases @xingkaixin
- #339 fix: harden scan and index pipelines @xingkaixin
- #338 fix(session-tree): deduplicate route keys @xingkaixin
- #337 fix: preserve accurate cost sources @xingkaixin
- #336 fix: stabilize Cursor session parsing @xingkaixin
- #335 fix: harden Codex and Claude session parsing @xingkaixin
- #334 fix: preserve sync state after cache read failures @xingkaixin
- #333 fix: make session detail publication atomic @xingkaixin
- #332 fix(core): normalize project identity inputs @xingkaixin
- #331 fix: preserve database scan windows @xingkaixin
- #330 fix(search): preserve ranking and inclusive cost @xingkaixin
- #329 fix(core): correct Kimi session facts @xingkaixin
- #328 fix(cli): recover rejected scan queues @xingkaixin
- #327 fix(core): preserve stale pricing caches @xingkaixin
- #326 fix(cli): stop permanent startup rescan loop for SQLite-backed agents @xingkaixin
- #325 fix(core): attribute surplus codex usage to models in cost breakdown @xingkaixin
- #324 fix(core): stop permanent codex source-failure loop on startup @xingkaixin
- #323 test(e2e): discover new specs by default @xingkaixin
- #322 chore(web): remove unused chart dependencies @xingkaixin
- #321 fix(api): reject invalid date filters @xingkaixin
- #320 docs: refresh and gate agent map @xingkaixin
- #319 chore(quality): cover root source files @xingkaixin
- #318 fix(logging): serialize worker log writes @xingkaixin
- #317 fix(cache): preserve omitted session metadata @xingkaixin
- #316 fix: keep worker pricing generations consistent @xingkaixin
- #315 fix(cli): reject cross-site loopback writes @xingkaixin
- #314 fix(web): deduplicate bar chart hover updates @xingkaixin
- #313 fix(web): stop resting canvas chart loops @xingkaixin
- #312 fix(web): restore chart keyboard access @xingkaixin
- #311 fix(web): bound bar chart stagger progress @xingkaixin
- #310 fix(cli): persist backfill checkpoints @xingkaixin
- #309 fix(cli): bound shutdown with active SSE @xingkaixin
- #308 fix(cli): allow proxy authority on loopback @xingkaixin
- #307 fix(core): heal missing pricing across agents @xingkaixin
- #306 fix(core): isolate pre-staged session heads @xingkaixin
- #304 fix(core): re-parse cached session heads once missing model pricing arrives @xingkaixin
- #305 fix(core): pre-stage large search-index backlogs in durable chunks @xingkaixin
- #303 Redesign the dashboard charts @xingkaixin
- #302 refactor: centralize session source synchronization @xingkaixin
- #301 test(coverage): validate critical owners @xingkaixin
- #300 refactor(bookmarks): store reference facts @xingkaixin
- #299 fix: bound OpenCode related session scans @xingkaixin
- #298 fix: keep live updates inside the active window @xingkaixin
- #297 fix: validate session query parameters @xingkaixin
- #296 fix: preserve failed scan outcomes @xingkaixin
- #295 fix(sync): commit durable publications atomically @xingkaixin
- #294 fix(sync): preserve partial scan history @xingkaixin
- #293 fix(cli): require auth for loopback proxies @xingkaixin
- #292 build(www): enforce Astro source quality @xingkaixin
- #291 docs: enforce repository fact consistency @xingkaixin
- #290 fix(cache): preserve migration invariants @xingkaixin
- #289 build(types): enforce Node 22 runtime surface @xingkaixin
- #288 ci(release): verify the published npm artifact @xingkaixin
- #287 refactor(cli): retain scan worker baselines @xingkaixin
- #286 perf(core): bound recent session search @xingkaixin
- #285 Bound scan status delivery across the live pipeline @xingkaixin
- #284 Bound message FTS lookup per candidate session @xingkaixin
- #283 Refactor backfill lifecycle into explicit attempts @xingkaixin
- #282 fix(core): version persisted derived projections @xingkaixin
- #281 fix(core): align Kimi-Code source activity @xingkaixin
- #280 fix: unify session hierarchy consumers @xingkaixin
- #279 fix(cli): enforce loopback request authority @xingkaixin
- #278 fix: retain sessions when source parsing fails @xingkaixin
- #277 fix: preserve cache outside windowed scans @xingkaixin
- #276 fix(cache): version session detail projections @xingkaixin
- #275 fix(sync): reject non-durable checkpoints @xingkaixin
- #274 fix(core): keep session head stats local @xingkaixin

## [1.0.0] - 2026-08-07

This major release rebuilds the CodeSesh console and product experience, adds Grok session support, and hardens concurrent indexing as the project reaches 1.0.

### Features

- Added Grok session discovery, ACP transcript reconstruction, recorded usage and cost, resume support, and semantic rendering for file, terminal, and web tools. (#265)
- Rebuilt the console around global and project dashboards with comparable and custom date ranges, inclusive session-tree metrics, per-model costs, project rankings, and trends. (#266)
- Added project-first navigation, in-place sub-session timelines, and two-level content and tool filtering in the session reader. (#266)
- Redesigned the bilingual product site with the console's visual system, responsive interactive product demos, and refreshed SEO, AEO, social, and AI-readable metadata. (#267, #269)
- Replaced project-ranking Agent names with compact, accessible Agent logos. (#272)

### Breaking Changes

- Removed `DashboardAggregate.dailyTokenActivity` and `DailyTokenBucket`; token details now live in `DashboardAggregate.dailyActivity` through `DashboardDailyBucket`. Dashboard totals now include descendant sessions, while session counts represent top-level trees without double-counting mounted children. (#266)

### Bug Fixes

- Kept sidebar selection exclusive and synchronized with the active route, preventing keyboard navigation from retaining or reopening stale sessions. (#268)
- Prevented SQLite lock and snapshot failures during concurrent cache writes by avoiding redundant schema writes, acquiring write transactions immediately, and applying the busy timeout first. (#270)
- Corrected the sidebar collapse and expand icon directions. (#270)

### Build

- Updated workspace dependencies and adapted the build, worker, and end-to-end configuration for the current pnpm, Astro, Vite, SQLite, Hono, and Playwright releases. (#271)

### Changelog Detail

- #272 feat(web): show only project agent logos @xingkaixin
- #271 chore(deps): update workspace dependencies @xingkaixin
- #270 fix: eliminate SQLite busy failures and swap sidebar toggle icons @xingkaixin
- #269 feat(www): redesign product landing page @xingkaixin
- #268 fix(web): prevent duplicate session selection @xingkaixin
- #267 feat(www): align landing with interactive console UI @xingkaixin
- #266 feat(web): rebuild the UI against the redesign prototype @xingkaixin
- fix: relocate agent-skills ignore entries to standard section @xingkaixin
- #265 feat(core): support Grok sessions @xingkaixin

## [0.19.0] - 2026-08-02

This release brings nested subagent sessions into one session tree, adds Kimi-Code support, and makes large or interrupted scans resumable while improving long-title navigation and subagent details.

### Features

- Added Kimi-Code session discovery, parsing, tool rendering, and registration. (#259)
- Added nested session trees that preserve parent-child relationships and aggregate subagent token statistics for ZCode, Codex, and Claude Code. (#256, #257, #263)
- Added checkpointed, resumable full-history indexing with batched backfills and durable scan progress. (#260)

### Bug Fixes

- Surfaced final Codex subagent output inside parent session details and kept Claude child transcripts visible as roots when their parent file is missing. (#258, #263)
- Kept out-of-window sessions and available agents stable while scans run, and corrected scan finalization and progress behavior across interrupted refreshes. (#260)
- Made long session titles scroll smoothly and kept parent-session actions available in the sidebar. (#261, #262)

### Performance

- Indexed Codex subagent files once per pass, reparsed only changed sources and affected parents, and committed large search-index updates in resumable chunks. (#260)

### Changelog Detail

- #263 feat(core): support Claude Code subagents @xingkaixin
- #262 fix(web): keep session title scrolling readable @xingkaixin
- #261 feat(web): improve long session title behavior @xingkaixin
- #260 feat: add nested session trees and resumable scans @xingkaixin
- #259 feat(kimi-code): add Kimi-Code session support @xingkaixin
- #258 fix(core): surface Codex subagent output @xingkaixin
- #257 feat(core): fold Codex subagent sessions into parent @xingkaixin
- #256 feat(core): fold ZCode subagent sessions into parent @xingkaixin

## [0.18.0] - 2026-07-30

This release secures remote and local session data, prevents failed or incomplete scans from corrupting published state, and removes major loading and rendering bottlenecks across large session histories.

### Features

- Added encrypted remote access with direct TLS termination and trusted-proxy transport validation. (#240)

### Security

- Closed a Windows static-file path traversal by upgrading the Hono server and pinning the served-root boundary. (#231)
- Blocked off-origin transcript media requests and bounded inline media payloads. (#237)
- Restricted session databases, sidecars, backups, and logs to their owner. (#249)

### Bug Fixes

- Published session updates only after persistence and search indexing succeed, and preserved existing sessions when an Agent scan fails or becomes unavailable. (#230, #238)
- Detected WAL-mode database commits in fingerprints and file watching. (#239)
- Preserved opaque session IDs across routes, API requests, and CLI startup URLs. (#233)
- Defined dashboard windows by calendar days across daylight-saving transitions. (#234)
- Limited file activity by distinct session and kept Markdown search highlights synchronized with the active query. (#235, #236)
- Made pricing refreshes atomic, bounded, cancellable, and consistent within a scan generation. (#250)
- Stabilized session timeline layout and detail queries, coalesced live updates, and batched detail streaming to prevent rendering and loading stalls. (#254)

### Performance

- Allocated colliding sidebar paths in amortized constant time and read Cursor bubbles in one linear scan. (#232, #241)
- Indexed virtual timeline heights in logarithmic time. (#242)
- Loaded route surfaces and syntax highlighting on demand, reducing initial JavaScript from 459 KB to 259 KB gzipped. (#243)
- Read all parts for a session in one query and bounded the Web transcript cache to the active and two most recent details. (#247, #248)

### Refactor

- Centralized project identity kinds, keys, and comparison in the shared contract. (#252)

### Build

- Added a release preflight that verifies the tag and all versioned manifests before publishing. (#244)
- Replaced shell-specific clean commands with a cross-platform script and verified clean rebuilds on every CI operating system. (#246)
- Added structural performance growth-rate gates to CI. (#253)

### Documentation

- Clarified that `--json` exports a session index rather than a full transcript backup. (#245)
- Reframed the PRD as an inception document and linked current architecture sources. (#251)
- Documented the performance assurance layers. (#253)

### Changelog Detail

- #254 fix(web): prevent session timeline rendering and loading stalls @xingkaixin
- #253 chore(perf): gate performance structurally, not by wall-clock @xingkaixin
- #252 refactor: give project identity one owner @xingkaixin
- #251 docs: stop the PRD from describing a deleted architecture @xingkaixin
- #250 fix: make pricing refreshes deterministic @xingkaixin
- #249 fix: keep session storage and logs owner-only @xingkaixin
- #248 perf(web): bound how many transcripts the cache retains @xingkaixin
- #247 perf(core): read a session's parts in one query @xingkaixin
- #246 chore: make pnpm clean work on Windows @xingkaixin
- #245 docs: describe --json as a session index @xingkaixin
- #244 chore: verify release versions before publishing @xingkaixin
- #243 perf: load route surfaces on demand @xingkaixin
- #242 perf(web): index virtual list heights logarithmically @xingkaixin
- #241 perf: read Cursor bubbles once per scan @xingkaixin
- #240 feat: encrypt remote access transport @xingkaixin
- #239 fix: detect WAL-mode database commits @xingkaixin
- #238 fix: never read a failed database scan as an empty agent @xingkaixin
- #237 fix: keep transcript media local @xingkaixin
- #236 fix(web): render search highlights through the markdown tree @xingkaixin
- #235 fix(core): limit file activity search by session, not row @xingkaixin
- #234 fix: define dashboard windows in calendar days @xingkaixin
- #233 fix: carry opaque session ids through routes and the API @xingkaixin
- #232 perf(web): allocate sidebar paths in amortized constant time @xingkaixin
- #231 fix: close the Windows static path traversal @xingkaixin
- #230 fix: gate session publication on successful persistence @xingkaixin

## [0.17.0] - 2026-07-27

This release hardens large-history performance across scanning, APIs, and the session timeline, fixes live-scan and cache correctness issues that could drop or stale sessions, and reworks domain contracts around explicit session references and centralized agent capabilities.

### Performance

- Streamed agent transcripts and single-pass Pi parsing instead of loading whole session files into memory; kept Kimi source enumeration off the transcript path. (#190, #192, #193)
- Cached the session-alias read model and snapshot aggregate API responses; optimized session-detail payloads. (#196, #214, #215)
- Merged per-agent live session shards without full re-sorts; reused CLI refresh workers and returned incremental deltas. (#197, #209)
- Virtualized the Web session timeline for long histories. (#213)

### Bug Fixes

- Assembled multi-chunk JSONL records in linear time. (#191)
- Stopped deleting cached sessions that fall outside the current scan window. (#198)
- Preserved session reference identity across Web navigation; unified live cache invalidation and cross-source search filters. (#200, #201, #202)
- Unified session publication commits and offloaded database refresh scans so the CLI event loop stays responsive. (#203, #208)
- Cached session-index snapshots and reused rendered message markdown while scrolling. (#211, #212)
- Distinguished alias validation errors in the API. (#226)
- Avoided blocking startup on message migration and skipped expensive FTS integrity checks at open. (#227, #228)

### Refactor

- Modeled session references explicitly and normalized message parts and public domain terminology. (#216, #217, #218, #219)
- Centralized agent capabilities, file sources, and session watch plans; shared one source change-detection pass. (#194, #204, #220, #221)
- Materialized session details, narrowed the cache schema boundary, and removed cache shadow writes. (#205, #206, #210)
- Unified the Web session-detail model and shared file tool strategies; migrated Web and product-site icons from Lucide to Hugeicons. (#199, #207, #224)
- Split API handlers and AgentSyncEngine responsibilities; tightened core public exports. (#195, #223, #225)

### Documentation

- Refreshed the scanning and caching architecture documentation. (#222)

### Changelog Detail

- #228 fix(cache): avoid startup FTS integrity checks @xingkaixin
- #227 fix(cache): avoid blocking startup on message migration @xingkaixin
- #226 fix(api): distinguish alias validation errors @xingkaixin
- #225 refactor(core): tighten public exports @xingkaixin
- #224 refactor(web): share file tool strategies @xingkaixin
- #223 refactor(cli): split AgentSyncEngine responsibilities @xingkaixin
- #222 docs: refresh scanning architecture @xingkaixin
- #221 refactor(agents)!: centralize agent capabilities @xingkaixin
- #220 refactor(agents): centralize file sources @xingkaixin
- #219 refactor(domain)!: align public terminology @xingkaixin
- #218 refactor(contract)!: normalize message parts @xingkaixin
- #217 refactor(contract)!: unify session references @xingkaixin
- #216 refactor: model session references explicitly @xingkaixin
- #215 perf: optimize session detail responses @xingkaixin
- #214 perf(api): cache snapshot aggregate responses @xingkaixin
- #213 perf(web): virtualize session timeline @xingkaixin
- #212 fix(web): reuse message markdown while scrolling @xingkaixin
- #211 fix(core): cache session index snapshots @xingkaixin
- #210 refactor(core): remove cache shadow writes @xingkaixin
- #209 perf(cli): reuse refresh workers and return deltas @xingkaixin
- #208 fix(cli): offload database refresh scans @xingkaixin
- #207 refactor(web): unify session detail model @xingkaixin
- #206 refactor(core): materialize session details @xingkaixin
- #205 refactor(core): narrow cache schema boundary @xingkaixin
- #204 refactor(agents): own session watch plans @xingkaixin
- #203 fix(cli): unify session publication commits @xingkaixin
- #202 fix(web): unify live cache invalidation @xingkaixin
- #201 fix(search): unify cross-source filters @xingkaixin
- #200 fix(web): preserve session reference identity @xingkaixin
- #199 refactor(icons): migrate web and www from lucide to hugeicons @xingkaixin
- #198 fix(agents): stop deleting cached sessions outside the scan window @xingkaixin
- #197 perf(live): merge per-agent session shards instead of re-sorting @xingkaixin
- #196 perf(api): cache the session alias read model @xingkaixin
- #195 refactor(api): split handlers into parsing, aliases and analytics @xingkaixin
- #194 refactor(agents): share one source change-detection pass @xingkaixin
- #193 perf(agents): stream transcripts instead of loading whole files @xingkaixin
- #192 perf(pi): parse session files in one streaming pass @xingkaixin
- #191 fix(jsonl): assemble long records in linear time @xingkaixin
- #190 perf(kimi): keep source enumeration off transcripts @xingkaixin

## [0.16.0] - 2026-07-23

This release adds persistent light, dark, and system themes across the Web app and product site, improves live-session correctness and large-history performance, and strengthens diagnostics, accessibility, and production quality gates.

### Features

- Added light, dark, and system theme controls to the Web app and product site, including persisted preferences, theme-aware agent icons, syntax highlighting, and tool output colors. (#178, #179, #180)
- Persisted versioned app-shell preferences across sessions. (#159)
- Added a Core diagnostics channel and CLI logger bridge so previously silent adapter, cache, JSONL, and SQLite failures are observable. (#160)
- Redesigned the product landing page with clearer sections, improved layout, and stronger accessibility semantics.
- Unified Web interaction motion through shared tokens and transitions. (#170)

### Bug Fixes

- Refresh changed session details during live scans so already-open sessions no longer remain stale. (#184)
- Decoupled head-cache initialization from search-index completeness and stopped rewriting the state schema on every database open. (#161, #165)
- Rebuilt the sidebar session action menu on Base UI and improved scan-status and copy-feedback announcements. (#172, #173)
- Restored the product showcase dialog label and isolated mutable end-to-end fixtures. (#157, #181)

### Performance

- Removed redundant enumeration, filesystem stat, and parsing work from the scan hot path; cached event-path signatures and project identities; and matched aliases without rerunning full search. (#162, #163, #164, #166)
- Virtualized large flat session lists, corrected grouped-session sorting, compressed API responses, and tracked timeline anchors with `IntersectionObserver`. (#167, #168)
- Optimized the product site to achieve perfect Lighthouse scores and isolated production analytics from local and preview builds. (#188)

### Accessibility

- Improved form error associations, skip-link and heading structure, timeline target sizes, number readability, and sidebar interaction semantics. (#171, #174, #175)

### Refactor

- Validated external adapter data at parse boundaries and unified field narrowing with drift reporting. (#176, #177)
- Consolidated Web surface colors into theme tokens, replaced pathname parsing with declarative route matches, and unified remote state with TanStack Query. (#156, #158, #169)

### Tests

- Expanded runtime-plan, semantic tool output, live-refresh, and cross-agent aggregation coverage; improved end-to-end failure diagnostics; and extended coverage gates to all production source. (#182, #183, #185, #186, #187)

### Changelog Detail

- #188 perf(www): achieve perfect Lighthouse scores @xingkaixin
- #187 test(e2e): cover cross-agent aggregation @xingkaixin
- #186 test(e2e): improve failure diagnostics @xingkaixin
- #185 test(cli): cover runtime plan @xingkaixin
- #184 fix(live): refresh changed session details @xingkaixin
- #183 test(web): cover semantic tool outputs @xingkaixin
- #182 test(coverage): gate all production source @xingkaixin
- #181 fix(e2e): isolate mutable fixtures @xingkaixin
- #180 fix: adapt agent icons and tool output colors to dark mode @xingkaixin
- #179 feat(www): add dark mode to landing page @xingkaixin
- #178 feat(web): add dark mode with theme toggle @xingkaixin
- #177 refactor(core): unify field narrowing via narrowField @xingkaixin
- #176 refactor: validate external data at adapter parse boundaries @xingkaixin
- #175 chore(web): widen timeline hit targets to 24px @xingkaixin
- #174 chore(web): fix form error wiring, skip link, heading levels @xingkaixin
- #173 fix(web): rebuild sidebar session menu on Base UI Menu @xingkaixin
- #172 fix(web): announce scan status and copy feedback politely @xingkaixin
- #171 chore(web): enable tabular figures in console mono @xingkaixin
- #170 feat(web): unify motion tokens and interaction transitions @xingkaixin
- #169 refactor(web): consolidate surface colors into tokens @xingkaixin
- #168 perf(web): track timeline anchors with IntersectionObserver @xingkaixin
- #167 perf: sidebar scalability — list virtualization, sort fix, API compression @xingkaixin
- #166 perf(core): cache project identity per process with TTL @xingkaixin
- #165 fix: decouple head cache init from search index completeness @xingkaixin
- #164 perf(cli): match aliases directly instead of full re-search @xingkaixin
- #163 perf: cache event-path session signatures per agent @xingkaixin
- #162 perf: eliminate redundant enumeration, stat and parse in scan hot path @xingkaixin
- #161 fix(core): stop rewriting state schema on every db open @xingkaixin
- #160 feat: add core diagnostics channel for silent failures @xingkaixin
- #159 feat(web): persist app shell UI preferences @xingkaixin
- #158 refactor(web): replace pathname parsing with route matches @xingkaixin
- #157 fix(www): restore showcase dialog label @xingkaixin
- #156 refactor(web): unify remote state with TanStack Query @xingkaixin
- feat(www): redesign landing page sections with improved layout and a11y @xingkaixin

## [0.15.0] - 2026-07-20

This release makes session tool calls easier to read: Codex code-mode exec calls are decoded back into native tool displays, tools render with semantic visualizations, and the timeline colors tools by activity.

### Features

- Decoded Codex code-mode `exec` tool calls back into native tool displays (bash, patch, write_stdin, node_repl, subagent, MCP), added dedicated renderers for `update_plan`, `web__run`, and `view_image`, split multi-call exec programs into ordered tool parts, and refreshed stale cached Codex details on upgrade via a lightweight pending-reindex migration. (#152)
- Added semantic tool visualizations and semantic rendering of Claude messages, while preserving Claude tool images and task tools. (#153)
- Colored the session timeline tools by activity classification. (#154)

### Changelog Detail

- #154 feat: color timeline tools by activity @xingkaixin
- #153 feat: add semantic tool visualizations @xingkaixin
- #152 feat(codex): decode code-mode exec into native tool displays @xingkaixin

## [0.14.0] - 2026-07-18

This release adds persistent session aliases and interactive time-range filtering, while improving navigation, motion, search backfill memory use, and internal module boundaries.

### Features

- Added persistent local session aliases that appear across session lists, bookmarks, activity views, details, and search results. (#132)
- Added Web time-range presets and custom date ranges, with complete-history backfill and range-aware dashboards, projects, agents, sessions, search, and live updates. (#133)
- Refined navigation and transient surface motion with reduced-motion support. (#135)

### Bug Fixes

- Aligned route-derived navigation and search context state, cancelled stale time-window loads, and kept rolling preset windows current. (#136, #137, #138)
- Restored keyboard focus after closing session action menus. (#139)
- Restored dragged receipt motion and streamed search-index backfill to avoid loading the full history into memory. (#141)

### Documentation

- Corrected architecture and tooling documentation drift. (#140)

### Refactor

- Unified file-agent transcript assembly and scan finalization, then consolidated shared cache metadata, agent registry metadata, and session normalization truth sources. (#143, #144, #145)
- Centralized CLI agent synchronization, scan interfaces, and time-window resolution. (#146, #147)
- Consolidated Web session refresh state, extracted app-shell models, and centralized agent identity metadata across Core, CLI, and Web. (#148, #149, #150)

### Tests

- Expanded unit coverage and quality gates across Core, CLI, and Web, including per-module test seams for cache, pricing, state, and utilities. (#134, #142)

### Changelog Detail

- #150 refactor: centralize agent identity metadata @xingkaixin
- #149 refactor(web): extract app shell models @xingkaixin
- #148 refactor(web): consolidate session data refresh @xingkaixin
- #147 refactor(cli): centralize scan interfaces and time windows @xingkaixin
- #146 refactor(cli): centralize agent sync lifecycle @xingkaixin
- #145 refactor: consolidate core and CLI truth sources @xingkaixin
- #144 refactor(core): centralize scan finalization @xingkaixin
- #143 refactor(core): unify file agent transcript assembly @xingkaixin
- #142 test(core): add per-module test seams @xingkaixin
- #141 fix: restore receipt motion and stream search backfill @xingkaixin
- #140 docs: correct architecture and tooling drift @xingkaixin
- #139 fix(web): restore session menu keyboard focus @xingkaixin
- #138 fix(web): keep rolling time windows current @xingkaixin
- #137 fix(web): cancel stale window data loads @xingkaixin
- #136 fix(web): align route-derived navigation state @xingkaixin
- #135 feat(web): refine navigation and transient motion @xingkaixin
- #134 test: improve unit test coverage @xingkaixin
- #133 feat: add session time range filtering @xingkaixin
- #132 feat: add local session aliases @xingkaixin

## [0.13.0] - 2026-07-12

This release adds timeline navigation for long sessions, improves scan and search reliability, and strengthens remote access and build validation.

### Features

- Added a sticky session message timeline with a canvas minimap, viewport tracking, and click-or-drag navigation for long session details. (#101)
- Added authenticated remote session access so sessions can be securely served beyond the local machine. (#114)

### Bug Fixes

- Isolated projects with colliding raw keys by including project kind and key in project identities and filters. Project-filter API queries must now provide both fields. (#102)
- Serialized per-agent scan work, stopped search workers atomically, settled early worker exits, cleaned up cancelled SSE streams, and stopped active scans during shutdown. (#103, #104, #115, #116, #117)
- Prevented stale session-detail responses from committing after route changes or refreshes, and made search failures recoverable. (#105, #119)
- Added keyboard access to dashboard charts and handled clipboard failures on the product site. (#121, #122)
- Streamed large Codex JSONL files during parsing to avoid worker out-of-memory failures on sessions exceeding 400 MB. (#101)
- Polished showcase motion and copy. (#130)

### Performance

- Batched incremental search-index state updates, coalesced pending index jobs, skipped redundant session queries for file-only searches, and bounded receipt simulation work. (#107, #108, #112, #129)

### Build

- Added parallel TypeScript 7 and TypeScript 6 toolchains, and moved Core declaration generation to TypeScript 6. (#100)
- Upgraded dependencies and pnpm to 11.11.0, migrated the dialog implementation from Radix UI to Base UI, and enabled CLI type-checking during build and release. (#111, #113)
- The published CLI now requires Node.js 22 or newer. (#118)

### Refactor

- Added a browser-safe shared HTTP contract for Core, CLI, and Web, and centralized session search semantics and session indexing. (#109, #110, #124)
- Unified detail drawer behavior, removed virtual-list polling, deepened live-scan lifecycle ownership, composed the Web app from route modules, and split search cache modules by concern. (#120, #123, #125, #126, #127)

### Tests

- Fixed package-specific Vitest environments, established website interaction coverage, and gated high-risk coverage scopes in CI. (#106, #122, #128)

### Changelog Detail

- #130 fix(ui): polish showcase motion and copy @xingkaixin
- #129 perf(web): cap receipt simulation work @xingkaixin
- #128 test(ci): gate high-risk coverage scopes @xingkaixin
- #127 refactor(core): split search cache modules @xingkaixin
- #126 refactor(web): compose app from route modules @xingkaixin
- #125 refactor(cli): deepen live scan lifecycles @xingkaixin
- #124 refactor(core): centralize session indexing @xingkaixin
- #123 refactor(web): remove virtual list polling @xingkaixin
- #122 test(e2e): establish website interaction baseline @xingkaixin
- #121 fix(web): add keyboard access to charts @xingkaixin
- #120 refactor(web): unify detail drawer behavior @xingkaixin
- #119 fix(web): make search failures recoverable @xingkaixin
- #118 chore(cli)!: require Node.js 22 @xingkaixin
- #117 fix(cli): stop active scans on shutdown @xingkaixin
- #116 fix(cli): clean up cancelled SSE streams @xingkaixin
- #115 fix(cli): settle early scan worker exits @xingkaixin
- #114 fix: secure remote access @xingkaixin
- #113 chore(deps): upgrade packages and migrate to base-ui @xingkaixin
- #112 perf(search): skip redundant sessions query for file-only search @xingkaixin
- #111 chore: add type-check gate to cli package @xingkaixin
- #110 refactor: deep session search module @xingkaixin
- #109 refactor: browser-safe HTTP contract module @xingkaixin
- #108 perf(search): coalesce pending index jobs @xingkaixin
- #107 perf(search): batch incremental index state @xingkaixin
- #106 fix(test): honor project Vitest environments @xingkaixin
- #105 fix(web): cancel stale session detail requests @xingkaixin
- #104 fix(live-scan): stop search workers atomically @xingkaixin
- #103 fix(live-scan): serialize agent scan operations @xingkaixin
- #102 fix(projects)!: use composite project identities @xingkaixin
- #101 feat(web): session message timeline with minimap navigation @xingkaixin
- #100 chore: dual-install TypeScript 7 and 6 @xingkaixin

## [0.12.0] - 2026-07-03

This release hardens scan refresh performance, local server safety, and live Web updates, while continuing the Web UI module split for maintainability.

### Bug Fixes

- Eliminated scan stalls, redundant rescans, and stale scanning indicators by moving project identity finalization into the refresh worker, memoizing cache schema setup, avoiding repeated FTS integrity checks, and throttling refreshes for rapidly changing sessions. (#98)
- Bounded incremental scans to the active display window and moved full-history reconciliation into a low-priority background pass, reducing startup and refresh cost on large local histories. (#89)
- Bound the CLI HTTP server to `127.0.0.1` by default and added an explicit `--host` option for external access, so unauthenticated local session data is not exposed to the LAN unless requested. (#90)
- Reconnect the Web SSE stream after closed connections or CLI restarts, with backoff, catch-up refresh, and a persistent reconnecting notice. (#93)

### Improvements

- Polished the shortcut help dialog with Radix Dialog focus handling, keyboard and overlay dismissal, reduced-motion-aware animations, and simplified shortcut grouping. (#97)

### Refactor

- Extracted Web data hooks, sidebar, keyboard shortcuts, session detail submodules, format helpers, API helpers, and per-agent tool strategies to reduce the size of `App` and `SessionDetail` and make behavior easier to test. (#74, #75, #76, #77, #78, #79, #80, #81, #83, #84, #85, #86, #87, #91, #92, #94, #95)
- Consolidated `LiveScanStore` refresh state into one map and removed dead cache/search exports. (#82, #96)

### Tests

- Completed dashboard `SessionStats` fixtures and expanded coverage around scan behavior, Web hooks, API helpers, and formatting modules. (#88)

### Changelog Detail

- #98 fix: eliminate scan stalls, redundant rescans, and stale scanning status @xingkaixin
- #97 chore(web): polish shortcut help dialog with Radix and motion @xingkaixin
- #96 refactor(cli): consolidate LiveScanStore refresh state into one map @xingkaixin
- #95 refactor(web): split tool-strategy.ts into per-agent files @xingkaixin
- #94 refactor(web): extract AppSidebar, useKeyboardShortcuts, ShortcutHelpDialog from App.tsx @xingkaixin
- #93 fix(web): reconnect SSE stream after it fully closes @xingkaixin
- #92 refactor(web): extract fetchJson helper in api.ts @xingkaixin
- #91 refactor(web): consolidate format helpers into lib/format @xingkaixin
- #90 fix(cli): bind HTTP server to loopback by default @xingkaixin
- #89 fix: bound incremental scans to the display window @xingkaixin
- #88 test(core): complete dashboard SessionStats fixtures @xingkaixin
- #87 refactor(web): extract session-detail-aux from SessionDetail @xingkaixin
- #86 refactor(web): extract message-list virtualization @xingkaixin
- #85 refactor(web): extract message-rendering from SessionDetail @xingkaixin
- #84 refactor(web): extract session-toc from SessionDetail @xingkaixin
- #83 refactor(web): extract file-change-tracker from SessionDetail @xingkaixin
- #82 refactor(core): collapse dead exports in cache/search.ts @xingkaixin
- #81 refactor(web): extract useInitialLoad and useLiveSync @xingkaixin
- #80 refactor(web): extract base data-layer hooks @xingkaixin
- #79 refactor(web): extract dashboard hooks @xingkaixin
- #78 refactor(web): extract useBookmarks hook @xingkaixin
- #77 refactor(web): extract useSessionSearch hook @xingkaixin
- #76 refactor(web): extract useSessionDetail hook @xingkaixin
- #75 refactor(web): extract useScanStatus hook @xingkaixin
- #74 refactor(web): table-dispatch tool strategy @xingkaixin

## [0.11.0] - 2026-06-23

### Features

- Added ZCode as a supported coding agent, including local session discovery, OpenCode-compatible SQLite parsing, live watch targets, Web UI icon coverage, and ZCode-specific tool displays. (#72)

### Bug Fixes

- Improved Web layout behavior around session details by collapsing side panels on tablet, overlaying the session receipt, measuring virtual rows before paint, and making the app sidebar collapsible. (#72)

### Refactor

- Extracted the shared OpenCode SQLite source so OpenCode-compatible agents can reuse the same parser without duplicating adapter logic. (#72)

### Changelog Detail

- #72 feat(agents): add ZCode session support @xingkaixin

## [0.10.0] - 2026-06-22

This release focuses on internal architecture refactoring across core, CLI, and the Web app, decomposing large modules into focused ones for maintainability.

### Bug Fixes

- Restored recursive file watch support on IBM i so live session refresh works again on that platform. (#70)
- Corrected SEO/AEO metadata inconsistencies on the product landing page. (#57)

### Documentation

- Synced the `llms-full.txt` build requirements to Node 24 and pnpm 11.5.1. (#68)

### Refactor

- Reshaped the agent adapter seam to centralize change detection. (#58)
- Split the cache module by concern and converged shared scan orchestration helpers. (#59, #60)
- Extracted a `SessionWatcher` deep module from `LiveScanStore` and sank dashboard aggregation into core. (#61, #62)
- Decomposed the Web `App` and `SessionDetail` into focused subcomponents and pure logic modules (tool normalization, path extraction, diff, file change, tool strategy). (#63, #64, #65, #66, #67)

### Tests

- Isolated project identity tests from host `/tmp` manifests. (#69)

### Changelog Detail

- #70 fix(watcher): restore ibmi recursive watch support @xingkaixin
- #69 test: isolate project identity from host /tmp manifests @xingkaixin
- #68 fix(www): sync llms-full.txt build requirements to Node 24 / pnpm 11.5.1 @xingkaixin
- #67 refactor(web): extract App subcomponents @xingkaixin
- #66 refactor(web): extract App pure logic into lib modules @xingkaixin
- #65 refactor(web): extract tool-strategy module from SessionDetail @xingkaixin
- #64 refactor(web): extract path-extract, diff, file-change modules @xingkaixin
- #63 refactor(web): extract tool-normalize module from SessionDetail @xingkaixin
- #62 refactor(analytics): sink dashboard aggregation to core @xingkaixin
- #61 refactor(cli): extract SessionWatcher deep module from LiveScanStore @xingkaixin
- #60 refactor(scan): converge shared orchestration helpers @xingkaixin
- #59 refactor(cache): split god module by concern @xingkaixin
- #58 refactor(agent): reshape adapter seam for change detection @xingkaixin
- #57 fix(www): correct landing page SEO/AEO inconsistencies @xingkaixin

## [0.9.1] - 2026-06-17

### Features

- Session detail resume command copying now includes Pi, matching other supported agents. (#55)

### Bug Fixes

- Deduplicate Claude Code per-request usage costs so token and cost totals are not inflated when the same usage block appears more than once. (#54)

### Changelog Detail

- #55 feat(resume): add Pi session command @xingkaixin
- #54 fix(claude): dedupe request usage costs @xingkaixin

## [0.9.0] - 2026-06-16

### Features

- Added Pi as a supported coding agent, including local session discovery, parsing, agent registration, icons, CLI package metadata, README coverage, and product landing page copy. (#49, #52)

### Bug Fixes

- Hide agents with zero sessions in the current statistics window so unused or inactive agents do not clutter dashboard summaries. (#48)
- Show relative file paths for supported agent tool displays when the session working directory is known, reducing noisy absolute paths in session details. (#50)
- Updated the session detail table of contents filter to use tri-state selection, so users can quickly clear all currently selected groups and see partial-selection state. (#51)

### Changelog Detail

- #52 feat(www): add Pi to landing page @xingkaixin
- #51 fix(web): add TOC tool filter tristate @xingkaixin
- #50 fix(agent): show relative tool paths @xingkaixin
- #49 feat(agent): add Pi session support @xingkaixin
- #48 fix(api): hide empty agents @xingkaixin

## [0.8.0] - 2026-06-05

### Features

- Added an opt-in React render profiler for the Web UI, with localStorage controls, per-component render timing, custom session-detail measurements, and optional client event logging for slow commits. (#45)

### Performance

- Deferred the session detail receipt render and memoized sidebar/bookmark handlers to reduce heavy detail-page and session-tree render work. (#45)
- Expanded the performance benchmark script with warm/cold cache modes, direct or click navigation, representative target selection, `--days 0` support, React profile collection, and richer timeout diagnostics. (#45)

### Build

- Upgraded pnpm to 11.5.1, pinned it in `mise.toml`, and let CI/release workflows use the package manager version declared by the repo. (#46)
- Updated runtime and build dependencies across the CLI, core, web app, landing page, and test tooling, including React, React Router, Hono, better-sqlite3, Tailwind, Vite, Astro, Vitest, Playwright, oxlint, and Turbo. (#46)

### Changelog Detail

- #46 build: upgrade dependencies and pnpm @xingkaixin
- #45 feat(perf): add benchmark profiling @xingkaixin

## [0.7.2] - 2026-05-30

### Bug Fixes

- Avoid blocking startup refresh work so the server can become available while background refresh continues. (#42)
- Avoid Codex refresh storms triggered by index metadata updates. (#43)

### Documentation

- Added the animated CodeSesh logo and refreshed README branding.

### Changelog Detail

- #43 fix(codex): avoid refresh storms from index updates @xingkaixin
- #42 fix: avoid blocking startup refresh @xingkaixin

## [0.7.1] - 2026-05-22

### Bug Fixes

- Avoid using the writable cache connection for file activity reads, except when path filtering requires FTS. (#40)

### Changelog Detail

- #40 fix: avoid writable file activity reads @xingkaixin

## [0.7.0] - 2026-05-22

### Features

- Added resume command copying across supported agents, extending the session detail recovery workflow beyond Claude Code. (#19)
- Grouped Codex scratch chats under a stable project identity so temporary Codex sessions stay organized. (#32)
- Improved session cache initialization so the Web UI can start from a coherent cache state more reliably. (#38)

### Bug Fixes

- Fixed cache, live refresh, and cold-start edge cases around project identity, incremental persistence, serving order, and session details. (#20, #22, #31, #34, #37)
- Fixed search and file activity hot paths by removing message-match N+1 work and optimizing file activity lookup. (#23, #24)
- Added dynamic port fallback when the requested HTTP port is unavailable. (#28)
- Improved Codex tool display and normalized namespaced Codex tool labels. (#35, #36)

### Performance

- Optimized dashboard aggregation, session detail rendering, app session derivations, startup scans, follow-up hot paths, and startup refresh scheduling. (#21, #25, #26, #27, #29, #33)
- Added session cache fingerprints to avoid unnecessary cache refresh work. (#30)

### Changelog Detail

- #38 feat: improve session cache initialization @xingkaixin
- #37 fix: handle cold-start session details @xingkaixin
- #36 fix: improve Codex tool display @xingkaixin
- #35 fix(codex): normalize namespaced tool labels @xingkaixin
- #34 fix(cli): normalize project identity on refresh @xingkaixin
- #33 perf: defer startup refresh @xingkaixin
- #32 [codex] Group Codex scratch chats @xingkaixin
- #31 fix(cli): sync session cache before serving @xingkaixin
- #30 perf: track session cache fingerprints @xingkaixin
- #29 perf: improve startup scan performance @xingkaixin
- #28 fix(cli): add dynamic port fallback @xingkaixin
- #27 perf: fix follow-up performance hotspots @xingkaixin
- #26 perf(web): index app session derivations @xingkaixin
- #25 perf(web): optimize session detail rendering @xingkaixin
- #24 fix: optimize file activity search @xingkaixin
- #23 fix(search): remove message match N+1 @xingkaixin
- #22 fix: persist live refresh incrementally @xingkaixin
- #21 perf: optimize dashboard aggregation @xingkaixin
- #20 fix: cache project scope identity @xingkaixin
- #19 feat(web): add agent resume copy commands @xingkaixin

## [0.6.1] - 2026-05-12

### Bug Fixes

- Fixed project detail routing for path-based projects by using a single encoded route key. (#18)

### Changelog Detail

- #18 fix(projects): use single route encoding @xingkaixin

## [0.6.0] - 2026-05-12

### Features

- Added project browse mode with a `/projects` overview, project-scoped dashboards, cross-agent project session navigation, and project identity preservation in routes. (#17)
- Added structured global search with query qualifiers and UI filters for agent, project, smart tag, tool, file activity, and cost ranges. (#16)
- Added a global file activity index that records read, edit, write, and delete events from tool calls, then exposes them through search and API filters. (#15)
- Added SQLite schema migrations and backup support so local cache upgrades can evolve the shared session, search, bookmark, and file activity store. (#9)
- Added a Claude Code copy-resume-command button that builds worktree-aware `claude --resume` commands from the session detail view. (#6)

### Reliability

- Unified agent parse cleanup so internal tool/event noise is normalized consistently across supported adapters. (#13)
- Normalized session persistence around structured session rows, parent session upserts, project identity backfills, and file activity data. (#11)
- Hardened the LiveScan watcher with a more durable refresh pipeline and a non-recursive watch fallback. (#10)

### Performance

- Optimized FTS bulk sync with bulk/incremental modes and more durable trigger handling for large cache updates. (#12)

### Tests

- Added Playwright e2e coverage and SQLite migration smoke tests, including a longer migration timeout for slower environments. (#14)

### Changelog Detail

- #17 feat(projects): add project browse mode @xingkaixin
- #16 Add structured global search @xingkaixin
- #15 Add global file activity index @xingkaixin
- #14 Add e2e and migration smoke tests @xingkaixin
- #13 feat(core): unify agent parse cleanup @xingkaixin
- #12 perf(search): optimize FTS bulk sync @xingkaixin
- #11 feat(cache): normalize session persistence @xingkaixin
- #10 refactor: harden livescan watcher @xingkaixin
- #9 feat: Add SQLite migrations and backups @xingkaixin
- #6 feat(web): add copy-resume-command button to Claude Code sidebar @nengqi

## [0.5.0] - 2026-05-02

- feat(core): add smart tag classification for bugfixes, refactors, features, tests, docs, planning, git, build, and exploration workflows
- feat(core): add pricing data, model aliases, and estimated cost calculation when sessions only record token usage
- feat(codex): parse model usage from token count events
- feat(web): add a project-aware session tree sidebar with bookmark toggles and smart tag filters
- feat(web): add an interactive receipt summary to session details
- feat(web): improve dashboard charts with Recharts and replace the tool output highlighter implementation
- feat(cli): add structured local logs, client-side UI event logging, and a performance benchmark script
- feat(www): add SEO metadata, Open Graph/Twitter cards, sitemap, robots.txt, and a social preview image
- fix(cli): keep the published CLI runtime compatible with Node.js 18 by using `chokidar` v4
- test: add live scan store, Kimi cache refresh, project identity, pricing, and filesystem coverage

## [0.4.1] - 2026-04-24

- fix(cli): include SQLite runtime dependency in the published CLI package
- fix(api): keep the bookmarks endpoint stable when SQLite storage is unavailable

## [0.4.0] - 2026-04-24

- feat(bookmarks): add SQLite-backed session bookmarking with API routes and Web UI controls
- feat(web): add file change tracking to the session detail table of contents
- feat(web): support delete and move operations in the Codex patch viewer
- feat(web): add keyboard navigation and a shortcuts panel
- feat(web): add token and model analytics to the dashboard, including Claude cache token metrics
- feat(www): add a product tour section with marquee screenshots and an expandable lightbox
- feat(ci): normalize line endings to LF in CI

## [0.3.0] - 2026-04-21

- feat(core): migrate session cache from JSON files to a unified SQLite database
- feat(web): add full-text session search powered by SQLite FTS, with highlighted matches in the UI
- feat(cli): keep the live refresh pipeline and search index in sync as sessions change
- docs: add SQLite storage documentation covering schema, indexing, and data flow
- feat(web): improve code formatting consistency across session detail rendering
- docs: clarify that time filters use session activity time instead of creation time

## [0.2.0] - 2026-04-20

- feat(cli): add live session refresh with filesystem watchers and server-sent events
- feat(web): add a dashboard with activity charts, agent distribution, recent activity, and breadcrumb navigation
- feat(web): keep dashboard and session lists aligned with CLI time filters such as `--days`, `--from`, and `--to`
- feat(core): improve Codex parsing and cache refresh with recent-session revalidation
- feat(cli): keep full history in the server store while preserving windowed JSON output semantics
- fix(api): use session activity time for dashboard windowing
- chore: bump packages to `0.2.0`, update pnpm to `10.33.0`, and fix OS-independent test paths

## [0.1.5] - 2026-04-16

- fix(cli): read version dynamically from `package.json` instead of hardcoded value
- fix(web): rebuild web dist to resolve stale version showing `v0.1.3` in the UI

## [0.1.4] - 2026-04-16

- fix(core): initialize agent state when using cached scan results

## [0.1.3] - 2026-04-16

- fix(agents): filter out empty Cursor sessions (composers with no actual messages)
- feat(agents): add token usage tracking for Claude Code, Codex, and Kimi
- fix(agents): improve timestamp fallback for Codex and Kimi
- feat(web): enhance CLI output preview with styled agent status
- feat(web): inject app version from package.json at build time

## [0.1.1] - 2026-04-15

- Fix web UI returning 404 (web dist was resolved from the wrong path)
- Rename package from `agent-lens` to `codesesh`

## [0.1.0] - 2025-04-15

- Discover and aggregate sessions from Claude Code, Cursor, Kimi, Codex, and OpenCode
- Auto-detect local agent data directories with zero configuration
- Web UI for browsing all sessions with filtering by agent, directory, and date
- Full session replay with messages, tool calls, token usage, and cost
- Scan cache for instant subsequent startups
