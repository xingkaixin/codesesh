import { localeConfig, locales, siteUrl, type Locale } from "./landing";

export interface ChangelogHighlight {
  title: string;
  description: string;
}

export interface ChangelogRelease {
  version: string;
  date: string;
  title: string;
  summary: string;
  direction: string;
  highlights: ChangelogHighlight[];
}

interface ChangelogCopy {
  meta: {
    title: string;
    description: string;
  };
  navigation: string;
  hero: {
    title: string;
    body: string;
  };
  latest: {
    label: string;
    title: string;
    link: string;
  };
  release: {
    historyLabel: string;
    changed: string;
    direction: string;
    details: string;
  };
  page: {
    eyebrow: string;
    home: string;
    breadcrumb: string;
    latestVersion: string;
    included: string;
    since: string;
    allReleases: string;
    jump: string;
    index: string;
    latestBadge: string;
    expand: string;
    collapse: string;
    items: string;
    itemsOne: string;
  };
  releases: ChangelogRelease[];
}

export const changelogRoutes = {
  en: "/changelog/",
  zh: "/zh/changelog/",
  ja: "/ja/changelog/",
} satisfies Record<Locale, string>;

export const changelogCopy = {
  en: {
    meta: {
      title: "CodeSesh Changelog | Product Updates and Direction",
      description:
        "Read the CodeSesh changelog to see what changed, why each release matters, and how the local AI coding history viewer is becoming faster and safer.",
    },
    navigation: "Changelog",
    hero: {
      title: "What changed, and where CodeSesh is going",
      body: "The CodeSesh product changelog explains user-visible improvements in plain language. Each release covers what changed, why it matters for local AI coding history, and the product direction behind the work.",
    },
    latest: {
      label: "Latest update",
      title: "Follow the product, not the commit log.",
      link: "Read the product changelog",
    },
    release: {
      historyLabel: "Release history",
      changed: "What changed",
      direction: "Product direction",
      details: "Technical release details",
    },
    page: {
      eyebrow: "Product progress and direction",
      home: "Home",
      breadcrumb: "Breadcrumb",
      latestVersion: "Latest version",
      included: "Releases covered",
      since: "Since v{version} ({date})",
      allReleases: "View all releases on GitHub",
      jump: "Jump to a version",
      index: "Version index",
      latestBadge: "Latest",
      expand: "Show this release",
      collapse: "Hide",
      items: "{count} items",
      itemsOne: "{count} item",
    },
    releases: [
      {
        version: "1.6.5",
        date: "2027-01-02",
        title: "Dim multi-channel session support and rich tool replay",
        summary:
          "CodeSesh 1.6.5 adds read-only support for Dim (dimcode) across stable, alpha, and nightly SQLite stores with dedicated Web UI tool rendering and subagent trees, bringing supported coding agents to 22.",
        direction:
          "Keep local coding history unified as new agents and release channels emerge, with faithful read-only parsing, accurate token accounting, and clear tool replay.",
        highlights: [
          {
            title: "Multi-channel Dim SQLite discovery and accurate usage (22 agents)",
            description:
              "Automatically discovers Rust channel SQLite databases under ~/.dimcode, ~/.dimcode-alpha, and ~/.dimcode-nightly (or a custom DIMCODE_HOME), decodes both event and streamed timeline records across schema versions, splits reasoning tokens from output to prevent double-counting, and links subagent session trees.",
          },
          {
            title: "Dedicated Dim tool visualization in the Web console",
            description:
              "Adds the Dim agent icon and tailored renderers for shell execution metadata, syntax-highlighted reads and structured file diffs, grep/glob searches, interactive ask_user answers, JavaScript runs, subagent handoffs, and browser or web tools.",
          },
        ],
      },
      {
        version: "1.6.4",
        date: "2027-01-02",
        title: "Fix writer crash when indexing multilingual text containing data: prefixes",
        summary:
          "CodeSesh 1.6.4 fixes a UTF-8 boundary crash introduced in 1.6.3 during search text preparation that could stop the SQLite writer thread and leave Hub write endpoints and remote Workers returning HTTP 503 when indexing messages containing data: near CJK or other multi-byte characters.",
        direction:
          "Keep local indexing and multi-machine Hub/Worker syncing resilient across every language and transcript shape without unexpected writer interruptions.",
        highlights: [
          {
            title: "Safe UTF-8 scanning for inline base64 scrubbing",
            description:
              "Blob scrubbing during search indexing now scans raw byte windows for ;base64, headers instead of slicing UTF-8 strings at fixed byte offsets, eliminating panics when data: appears near Chinese, Japanese, punctuation, or emoji characters.",
          },
          {
            title: "Uninterrupted local indexing and Hub/Worker syncing",
            description:
              "Preventing the writer thread crash keeps local refreshes and remote Worker handshakes online continuously, backed by regression tests covering every byte alignment around multi-byte UTF-8 boundaries.",
          },
        ],
      },
      {
        version: "1.6.3",
        date: "2027-01-02",
        title:
          "Faster end-to-end history, leaner caches, and deeper Claude Code, Droid, Kimi-Code, and Pi support",
        summary:
          "CodeSesh 1.6.3 speeds up background scanning, web browsing, local search, CLI/MCP cold starts, usage reports, and Worker-to-Hub sync, strips oversized inline base64 images with a one-time resumable cache cleanup to reclaim disk space, and expands discovery and cost accuracy across Claude Code, Factory Droid, Kimi-Code, Pi, and DSH.",
        direction:
          "Keep local coding history fast, compact on disk, and dependable as archives grow, while staying faithful to each agent's evolving storage layout and usage semantics.",
        highlights: [
          {
            title: "Faster scanning, search, CLI cold starts, and Worker sync",
            description:
              "Eliminated multi-page backfill re-parse loops and redundant SQLite scans across Cursor, OpenCode, DeepChat, Antigravity, Pi, and Grok. Upgraded SQLite indexes, streaming pricing cache loads, read-only CLI/MCP fast paths, scoped usage queries, streaming Zstd HTTP responses, resilient SSE streams, and adaptive Worker upload packing make both single-machine and multi-machine workflows noticeably snappier.",
          },
          {
            title: "Smoother long-session browsing and bounded browser memory",
            description:
              "In-session find, code highlighting, tool expansion, long-transcript scrolling, timeline minimap drawing, and live updates now avoid redundant recalculation and layout thrashing. Incremental session appends, lazy-loaded audio, unblocked direct-link startup, and a memory budget for inactive cached transcripts keep long sessions responsive without growing tab memory unchecked.",
          },
          {
            title: "Compact caches with inline image stripping and one-time cleanup",
            description:
              "New captures and Hub uploads strip bulky inline base64 image payloads while preserving image metadata and remote or file links. Existing SQLite caches automatically run a one-time, resumable cleanup and compaction on upgrade to reclaim space from historical inline images and legacy metadata without losing sessions.",
          },
          {
            title: "Richer Claude Code, Factory Droid, Kimi-Code, Pi, and DSH fidelity",
            description:
              "Claude Code now discovers multiple config roots, XDG directories, and macOS Desktop sessions while pricing ephemeral cache tiers and advisor turns accurately; Factory Droid scans ~/.factory/projects alongside ~/.factory/sessions and reads turn-figure usage fallbacks; Kimi-Code tracks subagents, forkedFrom lineage, and injected prompts; Pi honors provider cost provenance; and DSH prioritizes parentSessionId and plain logs.",
          },
        ],
      },
      {
        version: "1.6.2",
        date: "2026-12-30",
        title: "Clearer Worker pairing, Solid 2 web console, cleaner alerts, and expanded guides",
        summary:
          "CodeSesh 1.6.2 streamlines multi-machine Hub/Worker pairing with topology guides, masked refreshable tokens, stale-token cleanup, and empty revoked node removal, migrates the local Web UI to Solid 2 for leaner client delivery, stops false missing-source alerts for transient empty sources, and expands the product site with four new agent guides and faster mobile hero loading.",
        direction:
          "Keep multi-machine collection predictable and safe to maintain while making the local console lighter to run and the documentation easier to act on across every supported agent.",
        highlights: [
          {
            title: "Redesigned Worker pairing with safer token handling",
            description:
              "Segmented connection and run-mode tabs, inline topology diagrams for local, LAN/Tailscale private networks, and public HTTPS, and unrestricted Hub address editing make setup clearer at a glance. One-time pairing tokens stay masked by default with inline reveal, copy, and refresh actions that revoke the previous unused token, while leftover pairing files are cleared automatically to prevent duplicate nodes.",
          },
          {
            title: "Remove revoked empty nodes and stop false missing-source alerts",
            description:
              "Revoked remote nodes with no archived history are now grouped separately and can be removed cleanly without putting active nodes or saved sessions at risk. Local and Worker scans also stop raising missing-source warnings when transient empty files disappear, while keeping immediate alerts when real collected history goes missing.",
          },
          {
            title: "Web console migrated to Solid 2",
            description:
              "The local Web UI now runs on Solid 2 instead of React, dropping React runtime dependencies, keeping session detail views steady during paginated loading, and preserving accessible keyboard focus and scroll anchoring across long transcripts.",
          },
          {
            title: "Four new agent guides, localized share cards, and faster mobile pages",
            description:
              "Added English, Chinese, and Japanese guides for Antigravity, Pi, Factory Droid, and Kimi CLI, deepened the OpenCode, Codex, and usage-cost guides, skipped heavy desktop hero effects on small screens so mobile pages paint faster, and added localized social preview images with permanent 301 trailing-slash redirects.",
          },
        ],
      },
      {
        version: "1.6.1",
        date: "2026-12-26",
        title: "Pi Roam support, end-to-end scale speedups, and calmer navigation",
        summary:
          "CodeSesh 1.6.1 adds read-only Pi Roam support with widget visualization (bringing the total to 21 supported agents), accelerates search, CLI/MCP refreshes, background watching, Worker-to-Hub sync, and long-session Web UI interactions, adds subtle number transitions, overlay scrollbars with search markers, and paper/clip audio cues, and publishes lighter product pages with new Claude Code replay and cost guides.",
        direction:
          "Keep CodeSesh responsive as local coding archives grow to thousands of sessions and gigabytes of agent databases, while expanding read-only support and making long transcripts easier to scan.",
        highlights: [
          {
            title: "Pi Roam session support and widget replay (21 agents)",
            description:
              "Discover multi-instance Pi Roam SQLite histories read-only across macOS, Linux, and Windows, link subagent conversations without double-counting forked prefixes, recover widget HTML and display names, and inspect widget events and state changes directly inside session replay.",
          },
          {
            title: "Faster search, incremental CLI/MCP scans, and Zstd Hub sync",
            description:
              "Upgraded SQLite indexes and query plans speed up file search, multi-term queries, and paginated CLI reads; CLI and MCP refreshes reuse existing fingerprints to re-parse only changed sources; background watchers start faster and release memory after updates; and Workers batch and Zstd-compress uploads to Hub while recovering cleanly from mid-transfer disconnects.",
          },
          {
            title: "Snappier long sessions, overlay scrollbars, and subtle motion",
            description:
              "Targeted deep-link loading, scoped project queries, cached ETags, and deferred in-session find keep large transcripts responsive without SSE reconnect storms or scroll jumps. KPI numbers animate with restraint, custom overlay scrollbars mark search hits along the track, and receipts and bookmarks use tailored paper and clip sounds.",
          },
          {
            title: "Lighter product site and new Claude Code guides",
            description:
              "Compressed preview images, external stylesheets, and a shared icon sprite trim page weight across the site, alongside new English, Chinese, and Japanese guides for Claude Code session replay and token cost tracking.",
          },
        ],
      },
      {
        version: "1.6.0",
        date: "2026-12-21",
        title: "Terminal usage reports, sharper agent replay, faster queries, and WCAG 2.2 polish",
        summary:
          "CodeSesh 1.6.0 adds a read-only codesesh usage CLI command for terminal token and cost tables, improves transcript fidelity across seven coding agents, speeds up search, scanning, model breakdowns, and Hub delta sync, adds memory and quota bounds against oversized archives or uploads, and refines the Web UI with calmer layouts, optional tactile audio, and stronger WCAG 2.2 accessibility.",
        direction:
          "Keep local coding history accurate across every supported agent, fast as archives grow, safe against malformed inputs, and comfortable to navigate from both the terminal and the browser.",
        highlights: [
          {
            title: "Daily, weekly, monthly, and session usage from the terminal",
            description:
              "Run codesesh usage directly from your shell to print formatted token and cost tables or machine-readable JSON with optional per-model breakdowns, timezone selection, and agent or project filters that match the Web Dashboard without starting the server.",
          },
          {
            title: "More complete transcripts across seven coding agents",
            description:
              "Codex reconciles async tools, background PTYs, and multi-agent messages; Antigravity captures planner reasoning and error notices; Grok links subagents and fixes rewind stats; Pi handles context edits, reasoning, images, and codemode; OpenCode V2 reads session parts; DeepChat resolves cached images and subagents; and T3 prompt wrappers and synthetic zero-token records are cleaned up.",
          },
          {
            title: "Faster search, scanning, model drill-downs, and safer sync",
            description:
              "Full-text, CJK, and model-filtered queries avoid redundant scans, Codex and Claude Code parse and scan in parallel, Hub commits deltas incrementally without re-reading unchanged history, and bounded Zstd decompression plus Hub upload quotas protect local memory and disk.",
          },
          {
            title: "Cleaner panels, tactile feedback, and WCAG 2.2 accessibility",
            description:
              "Pricing, Nodes, Search, and Session panels cut visual clutter alongside flip-aware menus, tactile illustrations, and toggleable Web Audio feedback. Light-mode contrast meets WCAG AA, focus rings stay consistent, mobile dock trays trap focus properly, and single-key shortcuts can be toggled in preferences.",
          },
        ],
      },
      {
        version: "1.5.5",
        date: "2026-12-11",
        title: "CLI queries, local MCP server, instant command palette, and sharper workspaces",
        summary:
          "CodeSesh 1.5.5 brings local AI coding history directly to your terminal and coding agents with read-only search/show commands and a stdio MCP server, upgrades Cmd/Ctrl+K into a floating instant command palette with live preview, enriches the Dashboard with recent sessions and work types, compacts session headers while refining text overflow, and bounds SQLite WAL disk growth.",
        direction:
          "Make past coding sessions effortlessly reachable wherever you work—inside the browser, from the terminal, or directly inside your AI coding agent—while staying strictly read-only and light on local resources.",
        highlights: [
          {
            title: "Read-only CLI queries and local stdio MCP server",
            description:
              "Run codesesh search and codesesh show right from your shell, or connect AI coding agents via codesesh mcp to search sessions, read transcripts, list projects, and inspect file history without modifying any original agent files.",
          },
          {
            title: "Floating instant command palette with live preview",
            description:
              "Press Cmd/Ctrl+K anywhere in the Web UI to search live without leaving your current page. Empty queries surface recent sessions, bookmarks, and quick navigation, desktop screens show a live preview pane, and Shift+Enter escalates to full-page search.",
          },
          {
            title: "Richer Dashboard, compact session headers, and cleaner overflow",
            description:
              "The Dashboard now shows recent sessions and a clickable work-types breakdown alongside a standalone Pricing button. Session details merge stats and Markdown export into a slim top ribbon, while long paths, model names, breadcrumbs, and chip strips truncate cleanly with tooltips only when clipped.",
          },
          {
            title: "Bounded WAL disk usage, quieter Git probing, and JSON service status",
            description:
              "SQLite caches cap WAL retention to 8 MiB after checkpoints, project scanning skips unnecessary Git subprocesses, and codesesh hub/worker status --json returns reliable machine-readable output for scripts and automation.",
          },
        ],
      },
      {
        version: "1.5.4",
        date: "2026-12-04",
        title: "Mobile PWA experience, Tailscale multi-host access, and faster, steadier pages",
        summary:
          "CodeSesh 1.5.4 brings a mobile-first web experience with floating bottom navigation and an installable PWA shell, adds multi-host binding, Tailscale remote access support, and an opt-in --no-auth mode for private networks, makes dashboard, project, search, and session loads significantly lighter and faster, and eliminates visual layout shifts across the web console and product site.",
        direction:
          "Make local AI coding history comfortable to browse from both desktop and phone over your own network, while keeping every view fast to open and visually steady.",
        highlights: [
          {
            title: "Mobile Web UI with floating dock and PWA shell",
            description:
              "Phones get a frosted floating bottom dock for Search, Dashboard, Projects, and Bookmarks that folds into a compact pill as you scroll, a dedicated session dock for navigation, filters, files, and in-place find, reliable scroll restoration, and an installable PWA shell with dynamic light/dark theme colors.",
          },
          {
            title: "Multi-host binding, Tailscale support, and --no-auth",
            description:
              "Bind one CodeSesh instance to multiple loopback, LAN, and Tailscale MagicDNS addresses via comma-separated --host values, let Workers connect over Tailscale's 100.64.0.0/10 range, and optionally disable browser token checks with --no-auth on trusted private networks or behind authenticating reverse proxies.",
          },
          {
            title: "Lower backend latency, smaller bundles, and fewer wire bytes",
            description:
              "Compact cost-fact aggregation, indexed snapshot lookups, pre-read ETag 304 responses, deferred session-list loading, lighter popovers, and post-load SSE reconciliation cut server work and transfer size across the dashboard, project list, search, and session replay.",
          },
          {
            title: "Layout-shift fixes across the console and site",
            description:
              "Stable scrollbars, matched loading skeletons, fallback font metrics, fixed-width action buttons, out-of-flow notices, EXIF-aware inline image sizing, and chart headroom fixes keep pages from jumping as content loads.",
          },
        ],
      },
      {
        version: "1.5.3",
        date: "2026-11-29",
        title: "Quieter background watching, faster incremental scans, and new agent guides",
        summary:
          "CodeSesh 1.5.3 cuts idle watcher work and repeated rescans across macOS, SQLite-backed agents, and large transcript folders by indexing active watch sets, storing source fingerprints incrementally in SQLite, reading local Git remotes directly, and keeping more active session checkpoints in memory. The product site also adds Cursor, OpenCode, and Gemini CLI session history guides.",
        direction:
          "Keep local AI coding history discovery quiet in the background and fast on warm restarts, even as transcripts and SQLite conversation databases grow into the thousands.",
        highlights: [
          {
            title: "Lower idle CPU in macOS file watching",
            description:
              "Watchers now cache watch roots and separate active files from cold SQLite histories instead of scanning every known path every two seconds. Cold SQLite sweeps run on a slower cadence while newly active Antigravity databases are promoted immediately for responsive live updates.",
          },
          {
            title: "Incremental fingerprints and fewer redundant rescans",
            description:
              "Per-file and per-session fingerprints move into dedicated SQLite tables with incremental updates, Unix file stamps survive reboots and metadata-only changes, unchanged SQLite sources are skipped on warm restarts, and Claude Code and Codex keep more active transcript checkpoints in memory.",
          },
          {
            title: "Direct local Git lookup and new agent history guides",
            description:
              "Project identity resolution reads standard local Git config files directly without spawning git subprocesses, while Antigravity live refreshes diff summary changes into targeted session reads. The product site adds English, Chinese, and Japanese guides for Cursor, OpenCode, and Gemini CLI.",
          },
        ],
      },
      {
        version: "1.5.2",
        date: "2026-11-27",
        title: "Clearer Antigravity tool replay and quieter profile watching",
        summary:
          "CodeSesh 1.5.2 shows real execution statuses and structured inputs and outputs for Antigravity built-in and MCP tools, links subagent child sessions, and stops background watchers from reacting to unrelated Antigravity scratch and log files. The product site also gets a redesigned landing hero and footer.",
        direction:
          "Make every supported agent's session replay readable without guesswork while keeping background discovery quiet even when agents write heavily to disk.",
        highlights: [
          {
            title: "Accurate Antigravity tool statuses and structured cards",
            description:
              "Antigravity sessions now map running, completed, and failed tool statuses instead of leaving them unknown, render structured inputs and outputs for built-in and MCP tools, unwrap response timestamps, and separate requested edits from confirmed results when a write fails.",
          },
          {
            title: "Subagent links and complete file activity",
            description:
              "Subagents launched through invoke_subagent link cleanly from their parent Antigravity session, file edits and reads appear in file activity summaries, and fully parsed sessions no longer show a partial-import banner.",
          },
          {
            title: "Lower background watcher churn on Antigravity profiles",
            description:
              "Workers and standalone watchers now monitor only each profile's conversation databases and history files instead of recursively watching high-churn brain and log directories, avoiding unnecessary rescans.",
          },
        ],
      },
      {
        version: "1.5.1",
        date: "2026-11-24",
        title: "Faster page loads, smaller cache, and lighter background sync",
        summary:
          "CodeSesh 1.5.1 makes local AI coding history noticeably faster to open, search, and browse on large caches, compresses stored message text to save disk space, and cuts Worker-to-Hub sync traffic and service log noise. It also restores accurate message counts for Kimi sessions and adds dedicated Claude Code and Codex session history guides.",
        direction:
          "Keep local AI coding history fast, compact, and quiet in the background so CodeSesh stays effortless to open even after months of sessions across multiple machines.",
        highlights: [
          {
            title: "Faster search, analytics, and page loads",
            description:
              "Indexed message lookups and scoped cost queries speed up search, file activity, Dashboard, and project views on large histories. Precompressed Web assets, zstd API compression, inline config bootstrap, and lazy-loaded language packs reduce cold-load and reload transfer size.",
          },
          {
            title: "Smaller cache footprint on disk",
            description:
              "Stored message text is compressed with zstd in resumable background batches without rebuilding tables, while a partial index lets unmatched-pricing checks skip scanning full session metadata.",
          },
          {
            title: "Lighter Worker sync and quieter service logs",
            description:
              "Small Worker session updates now travel inline in a single commit request while staying compatible with older Workers. Routine fast Worker heartbeats move to debug logs, repeated scan errors are throttled, and managed service logs rotate automatically above 5 MiB.",
          },
          {
            title: "Accurate Kimi message counts and new history guides",
            description:
              "Cached Kimi sessions reparse on refresh so their message counts reflect actual parsed messages instead of zero. The site also adds dedicated guides for finding and reusing Claude Code and Codex session history.",
          },
        ],
      },
      {
        version: "1.5.0",
        date: "2026-11-20",
        title: "Find inside a session and return to your search",
        summary:
          "CodeSesh 1.5.0 lets you search within one AI coding session, move between parent and child sessions, and come back to the same global search results with the browser's Back button. Code identifiers are easier to find, sessions export as Markdown files, and long sessions, large histories, and always-on Hub and Worker setups do less repeated work.",
        direction:
          "Make it faster to go from a vague memory to the exact message, and keep the local history responsive as it grows across projects and machines.",
        highlights: [
          {
            title: "Find within a session",
            description:
              "Press f to search the open session, including collapsed tool output, reasoning, plans, and messages that have not loaded yet. Step through matches with Enter; matched cards open automatically. Child sessions link back to their parent, and parents list every child.",
          },
          {
            title: "Keep search results and find code by name",
            description:
              "Search terms and filters stay in the URL, so Back returns to your results after opening a session. Matches are highlighted in code and tool output, and a search for auth also finds useAuth and auth_token.",
          },
          {
            title: "Reuse sessions as Markdown",
            description:
              "Copy a single message or download a whole session as a .md file. Code blocks show their language and a copy button, and explicit web links open in a new tab while remote images stay blocked.",
          },
          {
            title: "Sort projects and drill into charts",
            description:
              "Sort all projects by recent activity, session count, or cost. Click a day, agent, or model on the Dashboard to narrow the view, and update model prices from the pricing drawer whenever you need to.",
          },
        ],
      },
      {
        version: "1.4.7",
        date: "2026-11-17",
        title: "Price custom models and find Antigravity Desktop history",
        summary:
          "CodeSesh 1.4.7 lets you set prices for model aliases and unlisted models, brings Antigravity Desktop into local AI coding history search, and preserves project context when a worktree disappears. Pricing rules stay available while unmatched usage is counted in the background.",
        direction:
          "Make cost estimates usable across model catalogs and custom gateways, while keeping session history connected to its recorded project and time.",
        highlights: [
          {
            title: "Set prices for the models you use",
            description:
              "Map a model alias to a catalog model or enter your own token rates, including zero rates for free models. Recalculate saved estimates in standalone or Hub mode without rescanning source history, and keep your rules when clearing the cache.",
          },
          {
            title: "Manage pricing without waiting for counts",
            description:
              "Saved rules load independently of unmatched-model statistics. Background counts show whether they are pending, updating, failed, or confirmed, and large-history queries avoid repeated metadata processing.",
          },
          {
            title: "Search Antigravity Desktop conversations",
            description:
              "Discover the new SQLite conversation format alongside your other Agents, with Desktop and CLI history kept separate. Browse recorded tools, usage, and child sessions; legacy .pb history remains unsupported.",
          },
          {
            title: "Keep project and date context",
            description:
              "Codex and Grok sessions can recover project identity from recorded Git remotes after a directory disappears. T3 Antigravity sessions stay in their project, and messages, session updates, thread turns, and receipts show full local dates and times.",
          },
        ],
      },
      {
        version: "1.4.6",
        date: "2026-11-14",
        title: "More complete tool results and task history",
        summary:
          "CodeSesh 1.4.6 preserves more recorded tool output, errors, and delegated task context in session replay. It also collects T3 Code's isolated Antigravity history and restores recorded Pi fork and clone relationships.",
        direction:
          "Make local AI coding history useful for checking what happened: keep requests, recorded results, and task relationships visible, and leave missing evidence unknown.",
        highlights: [
          {
            title: "Read the captured output and errors",
            description:
              "Tool cards retain source-code escapes, file content, edit failures, read ranges, exit codes, and truncation details across affected Agents. You can distinguish requested changes from recorded results without losing the original input.",
          },
          {
            title: "Follow delegated work with its context",
            description:
              "More task cards show full requests and replies, recorded answers, and todo states. DeepChat child-task results are easier to read, OpenCode task links lead to their child sessions, and Grok background launch receipts stay separate from task outcomes.",
          },
          {
            title: "Find Antigravity history created through T3 Code",
            description:
              "Isolated Antigravity ACP profiles join CLI history in the same Agent entry. Sessions use recorded workspace context to select their project, and replay keeps confirmed tool text, explicit errors, and child-agent names.",
          },
          {
            title: "Keep Pi results and session lineage",
            description:
              "Pi cards preserve written content, Agent replies, and execution details. Recorded fork and clone relationships connect sessions and refresh when parent records change, without presenting a fork as a delegated task.",
          },
        ],
      },
      {
        version: "1.4.5",
        date: "2026-11-11",
        title: "Clearer tool outcomes and session navigation",
        summary:
          "CodeSesh 1.4.5 shows tool outcomes and pending plan approvals more accurately, keeps loaded sessions readable when a refresh fails, and makes search and sub-sessions easier to navigate.",
        direction:
          "Keep local AI coding history faithful to what the Agent recorded, and keep it readable while collection and live updates continue.",
        highlights: [
          {
            title: "Tool and plan states backed by the source",
            description:
              "Empty tool results now complete their calls, Kimi failures are recognized, and older unfinished calls become unknown. Plans without a recorded approval decision stay pending, and Codex plans remain in the turn that proposed them.",
          },
          {
            title: "Keep reading through a failed refresh",
            description:
              "A background refresh failure no longer removes the session you already opened. Loading all messages stops if a page fails, and a complete session list no longer appears incomplete during a refresh.",
          },
          {
            title: "Easier search and sub-session navigation",
            description:
              "Leave search with a clickable Esc button, and see sub-session counts and indent guides directly in the session tree. Session menu controls keep their styling in every language.",
          },
          {
            title: "More accurate multi-machine collection status",
            description:
              "Workers show when they are connecting or recovering, history still being collected stays incomplete, and dispatched rescans can be cancelled when a Worker stops responding.",
          },
        ],
      },
      {
        version: "1.4.4",
        date: "2026-11-03",
        title: "Faster catch-up after reconnecting",
        summary:
          "CodeSesh 1.4.4 brings the Web UI back in sync sooner after the live connection drops, keeps session refreshes out of session-open logs, and makes the product site download less font data.",
        direction:
          "Keep browsing local AI coding history responsive while sessions change in the background, and keep the logs used to measure that responsiveness accurate.",
        highlights: [
          {
            title: "Quicker sync after a reconnect",
            description:
              "When the live connection comes back, CodeSesh refreshes sessions and the rest of the page at the same time and skips duplicate requests, so the synchronizing notice clears sooner.",
          },
          {
            title: "Accurate session-open logs",
            description:
              "Updates to an open session are logged as refreshes, so open counts and open times reflect only the sessions you actually open.",
          },
          {
            title: "Lighter product pages",
            description:
              "The product site loads only the font characters its pages use, cutting font data per page by about 44%.",
          },
        ],
      },
      {
        version: "1.4.3",
        date: "2026-10-25",
        title: "Pi history keeps syncing, with a quieter interface",
        summary:
          "CodeSesh 1.4.3 keeps collecting Pi and oh-my-pi sessions when the pi-subagents extension writes delegate transcripts, and removes labels and descriptions that repeated what the page already shows.",
        direction:
          "Keep AI coding history collection working as Agents add new files of their own, and let the layout explain the page so your sessions get the attention.",
        highlights: [
          {
            title: "Pi collection no longer stalls on subagent files",
            description:
              "Delegate transcripts from the pi-subagents extension no longer make every refresh fail, so new Pi and oh-my-pi sessions keep appearing as you work.",
          },
          {
            title: "Less repeated text",
            description:
              "The Overview, project, session, and search pages drop captions that restated titles or the page bar. Counts and limits appear only when they tell you something, and messages with no cost no longer show a stray 0.",
          },
        ],
      },
      {
        version: "1.4.2",
        date: "2026-10-21",
        title: "Safer connections and no leftover temporary databases",
        summary:
          "CodeSesh 1.4.2 stops trusting compromised eMudhra certificates during pricing refreshes and multi-machine sync, and removes the temporary database that codesesh --no-cache creates when the run ends.",
        direction:
          "Protect the connections and local files that carry your AI coding history, and leave nothing behind that a run no longer needs.",
        highlights: [
          {
            title: "Reject compromised certificates",
            description:
              "Pricing refreshes and Worker-to-Hub sync over HTTPS no longer accept certificates from eight eMudhra intermediate CAs whose private keys were disclosed. Earlier versions remain affected until you upgrade.",
          },
          {
            title: "Clean up after --no-cache runs",
            description:
              "Runs with --no-cache delete their temporary database when they exit, including after startup errors or a cancelled start, so repeated runs no longer accumulate large files in the temporary directory.",
          },
        ],
      },
      {
        version: "1.4.1",
        date: "2026-10-17",
        title: "Faster Chinese search and less work while idle",
        summary:
          "CodeSesh 1.4.1 makes Chinese session search faster on large local AI coding histories, reduces background scanning and retained memory, and keeps live updates from piling up during slow requests.",
        direction:
          "Keep the cost of collecting and browsing history proportional to actual changes, while preserving search accuracy and recorded context.",
        highlights: [
          {
            title: "Find Chinese history with fewer reads",
            description:
              "Chinese searches confirm matching text only for the sessions needed to fill the results, preserving exact matches and ordering while avoiding unnecessary reads across large histories.",
          },
          {
            title: "Do less work in the background",
            description:
              "Workers scan sources after changes instead of polling every Agent. Pricing refreshes skip work already completed and avoid rewriting unchanged costs, reducing unnecessary work during Hub sync.",
          },
          {
            title: "Retain less data after activity stops",
            description:
              "Idle parser state, expired page snapshots, and outdated statistics caches are released. Slow live updates are merged, and failed detail refreshes no longer let inactive session caches keep growing.",
          },
          {
            title: "Keep DeepChat references in replay",
            description:
              "Messages that reference another DeepChat session now include its saved title and session ID as text, so replay preserves that context alongside the original message.",
          },
        ],
      },
      {
        version: "1.4.0",
        date: "2026-10-15",
        title: "A clearer view of usage, projects, and session history",
        summary:
          "CodeSesh 1.4.0 refreshes local AI coding history browsing with a token-focused Dashboard, wide-screen search previews, and more consistent project and session pages.",
        direction:
          "Make usage and recorded activity easier to inspect, with consistent navigation and clear distinctions between recorded data and estimated value.",
        highlights: [
          {
            title: "Understand your usage at a glance",
            description:
              "Compare tokens, API value, and sessions with the previous period. Inspect daily token composition, model and Agent shares, and active hours, with estimates labeled clearly.",
          },
          {
            title: "Find and browse the right session",
            description:
              "Preview search results on wide screens as you move through them with the keyboard. Browse project sessions by day, see child sessions in context, and open tools in place during replay.",
          },
          {
            title: "Learn and navigate with less friction",
            description:
              "Search, projects, bookmarks, and preferences share one sidebar. The redesigned product site adds interactive previews, clearer guides, copyable commands, and a browsable release timeline.",
          },
        ],
      },
      {
        version: "1.3.4",
        date: "2026-10-13",
        title: "More Agents in one history, with clearer usage and costs",
        summary:
          "CodeSesh 1.3.4 brings Qoder, Qoder CN, Gemini CLI, Factory Droid, and oh-my-pi into local AI coding history search. It also fills gaps in session replay and usage, and makes cost estimates reflect more of the recorded request details.",
        direction:
          "Bring history from more coding tools into one place, while keeping recorded activity, estimated costs, and the limits of each source clear.",
        highlights: [
          {
            title: "Search history from 19 Agents",
            description:
              "Find and replay Qoder, Qoder CN, Gemini CLI, Droid, and oh-my-pi sessions alongside your existing history, including tools and subagents. Droid usage is recorded per session; oh-my-pi currently supports the default profile.",
          },
          {
            title: "See more of what happened",
            description:
              "Claude Code workflow subagents and renamed sessions appear correctly. Codex timelines include built-in web search, tool search, and image-generation calls, while OpenCode history stays available during V2 migration.",
          },
          {
            title: "Understand usage and estimated cost",
            description:
              "Antigravity CLI usage and Kimi-Cli subagent usage are included, and identifiable replayed Codex fork usage is no longer counted twice. Estimates account for supported long-context and service tiers, one-hour cache writes, and corrected model prices.",
          },
          {
            title: "Keep history collection reliable",
            description:
              "Damaged text lines no longer fail an entire JSONL source. Idle transcripts stop retaining parser state, and temporary git timeouts no longer trigger unnecessary project-wide rereads. The first refresh after upgrading reparses cached history and may take longer.",
          },
        ],
      },
      {
        version: "1.3.3",
        date: "2026-10-11",
        title: "More reliable sync and more accurate session history",
        summary:
          "CodeSesh 1.3.3 fixes uploads that could block Worker sync, fills gaps in Agent replies and token usage, and aligns Dashboard dates with your requested time zone.",
        direction:
          "Local AI coding history should preserve what happened and what it cost, while making interruptions in multi-machine collection visible and recoverable.",
        highlights: [
          {
            title: "Keep Worker sync moving",
            description:
              "Uploads with nullable fields no longer get stuck on repeated checksum failures. Sessions whose incremental updates cannot be restored are shown as missing until a full copy arrives. Upgrade the Hub before its Workers.",
          },
          {
            title: "Read replies, failures, and usage accurately",
            description:
              "Kimi text replies and usage, OpenCode V1 cache and reasoning tokens, and Claude Code tool failures are read correctly. Codex reasoning tokens are no longer counted twice.",
          },
          {
            title: "Find and inspect the right history",
            description:
              "Search repairs a missing index and preserves parent session references. Agent links work without recent sessions, and deeply nested tool data can be expanded.",
          },
          {
            title: "Keep daily statistics in your time zone",
            description:
              "Dashboard daily totals, sparklines, and comparison periods follow the requested time zone, including when the server runs elsewhere.",
          },
        ],
      },
      {
        version: "1.3.2",
        date: "2026-10-10",
        title: "Fewer repeated scans and clearer Worker diagnostics",
        summary:
          "CodeSesh 1.3.2 avoids re-reading unchanged AI coding sessions when an Agent writes unrelated database data. Worker logs now show when collection pauses, recovers, or fails, making multi-machine sync easier to troubleshoot.",
        direction:
          "Collect local AI coding history with work proportional to actual session changes, and make interruptions traceable.",
        highlights: [
          {
            title: "Skip unchanged database sessions",
            description:
              "Unrelated database writes in DeepChat, Cherry Studio, MiniMax Code, OpenCode, and ZCode no longer cause every session to be parsed again. Changes to OpenCode and ZCode child sessions still update their parent history.",
          },
          {
            title: "Trace Worker interruptions",
            description:
              "Timestamped structured logs record connections, pauses, recovery, and request or scan failures, with Hub error codes to help identify what happened.",
          },
        ],
      },
      {
        version: "1.3.1",
        date: "2026-10-09",
        title: "A smaller cache and lighter live updates",
        summary:
          "CodeSesh 1.3.1 shrinks the local session cache and cuts the work behind live updates, Dashboard statistics, and Hub sync on large AI coding histories. It also fixes file filters across machines and codesesh --json runs while an Agent is still writing.",
        direction:
          "CodeSesh should stay open all day next to working Agents. Its disk, CPU, and network cost should follow what changed, not the size of the whole history.",
        highlights: [
          {
            title: "Use less disk for the same history",
            description:
              "Message data is stored compressed. On a real 11 GB cache, the size dropped below 8 GB. The first start after upgrading converts the existing cache in place, which can take several minutes.",
          },
          {
            title: "Keep active sessions and dashboards responsive",
            description:
              "Active Claude Code and Codex sessions resume parsing where they left off, and Dashboard and project statistics read compact usage summaries. A hidden browser tab holds updates until you come back.",
          },
          {
            title: "Sync Workers with a fraction of the traffic",
            description:
              "Workers send only new messages to the Hub instead of whole sessions, and idle Workers do much less disk and CPU work. Upgrade the Hub before its Workers.",
          },
          {
            title: "Get correct results from filters and JSON output",
            description:
              "File and kind filters in search match only activity from the session's own machine and respond much faster. codesesh --json completes even while an Agent is writing.",
          },
        ],
      },
      {
        version: "1.3.0",
        date: "2026-10-07",
        title: "Faster search on large histories and clearer multi-machine sources",
        summary:
          "CodeSesh 1.3.0 makes session search and live refresh much lighter when local AI coding history grows large. In Hub mode, each Worker now shows its machine and per-Agent activity, and every supported Agent declares what CodeSesh can read from it.",
        direction:
          "Local history should stay fast to search as it grows to many gigabytes, and every source should show where history comes from and what it includes.",
        highlights: [
          {
            title: "Search large histories with less work",
            description:
              "Search indexes each message instead of whole sessions and skips embedded images. Chinese searches use the index, and long active Codex sessions refresh without re-reading the whole file.",
          },
          {
            title: "Keep the local cache smaller",
            description:
              "The session cache and Worker queue reclaim free space on open. The first start after upgrading rebuilds the search index, which can take minutes on very large caches.",
          },
          {
            title: "See which machine each source comes from",
            description:
              "Workers show host name, OS, and per-Agent session counts and last activity. Ignore an expected missing source, and filter projects by source node.",
          },
          {
            title: "Know what each Agent supports",
            description:
              "A capability matrix shows whether each Agent provides usage, recorded cost, tool results, reasoning, and session trees.",
          },
        ],
      },
      {
        version: "1.2.9",
        date: "2026-10-06",
        title: "See collection progress and recover more coding history",
        summary:
          "CodeSesh 1.2.9 shows which local and Worker sources are still collecting or need attention. Archived and compressed Codex sessions stay readable, and partial Antigravity CLI support brings another source of local AI coding history into search and replay.",
        direction:
          "History browsing should explain what has been collected and preserve access as Agents archive or compress their files. New sources should make compatibility limits clear.",
        highlights: [
          {
            title: "Understand collection status on each machine",
            description:
              "See per-Agent discovery, collection progress, completion, missing sources, and errors from the local status panel or Worker details.",
          },
          {
            title: "Read archived and compressed Codex sessions",
            description:
              "Find history stored in archived folders or Zstandard-compressed rollouts. Compression and resume preserve the same session instead of creating duplicates.",
          },
          {
            title: "Browse Antigravity CLI conversations",
            description:
              "Read local SQLite conversations and tool calls with titles and workspace context. Support is partial: IDE history is excluded, tool outcomes and usage are unknown, and message times use the session update time.",
          },
        ],
      },
      {
        version: "1.2.8",
        date: "2026-10-05",
        title: "Reduce Dashboard waits and reconnect after Hub restarts",
        summary:
          "CodeSesh 1.2.8 reduces unnecessary history reads when loading Dashboard activity statistics. Workers resume synchronization sooner after the Hub restarts, keeping collected AI coding history ready to upload.",
        direction:
          "Growing history should remain practical to browse, and routine service restarts should let synchronization resume without unnecessary waits.",
        highlights: [
          {
            title: "Load activity statistics with less work",
            description:
              "Dashboard activity-hour queries read the requested date range through an existing index, avoiding unrelated history and message content while keeping your source and project filters.",
          },
          {
            title: "Resume synchronization after a Hub restart",
            description:
              "Workers no longer wait on stale connections from the previous Hub process or a fixed one-minute retry. Existing pairing, confirmed progress, and queued history are preserved.",
          },
          {
            title: "Locate slow startup and Dashboard steps",
            description:
              "More detailed timing logs distinguish startup stages and Dashboard calculations, helping investigate delays when opening a large local or shared history library.",
          },
        ],
      },
      {
        version: "1.2.7",
        date: "2026-10-04",
        title: "Keep shared history visible and recent activity current",
        summary:
          "CodeSesh 1.2.7 keeps archived and remote Agent sessions visible in the Hub without requiring a local Agent installation. Default date ranges stay current, and a redesigned product site with three-language guides makes local AI coding history easier to explore and set up.",
        direction:
          "History should stay available across machines, recent views should follow the work happening now, and setup instructions should make those workflows practical.",
        highlights: [
          {
            title: "Find Agent history without a local installation",
            description:
              "Hub projects and dashboards include archived and remote Agent sessions even when that Agent is absent from the Hub machine. Explicit Agent filters still apply.",
          },
          {
            title: "Keep recent date ranges moving",
            description:
              "Default 7-, 14-, 30-, and 90-day views follow the current local date, including after the server has been running for days. Ranges with an explicit end date remain fixed.",
          },
          {
            title: "Follow practical guides in three languages",
            description:
              "English, Chinese, and Japanese guides cover installation, session search, LAN access, Hub/Worker setup, background services, and token and cost interpretation.",
          },
          {
            title: "Explore the product before installing",
            description:
              "The redesigned site brings product previews, supported Agents, guides, and installation options into a clearer tour, with light and dark themes and mobile navigation.",
          },
        ],
      },
      {
        version: "1.2.6",
        date: "2026-10-03",
        title: "Catch up on history with clearer rescan progress",
        summary:
          "CodeSesh 1.2.6 reduces idle waits while Workers collect and upload AI coding history. Rescan tasks now explain what triggered them and show available scan counts, making long recovery tasks easier to follow.",
        direction:
          "Multi-machine history should catch up without unnecessary delays and show progress that reflects work already saved and confirmed.",
        highlights: [
          {
            title: "Keep history collection and uploads moving",
            description:
              "Workers continue scanning unfinished history and send the next queued upload as soon as the previous one is confirmed. Failed requests still wait before retrying, and pending content stays saved locally.",
          },
          {
            title: "Understand why a rescan started",
            description:
              "Task details distinguish a manual rescan from Hub recovery or Worker replacement, so an automatic recovery is easier to understand.",
          },
          {
            title: "See scanning and upload confirmation separately",
            description:
              "Available progress shows scanned source items for a pending Agent. Older or offline reports are not presented as current counts, and a task finishes only after its uploads are confirmed.",
          },
        ],
      },
      {
        version: "1.2.5",
        date: "2026-10-03",
        title: "Resume Worker synchronization after interrupted recovery",
        summary:
          "CodeSesh 1.2.5 fixes Workers that stay paused when the Hub changes again during recovery. They can reconnect to the verified Hub and continue uploading queued AI coding history, including when restarting the Worker previously left it stuck.",
        direction:
          "Multi-machine history should recover from interrupted synchronization while preserving work already collected and verifying the destination Hub.",
        highlights: [
          {
            title: "Recover from stale synchronization state",
            description:
              "Workers refresh their recovery state when the Hub changes again, instead of repeatedly retrying an outdated recovery and remaining offline in the Hub.",
          },
          {
            title: "Keep queued history available for upload",
            description:
              "Recovery preserves queued session content even if the source log is no longer available. It also handles a lost recovery acknowledgment followed by another Hub change.",
          },
        ],
      },
      {
        version: "1.2.4",
        date: "2026-10-03",
        title: "Find the right message and read long conversations in stages",
        summary:
          "CodeSesh 1.2.4 finds Chinese terms inside continuous text and opens message search results at the matching message. Long conversations load in pages, source machines are clearer, and browsing and synchronization do less repeated work as local AI coding history grows.",
        direction:
          "Growing history should remain practical to search and read. Load what the reader needs, preserve the complete conversation, and make its source clear.",
        highlights: [
          {
            title: "Search Chinese text and open the matching message",
            description:
              "Find short Chinese terms within longer text and jump from a message result to its first match. Search explains the active scope, time range, and 50-session display limit so you can refine the results.",
          },
          {
            title: "Read long conversations without loading everything first",
            description:
              "Messages load in pages as you approach the bottom. Retry a failed page or choose Load all messages, while keeping your reading position. Markdown copying and receipts still use the complete conversation.",
          },
          {
            title: "Know which machine a session belongs to",
            description:
              "Search results identify the source machine. Session details show its sync status and explain where to run a copied resume command, helping you return to the right environment.",
          },
          {
            title: "Reduce repeated work as history grows",
            description:
              "CodeSesh reuses unchanged messages and list pages, limits statistics reads to the selected sessions, and reduces temporary memory used by Hub/Worker synchronization.",
          },
        ],
      },
      {
        version: "1.2.3",
        date: "2026-10-01",
        title: "Read conversations, code results, and answers more clearly",
        summary:
          "CodeSesh 1.2.3 makes local AI coding history easier to replay with readable tables, Code Mode text and images, and Codex thread excerpts and question answers. Opening an old Codex chat no longer changes its recorded activity time.",
        direction:
          "Session replay should preserve the conversation, tool results, and user decisions, while recent activity should reflect the work recorded by the source.",
        highlights: [
          {
            title: "Review Codex threads and recorded answers",
            description:
              "Read user messages and final replies from thread lookups, expand more turns when needed, and see asynchronous questions alongside the user's recorded answers.",
          },
          {
            title: "Inspect Code Mode output and source",
            description:
              "DeepChat, Codex, and Pi Code Mode calls show text and images in their original order. Expand and copy the source, inspect failures, and review available Pi execution details.",
          },
          {
            title: "Read tables and trust recent activity",
            description:
              "Agent replies render Markdown tables with scrolling contained inside the message. Codex settings and other metadata no longer move old chats into recent activity; the next scan corrects saved timestamps.",
          },
        ],
      },
      {
        version: "1.2.2",
        date: "2026-10-01",
        title: "Load dashboards with less work as history grows",
        summary:
          "CodeSesh 1.2.2 reduces the data read when opening dashboards and bookmarks in large local or Hub archives. More complete loading diagnostics help investigate pages that remain slow.",
        direction:
          "As AI coding history grows, everyday browsing should read only the data it needs, and loading problems should be traceable.",
        highlights: [
          {
            title: "Read less when opening saved history",
            description:
              "Dashboard queries use indexes for session summaries, usage, and activity. Bookmarks load their saved sessions without reading the full archive.",
          },
          {
            title: "Diagnose the complete page load",
            description:
              "Loading logs now cover projects, the dashboard, and bookmarks alongside sessions. Slow query logs show where time is spent, helping diagnose delays on a local server or Hub.",
          },
        ],
      },
      {
        version: "1.2.1",
        date: "2026-09-29",
        title: "Keep Worker uploads moving as session counts change",
        summary:
          "CodeSesh 1.2.1 fixes a Hub/Worker sync failure when a session's message count changes but its replayable conversation stays the same. These updates no longer block queued uploads.",
        direction:
          "Reliable multi-machine history depends on accepting valid session updates while preserving the conversation already collected.",
        highlights: [
          {
            title: "Sync session counts without blocking uploads",
            description:
              "The Hub now accepts count changes in metadata-only updates, including when Codex records new environment context or developer instructions without adding replayable messages.",
          },
          {
            title: "Keep existing conversation content intact",
            description:
              "The Hub saves the updated count without rewriting stored messages or search content, preserving the conversation available for replay and search.",
          },
        ],
      },
      {
        version: "1.2.0",
        date: "2026-09-29",
        title: "Browse AI coding history across your machines",
        summary:
          "CodeSesh 1.2.0 adds an optional self-hosted Hub and Workers. Collect local AI coding history from multiple machines into one searchable Web UI while keeping each source distinct.",
        direction:
          "History should remain searchable as work moves between machines, with explicit control over where sessions are sent and clear visibility into collection problems.",
        highlights: [
          {
            title: "Bring multiple machines into one view",
            description:
              "Pair Workers with your Hub and filter sessions by source. Standalone mode remains available; Workers send session content and metadata to the Hub you choose.",
          },
          {
            title: "See collection problems and request rescans",
            description:
              "Inspect queue status and Agent errors, queue rescans for selected Agents, and review task history. Offline Workers can collect changes for later upload.",
          },
          {
            title: "Replace a Worker without losing its identity",
            description:
              "Guided pairing covers local, LAN, and public HTTPS connections. Replace a Worker while retaining its archived history, bookmarks, aliases, and project groups.",
          },
          {
            title: "Install and manage local data more easily",
            description:
              "New native installation channels include curl, Homebrew, and Scoop. Databases, pricing cache, and logs move into ~/.codesesh/ with a guided migration from older locations.",
          },
        ],
      },
      {
        version: "1.1.1",
        date: "2026-09-27",
        title: "Understand session costs and save the full receipt",
        summary:
          "CodeSesh 1.1.1 adds model and token-category details to session receipts and lets you save the complete receipt as a PNG. Reopening local AI coding history also reads less cached metadata.",
        direction:
          "Session costs should be easy to inspect and save, with estimates and missing details clearly identified. Browsing saved history should only load the data it needs.",
        highlights: [
          {
            title: "See where session usage comes from",
            description:
              "Review usage and available costs by model and provider, including uncached input, output, cache reads, and cache writes. Estimated costs are labeled, and unavailable details remain unspecified.",
          },
          {
            title: "Save the complete receipt",
            description:
              "Export a CodeSesh-branded PNG that includes the entire receipt, even when its details extend beyond the visible drawer.",
          },
          {
            title: "Load less data when reopening history",
            description:
              "Session lists restore from compact display metadata, avoiding a read of pricing details that the list does not need.",
          },
        ],
      },
      {
        version: "1.1.0",
        date: "2026-09-26",
        title: "Run local AI coding history with a native backend",
        summary:
          "CodeSesh 1.1.0 brings a native backend with the Web UI built in. Standalone executables run without Node.js, while background pricing updates let you browse saved sessions without waiting for a price download.",
        direction:
          "Local AI coding history should be straightforward to run, and opening saved work should not depend on a pricing service.",
        highlights: [
          {
            title: "Choose a standalone executable or npm",
            description:
              "Use a native executable on supported macOS, Linux, and Windows systems, or keep launching with npx codesesh. The npm launcher requires Node.js 22 or later.",
          },
          {
            title: "Keep browsing while prices refresh",
            description:
              "Model prices refresh in the background. Updated estimates use cached usage instead of rereading your conversation files.",
          },
          {
            title: "Reuse work when reopening your history",
            description:
              "Cached session metadata, incremental scans, and reduced snapshot decoding work limit what CodeSesh needs to process again at startup.",
          },
        ],
      },
      {
        version: "1.0.12",
        date: "2026-09-24",
        title: "Keep browsing your history after moving to OpenCode V2",
        summary:
          "CodeSesh now supports OpenCode V2 history based on version 2.0.15, while retaining V1 support. Review conversations, reasoning, and tool results, keep fork usage from being counted twice, and refresh cached history when you select a different database.",
        direction:
          "Local AI coding history should remain useful as tools change their storage formats, preserving conversation context and the usage recorded by each source.",
        highlights: [
          {
            title: "Replay OpenCode V2 conversations",
            description:
              "Search and replay saved messages, reasoning, tool results, child sessions, and compaction records. Copy a resume command to continue a session in OpenCode.",
          },
          {
            title: "Usage that respects forks and subtasks",
            description:
              "Session usage and costs follow OpenCode's recorded totals, so copied fork history and child-session usage are not counted again. Explicit zero costs stay zero.",
          },
          {
            title: "History follows your selected database",
            description:
              "Choose a custom OpenCode database and keep saved message changes in sync. Switching database paths refreshes cached sessions even when the selected database is older than the last scan.",
          },
        ],
      },
      {
        version: "1.0.11",
        date: "2026-09-21",
        title: "Exit cleanly while background work is running",
        summary:
          "Pressing Ctrl+C now cancels background refreshes and history backfills without misleading failure messages. CodeSesh keeps the existing session view intact, while real errors continue to be reported.",
        direction:
          "Routine actions should give clear feedback, so messages about local AI coding history point to problems that need attention.",
        highlights: [
          {
            title: "Stop a background refresh without an error stack",
            description:
              "Closing CodeSesh while sessions are being scanned or indexed no longer prints a session refresh failure caused by the shutdown itself.",
          },
          {
            title: "Cancel history backfills with the same clear feedback",
            description:
              "Stopping while older sessions are being loaded follows the same cancellation handling, keeping expected shutdowns out of failure reports.",
          },
        ],
      },
      {
        version: "1.0.10",
        date: "2026-09-21",
        title: "Browse MiniMax Code history alongside your other sessions",
        summary:
          "CodeSesh now brings MiniMax Code CLI 0.4.12 history into your local AI coding history view, with parent and child sessions, reasoning, tool details, and usage. Saved message changes stay in sync, and the product site's mobile hero artwork takes up less vertical space.",
        direction:
          "Adding a local tool should preserve its conversation structure and saved changes, so you can follow the work and return to a session with its context intact.",
        highlights: [
          {
            title: "Follow MiniMax Code sessions and subtasks",
            description:
              "Browse parent and child conversations, review reasoning, tool details, and usage, and copy a resume command to continue a session in MiniMax Code.",
          },
          {
            title: "Keep saved history current",
            description:
              "Automatic refresh picks up new messages, edits, and deletions in MiniMax Code, including writes that directory watchers can miss.",
          },
          {
            title: "More room for content on mobile",
            description:
              "The product site's opening artwork is shorter on mobile screens, leaving more space for the page content.",
          },
        ],
      },
      {
        version: "1.0.9",
        date: "2026-09-19",
        title: "Bring DeepChat and Cherry Studio history into one view",
        summary:
          "CodeSesh now includes DeepChat and Cherry Studio conversations alongside your other local AI coding history. Session layouts are easier to read, small costs remain visible, and Claude Code refreshes remove cached entries from data directories you no longer use.",
        direction:
          "Support for more local tools should preserve each source’s conversation structure and usage records, with clear guidance on what can be found and replayed.",
        highlights: [
          {
            title: "DeepChat conversations alongside your coding sessions",
            description:
              "Browse native and ACP sessions from DeepChat’s current unencrypted local database, replay messages, and review usage as records update.",
          },
          {
            title: "Cherry Studio Agent sessions and assistant chats",
            description:
              "Read Cherry Studio 2.x Agent sessions with their workspaces and follow the selected branch of assistant chats, with usage tied to that branch.",
          },
          {
            title: "Clearer dates, messages, and small costs",
            description:
              "Date separators and layouts that adapt to narrower screens make long conversations easier to follow. Positive costs below one cent are shown as <$0.01 instead of $0.00.",
          },
          {
            title: "Guides to finding your local history",
            description:
              "English, Chinese, and Japanese guides explain where Claude Code and Codex records live, how to search and replay them, and what to check when a session is missing.",
          },
        ],
      },
      {
        version: "1.0.8",
        date: "2026-09-13",
        title: "See how token usage is split across models",
        summary:
          "Overview and project dashboards now show each model’s token total and share for the selected date range, including cache tokens. Navigation gains consistent hover feedback, and the product site updates its celestial visuals and asset loading.",
        direction:
          "Local AI coding history should make usage comparisons easy to read and keep every breakdown tied to the time range you choose.",
        highlights: [
          {
            title: "Model token shares",
            description:
              "Compare model token totals and percentages in overview and project dashboards, with details available by pointer or keyboard.",
          },
          {
            title: "Usage within your selected dates",
            description:
              "Model totals follow the dashboard date range, so activity outside that range no longer enters the comparison.",
          },
          {
            title: "Consistent navigation and lighter loading",
            description:
              "Navigation gains shared hover feedback, agent introduction pages load on demand, and product site assets use caching and homepage artwork preloading.",
          },
        ],
      },
      {
        version: "1.0.7",
        date: "2026-09-08",
        title: "Active hours overview and more resilient live sync",
        summary:
          "The Overview dashboard now features an active hours breakdown to visualize your coding rhythm across the day. Real-time updates recover cleanly from disconnections and transient errors, unavailable sessions remain retryable, and custom session aliases are preserved throughout live streams.",
        direction:
          "A local coding history tool should reveal personal development patterns without friction, and live synchronization must remain rock-solid regardless of connection flickers or heavy background updates.",
        highlights: [
          {
            title: "Active hours by time of day",
            description:
              "See when you collaborate with AI agents throughout the day, grouped by morning, afternoon, and evening periods with intensity cues.",
          },
          {
            title: "Resilient live synchronization",
            description:
              "Reconnection and transient stream failures recover automatically, keeping session lists and dashboard aggregates in sync without manual reloads.",
          },
          {
            title: "Retryable sessions and durable aliases",
            description:
              "Temporarily unavailable session details can be retried directly, and custom session aliases remain intact during concurrent live updates.",
          },
        ],
      },
      {
        version: "1.0.6",
        date: "2026-09-05",
        title: "Localized interface and faster history analytics",
        summary:
          "CodeSesh now speaks English, Simplified Chinese, and Japanese with persistent language preferences. Model pricing updates automatically from models.dev for accurate cost estimates, while full-history analytics and session hierarchy browsing are substantially faster.",
        direction:
          "A local history viewer should feel natural in your primary language and stay instantaneous even after months of heavy agent use.",
        highlights: [
          {
            title: "Native trilingual interface",
            description:
              "Switch seamlessly between English, Simplified Chinese, and Japanese with preferences saved across sessions, while session transcripts and code remain in their original form.",
          },
          {
            title: "Live-updated model pricing",
            description:
              "Automatically caches up-to-date pricing from models.dev before scanning, keeping token cost tracking accurate as model catalogs expand.",
          },
          {
            title: "Faster full-history analytics",
            description:
              "Database-indexed usage queries and streamlined tree traversal deliver snappy dashboard metrics and smoother browsing across large archives.",
          },
        ],
      },
      {
        version: "1.0.5",
        date: "2026-08-31",
        title: "Faster refreshes and more dependable live state",
        summary:
          "Large histories now refresh by updating only changed search documents, while cold session details load in background workers. You can also copy any session as clean Markdown from its action menu.",
        direction:
          "CodeSesh should stay responsive as local histories grow, and its live scan and session state should always be easy to trust.",
        highlights: [
          {
            title: "Copy sessions as Markdown",
            description:
              "Move a complete conversation into documentation, an issue, or another tool without rebuilding its structure by hand.",
          },
          {
            title: "Refresh only what changed",
            description:
              "Incremental scans update changed search documents instead of rebuilding the entire index, reducing work on large archives.",
          },
          {
            title: "Keep interaction responsive",
            description:
              "Cold session details load outside the main thread, and live project and session state stays consistent through reloads.",
          },
        ],
      },
      {
        version: "1.0.4",
        date: "2026-08-24",
        title: "Safer access and steadier large histories",
        summary:
          "This release adds a complete Japanese product site, protects loopback API access, preserves the last known-good scan during failures, and reduces indexing and rendering work across large archives.",
        direction:
          "Local-first privacy includes predictable access controls and durable recovery. Scale should not make either of them harder to understand.",
        highlights: [
          {
            title: "A complete Japanese product site",
            description:
              "Japanese-speaking visitors can now understand CodeSesh, its local data boundary, and its core workflow in their own language.",
          },
          {
            title: "Stronger local access controls",
            description:
              "Loopback API requests are authenticated, and trusted-proxy deployment now requires a safer host and HTTPS configuration.",
          },
          {
            title: "Last known-good state survives failures",
            description:
              "Interrupted scans, unavailable agents, and failed cache migrations no longer replace usable history with partial state.",
          },
        ],
      },
      {
        version: "1.0.3",
        date: "2026-08-16",
        title: "More accurate usage and more resilient recovery",
        summary:
          "Usage, tokens, and cost are now attributed to each message's time. Scan and cache failures remain visible instead of looking like empty history, while repeated parsing, queries, and rendering work has been removed.",
        direction:
          "CodeSesh treats correct history as the foundation. Performance work follows from preserving facts and avoiding work that does not need to happen twice.",
        highlights: [
          {
            title: "Usage follows message time",
            description:
              "Sessions spanning several days no longer assign all tokens and cost to a single day in the dashboard.",
          },
          {
            title: "Failures stay explicit",
            description:
              "Agent, scan, cache, and Web failures no longer silently appear as empty or successfully published state.",
          },
          {
            title: "Less repeated work",
            description:
              "Cached metadata, reused queries, and localized rendering reduce startup, search, and live-update overhead.",
          },
        ],
      },
    ],
  },
  zh: {
    meta: {
      title: "CodeSesh 更新日志 | 产品进展与方向",
      description:
        "阅读 CodeSesh 产品更新日志，了解每个版本改了什么、为什么重要，以及本地 AI 编码历史查看器在性能、安全和可靠性上的演进方向。",
    },
    navigation: "更新日志",
    hero: {
      title: "我们改了什么，也说明为什么",
      body: "CodeSesh 产品更新日志用面向用户的语言说明每个版本带来的变化、这些变化对本地 AI 编码历史有什么价值，以及推动这次更新的产品方向。",
    },
    latest: {
      label: "最新更新",
      title: "关注产品变化，而不是提交记录。",
      link: "阅读产品更新日志",
    },
    release: {
      historyLabel: "版本记录",
      changed: "本次更新",
      direction: "产品方向",
      details: "技术发布详情",
    },
    page: {
      eyebrow: "产品进展与方向",
      home: "首页",
      breadcrumb: "面包屑",
      latestVersion: "最新版本",
      included: "收录版本",
      since: "自 v{version}（{date}）",
      allReleases: "在 GitHub 查看全部发布",
      jump: "按版本跳转",
      index: "版本索引",
      latestBadge: "最新",
      expand: "展开本次更新",
      collapse: "收起",
      items: "{count} 项",
      itemsOne: "{count} 项",
    },
    releases: [
      {
        version: "1.6.5",
        date: "2027-01-02",
        title: "支持 Dim 多渠道会话接入与专属工具回放",
        summary:
          "CodeSesh 1.6.5 新增只读的 Dim（dimcode）多渠道 SQLite 会话发现与 Web 端专属工具卡片展示，覆盖正式版、alpha 与 nightly 通道及子代理会话树，累计支持 22 款本地编码 Agent。",
        direction:
          "随着新的编码 Agent 与多渠道版本不断出现，持续以严格只读、口径准确的解析和清晰的工具回放，把所有本地会话统一纳管。",
        highlights: [
          {
            title: "多渠道 Dim SQLite 发现、会话树与准确计费（已支持 22 款 Agent）",
            description:
              "自动发现 ~/.dimcode、~/.dimcode-alpha 与 ~/.dimcode-nightly 下的 Rust SQLite 存储（支持 DIMCODE_HOME 覆盖），跨存储版本同时解码事件与流式输出记录，拆分推理与输出 Token 避免重复计费，并完整还原主从子代理会话树。",
          },
          {
            title: "Web 控制台新增 Dim 图标与专属工具可视化",
            description:
              "为 Dim 的命令行执行状态、去行号代码阅读与结构化 diff、文件检索、问答交互、JS 执行、子代理任务及网页/浏览器工具提供清晰的可视化卡片。",
          },
        ],
      },
      {
        version: "1.6.4",
        date: "2027-01-02",
        title: "修复多语言文本包含 data: 前缀时的索引写入崩溃",
        summary:
          "CodeSesh 1.6.4 修复了 1.6.3 在构建检索文本时因 UTF-8 字符边界切片触发的崩溃问题，避免消息在中文、省略号等非 ASCII 字符附近出现 data: 时导致写入线程退出、本机更新停滞以及远端 Worker 持续报 503 离线。",
        direction:
          "让本地索引写入与多机 Hub/Worker 同步在各种自然语言、代码片段与混排文本下都保持稳定可靠，不因边界输入中断服务。",
        highlights: [
          {
            title: "修复检索文本清理中的 UTF-8 边界切片异常",
            description:
              "将内联 Base64 头部检测改为在字节窗口中匹配 ;base64,，不再按固定字节偏移直接切分 UTF-8 字符串，彻底消除 data: 邻近中文、日文、标点或表情符号时的运行时 panic。",
          },
          {
            title: "保障本地刷新与远端 Worker 同步持续在线",
            description:
              "消除写入线程异常退出后，本地会话采集与远端 Worker 心跳及上传可保持稳定在线，并补充覆盖多字节对齐边界的回归测试防止复发。",
          },
        ],
      },
      {
        version: "1.6.3",
        date: "2027-01-02",
        title: "全链路提速、缓存瘦身与 Claude Code / Droid / Kimi-Code / Pi 解析补强",
        summary:
          "CodeSesh 1.6.3 对后台增量扫描、本地控制台交互、SQLite 检索、CLI/MCP 与用量报表冷启动以及 Worker-Hub 同步完成了全链路加速，新增采集期剥离大体积内联图片与一次性可断点续跑的缓存清理以回收磁盘空间，同时补齐了 Claude Code、Factory Droid、Kimi-Code、Pi 与 DSH 的多目录发现和计费还原。",
        direction:
          "随着本地历史会话持续累积、多机协同成为常态，持续把磁盘占用、启动耗时与交互流畅度维持在轻快可靠的水准，同时紧跟各款 Agent 的存储目录与用量口径变化。",
        highlights: [
          {
            title: "扫描、检索、命令行启动与多机同步全链路提速",
            description:
              "消除多页回填时的冷会话重复解析以及 Cursor、OpenCode、DeepChat、Antigravity、Pi、Grok 的冗余扫描；配合新版 SQLite 索引、流式定价缓存加载、只读 CLI/MCP 快路径、按范围查询的用量报表、流式 Zstd 压缩、抗堆积 SSE 重同步与自适应 Worker 分批上传，无论单机还是多机场景都更轻快。",
          },
          {
            title: "长会话浏览更跟手，浏览器内存有界可控",
            description:
              "会话内查找、代码高亮、工具展开折叠、超长对话滚动、时间轴缩略图绘制与实时推送更新大幅减少重算与布局抖动；详情改为增量追加、音效按需加载、直达链接解除串行阻塞，并为非活跃缓存会话设置内存预算，长时间浏览更稳。",
          },
          {
            title: "剥离大体积内联图片并自动完成一次性缓存瘦身",
            description:
              "新采集与多机同步会自动剥离大体积内联 Base64 图片数据，同时保留图片类型与外部或文件链接；旧版缓存升级后会自动执行一次可中断续跑的清理与收缩，回收历史内联图片和过期元数据占用的磁盘空间，完成后不再重复运行。",
          },
          {
            title: "Claude Code、Droid、Kimi-Code、Pi 与 DSH 覆盖更全、计费更准",
            description:
              "Claude Code 支持多配置目录、XDG 目录与 macOS Desktop 会话发现，并准确计价分层缓存与 advisor 轮次；Factory Droid 同时发现 ~/.factory/projects 并支持 turn figures 用量兜底；Kimi-Code 补齐子代理会话树、forkedFrom 关联与注入提示识别；Pi 区分原生费用来源；DSH 优先使用 parentSessionId 与明文日志。",
          },
        ],
      },
      {
        version: "1.6.2",
        date: "2026-12-30",
        title: "更直观的 Worker 配对、Solid 2 控制台、更准确的来源告警与新指南",
        summary:
          "CodeSesh 1.6.2 重塑了多机 Hub/Worker 配对与节点清理流程，默认遮罩一次性令牌并在刷新时撤销旧令牌，完成本地 Web 控制台向 Solid 2 的迁移以进一步精简前端体积，消除瞬时空白来源触发的误报警告，并为产品站新增四款 Agent 指南与移动端首屏加载优化。",
        direction:
          "让多机历史汇聚的配对与维护更省心、更安全，同时保持本地控制台轻快克制，并持续补齐各款 Agent 的实用检索与成本指南。",
        highlights: [
          {
            title: "重构 Worker 配对体验，强化一次性令牌与私网指引",
            description:
              "连接方式与运行模式改为一目了然的分段切换，搭配本机、局域网/Tailscale 私网与公网 HTTPS 拓扑图，自由编辑 Hub 地址即可实时生成命令；一次性配对令牌默认遮罩并支持直接复制与刷新撤销旧令牌，同时自动清理失效配对文件，避免重复建节点。",
          },
          {
            title: "支持清理已撤销空节点，消除空白来源误报",
            description:
              "没有归档历史的已撤销远端节点现在独立分组并支持二次确认移除，同时保护活跃节点与已有历史；本地与 Worker 扫描也不再把瞬时空白目录或空文件误报为“来源缺失”，而真正失去已采集历史时仍会立刻提醒。",
          },
          {
            title: "本地 Web 控制台全面迁移至 Solid 2",
            description:
              "Web 控制台由 React 完整迁移至 Solid 2 并移除全部 React 运行时依赖，在保持长会话键盘焦点、对话框无障碍行为与滚动锚点稳定的同时，避免分页加载重建会话视图模型，前端打包与运行更加轻快。",
          },
          {
            title: "新增四款 Agent 三语指南，优化移动端首屏与分享卡片",
            description:
              "新增 Antigravity、Pi、Factory Droid 与 Kimi CLI 的中、英、日三语指南，深化 OpenCode、Codex 与成本追踪文档；移动端首屏跳过桌面端重型特效以加快展示，同时上线分语言、分指南的分享预览图与静态 301 路径重定向。",
          },
        ],
      },
      {
        version: "1.6.1",
        date: "2026-12-26",
        title: "支持 Pi Roam、全链路大规模提速与更顺手的滚动查找体验",
        summary:
          "CodeSesh 1.6.1 新增只读的 Pi Roam 会话接入与 Widget 卡片展示（累计支持 21 款 Agent），全面加快检索、CLI/MCP 增量刷新、后台监听、Worker 到 Hub 同步与长会话页面交互，加入克制的数值过渡、带命中刻度的悬浮滚动条与纸张/回形针音效，同时大幅减重产品站并上线 Claude Code 回放与成本指南。",
        direction:
          "随着本地编码历史增长到数千个会话与数 GB 数据库，持续把启动、监听、同步和长会话阅读维持在轻快稳定的水准，同时稳步扩展只读 Agent 覆盖面。",
        highlights: [
          {
            title: "支持 Pi Roam 会话与 Widget 可视化（已覆盖 21 款 Agent）",
            description:
              "在 macOS、Linux 与 Windows 上只读发现多实例 Pi Roam SQLite 会话，关联子代理对话且不重复统计 Fork 前缀，自动还原 Widget 名称与 HTML，并在会话回放中结构化呈现 Widget 事件与状态变更。",
          },
          {
            title: "检索、CLI/MCP 增量刷新与 Zstd 压缩同步全面提速",
            description:
              "原地升级的 SQLite 索引与查询计划让文件搜索、多词检索和 CLI 分页明显变快；CLI 与 MCP 复用指纹只重解析变更来源，后台监听启动更快且刷新后及时释放内存；Worker 改为 Zstd 压缩批量上传并可从传输中途断连中安全恢复。",
          },
          {
            title: "长会话浏览更跟手，新增悬浮滚动条命中刻度与轻触反馈",
            description:
              "定向深链分页、按范围拉取、ETag 校验与防抖延后的会话内查找让超长对话也能顺滑操作，并消除无变化重连同步与滚动跳动；指标数值加入克制过渡，自定义悬浮滚动条会在轨道标出搜索命中位置，小票与收藏也换上了专属纸张和回形针音效。",
          },
          {
            title: "产品站页面减重，新增 Claude Code 回放与成本指南",
            description:
              "通过压缩分享预览图、拆出外部样式表与共享图标雪碧图明显减小页面体积，并同步发布中、英、日三语的 Claude Code 会话回放与 Token 成本追踪指南。",
          },
        ],
      },
      {
        version: "1.6.0",
        date: "2026-12-21",
        title: "命令行用量报表、七款 Agent 解析增强、检索与同步提速及无障碍升级",
        summary:
          "CodeSesh 1.6.0 新增只读的 codesesh usage 命令行用量报表，全面补强七款主流 Agent 的工具、推理、图片与子会话还原，显著加快全文搜索、批量扫描、模型维度筛选与 Hub 增量同步，为压缩日志与同步分片加上内存和容量保护边界，并从界面层级、触感音效到 WCAG 2.2 无障碍细节打磨了 Web 控制台与产品站。",
        direction:
          "让本地编码历史在更多 Agent 上还原更完整，在历史规模扩大后依然响应轻快、安全可靠，同时无论在终端还是浏览器里都顺手易用。",
        highlights: [
          {
            title: "在终端直接查看日/周/月与单会话用量报表",
            description:
              "无需启动 Web 服务，直接运行 codesesh usage 即可输出与首页总览同口径的 Token 和费用表格或 JSON，支持按模型展开明细、指定时区以及按 Agent、项目和时间段筛选。",
          },
          {
            title: "七款 Agent 的对话与工具细节更完整、更干净",
            description:
              "补齐 Codex 异步工具/后台终端与多 Agent 同级消息、Antigravity 规划推理与报错、Grok 子会话与回退统计、Pi 上下文编辑/图片/codemode、OpenCode V2 分片正文以及 DeepChat 图片与子会话关联，同时剥离 T3 包装标签并避免合成空记录误报未匹配定价。",
          },
          {
            title: "搜索、扫描与模型统计更快，解压与同步更稳",
            description:
              "全文与中文检索减少重复扫描，模型筛选与下钻走专用索引，Codex 和 Claude Code 支持并行批扫描，Hub 增量同步不再反复读回历史消息；同时为 Zstd 流式解压与 Hub 快照分片设置明确上限，防止异常文件耗尽内存或磁盘。",
          },
          {
            title: "界面更清爽，补齐轻触反馈与 WCAG 2.2 无障碍支持",
            description:
              "精简定价、节点、搜索与会话面板的嵌套边框，优化菜单避让和空状态微动效，并加入可随时关闭的轻量交互音效；浅色模式文字对比度达 WCAG AA 标准，统一高对比焦点环与移动端托盘焦点管理，并支持在偏好中开关单键快捷键。",
          },
        ],
      },
      {
        version: "1.5.5",
        date: "2026-12-11",
        title: "只读 CLI 查询、本地 MCP 服务、悬浮即时命令面板与更利落的界面",
        summary:
          "CodeSesh 1.5.5 把本地编码历史直接带进终端与 AI Agent 工作流：新增只读的 search/show 命令和本地 stdio MCP 服务，将 Cmd/Ctrl+K 升级为带实时预览的悬浮命令面板，在首页总览加入最近会话与工作类型分布，压缩会话顶部信息条并全面优化长文本溢出，同时限制了 SQLite WAL 文件增长并补齐服务状态的 JSON 输出。",
        direction:
          "让过往编码会话无论在浏览器、命令行还是 AI 编程 Agent 中都能随手检索和复用，同时始终保持只读安全与克制的本地资源占用。",
        highlights: [
          {
            title: "只读 CLI 查询与本地 stdio MCP 服务",
            description:
              "在终端直接使用 codesesh search 与 codesesh show 检索和查看历史会话，或通过 codesesh mcp 把本地会话搜索、详情读取、项目列表与文件变更历史接入你的 AI 编程 Agent，全程只读不改动原始记录。",
          },
          {
            title: "带实时预览的悬浮即时命令面板",
            description:
              "在任意页面按 Cmd/Ctrl+K 即可浮层实时搜索，无需跳离当前上下文；空输入自动列出最近会话、收藏与快捷入口，桌面端同步展示命中摘要预览，按 Shift+Enter 可一键进入完整搜索页。",
          },
          {
            title: "总览增强、紧凑会话顶栏与更清晰的长文本显示",
            description:
              "首页新增最近会话列表与可点击下钻的工作类型分布，侧边栏定价入口也独立出来更易触达；会话详情顶部将指标与 Markdown 导出收拢为一行信息条，长路径、模型名、面包屑和标签条在溢出时更易辨认。",
          },
          {
            title: "控制 WAL 磁盘占用、减少 Git 调用并支持服务状态 JSON",
            description:
              "本地 SQLite 缓存会在检查点后自动收缩过大的 WAL 文件，项目扫描跳过不必要的 Git 子进程派生，codesesh hub/worker status --json 也能稳定输出便于脚本解析的状态数据。",
          },
        ],
      },
      {
        version: "1.5.4",
        date: "2026-12-04",
        title: "移动端 PWA 体验、Tailscale 多地址访问，页面更快更稳",
        summary:
          "CodeSesh 1.5.4 为手机浏览器带来悬浮底部导航栏与可安装的 PWA 外壳，新增多地址 --host 绑定、Tailscale 远程访问支持与面向可信私网的 --no-auth 选项，显著降低首页、项目列表、搜索与会话详情的后端延迟与传输体积，并消除了控制台与产品站的各类布局跳动。",
        direction:
          "让本地 AI 编码历史无论在桌面端还是通过私网在手机上随时回看都顺手、迅速且界面稳定，不再被设备尺寸、加载卡顿或画面抖动打断。",
        highlights: [
          {
            title: "移动端悬浮底栏与 PWA 外壳",
            description:
              "窄屏视口改用随滚动折叠的磨砂悬浮底栏，集中承载搜索、总览、项目与收藏入口；会话详情配备底部快捷栏，随时切换导航、筛选、文件与会话内查找，并支持可靠的滚动位置恢复和自适应浅色/深色主题色的 PWA 安装体验。",
          },
          {
            title: "多地址绑定、Tailscale 适配与 --no-auth",
            description:
              "--host 支持逗号分隔同时监听回环、局域网与 Tailscale MagicDNS 地址，Worker HTTP 校验原生兼容 Tailscale 的 100.64.0.0/10 网段；在可信私网或前置鉴权反向代理后，可通过 --no-auth 显式关闭浏览器 token 校验并配套提供三语 Tailscale 指南。",
          },
          {
            title: "更低的接口延迟与更轻的前端体积",
            description:
              "后端通过紧凑费用聚合、快照索引缓存、预读 ETag 304 与零拷贝流式输出加快总览、项目、搜索与详情响应；前端延后首页全量会话拉取、换用轻量弹窗并优化 SSE 建连与版本对账，大幅缩减页面传输字节和首屏加载时间。",
          },
          {
            title: "消除控制台与产品站的布局跳动",
            description:
              "统一稳定滚动条、骨架屏几何对齐、字体回退度量、固定宽度交互按钮、浮出文档流的异步提示、按 EXIF 方向保留比例的内联图片占位以及每日 Token 图表顶部留白修复，让加载与交互过程不再晃动。",
          },
        ],
      },
      {
        version: "1.5.3",
        date: "2026-11-29",
        title: "后台监听更省电，增量扫描更快，并新增多款 Agent 指南",
        summary:
          "CodeSesh 1.5.3 显著降低了 macOS 后台监听和大规模本地历史增量扫描的重复开销：将活跃监听集合建索引、把来源指纹迁入 SQLite 增量持久化、直接读取本地 Git 配置，并在内存中保留更多活跃会话检查点。产品站也同步新增了 Cursor、OpenCode 与 Gemini CLI 会话历史指南。",
        direction:
          "让本地 AI 编码历史的后台采集和热重启持续保持安静、省资源，即使对话记录与 SQLite 会话库增长到数千份也不拖慢日常开发。",
        highlights: [
          {
            title: "macOS 后台文件监听更轻、更安静",
            description:
              "文件监听器缓存监听根目录，并将活跃文件与冷数据 SQLite 会话库分层跟踪，不再每两秒遍历全部已知路径。冷库按更长间隔巡检，而刚产生变化的 Antigravity 会话库会立即提升为高频跟踪，兼顾低占用与实时刷新。",
          },
          {
            title: "增量来源指纹，减少无意义重扫",
            description:
              "逐文件与逐会话指纹迁入独立 SQLite 表并按变更增量写入；Unix 文件戳记在重启或仅改权限时保持稳定；未变化的 SQLite 来源在热重启时直接跳过；Claude Code 与 Codex 也在内存中保留更多活跃会话检查点，避免每轮对话重头解析。",
          },
          {
            title: "本地 Git 直读与三款新 Agent 历史指南",
            description:
              "项目归属识别改为直接读取常见本地 Git 配置，减少派生 git 子进程；Antigravity 实时刷新通过比对摘要差异只重读变化会话。产品站同步上线了 Cursor、OpenCode 和 Gemini CLI 的中英日会话历史指南。",
          },
        ],
      },
      {
        version: "1.5.2",
        date: "2026-11-27",
        title: "Antigravity 工具回放更清晰，后台监听更克制",
        summary:
          "CodeSesh 1.5.2 为 Antigravity 内置工具与 MCP 工具补全了真实执行状态和结构化输入输出展示，打通子 Agent 会话关联，并让后台文件监听避开高频变动的缓存与日志目录。产品站首页首屏与页脚也同步完成了视觉改版。",
        direction:
          "让每个受支持 Agent 的本地 AI 编码历史回放都清晰可读，同时在工具频繁写盘时保持后台采集安静省资源。",
        highlights: [
          {
            title: "Antigravity 工具状态与结构化卡片更完整",
            description:
              "Antigravity 会话现已正确显示运行中、已完成与失败状态，不再一律标为未知；内置工具与 MCP 调用支持结构化输入输出与时间戳解包，失败或未确认的编辑也会区分请求变更与实际执行结果。",
          },
          {
            title: "补齐子会话关联与文件活动记录",
            description:
              "通过 invoke_subagent 启动的子会话可从父会话直接跳转，Antigravity 的文件读写与替换操作纳入文件活动统计，完整解析的会话也不再显示部分导入提示。",
          },
          {
            title: "大幅减少 Antigravity 后台监听噪音",
            description:
              "单机与 Worker 不再递归监听整个 Antigravity profiles 目录，改为只跟踪会话数据库与历史索引文件，跳过高频变动的 brain 与 log 目录及无关非数据库文件，避免反复触发无意义重扫。",
          },
        ],
      },
      {
        version: "1.5.1",
        date: "2026-11-24",
        title: "打开更快、缓存更省空间，后台同步更轻",
        summary:
          "CodeSesh 1.5.1 让大体积本地 AI 编码历史的打开、搜索和统计浏览更快，压缩已缓存的消息正文以节省磁盘空间，并减少了 Worker 到 Hub 的同步往返与后台服务日志噪音。本版同时修复了 Kimi 会话消息数显示为零的问题，并新增了 Claude Code 与 Codex 会话历史指南。",
        direction: "让本地 AI 编码历史在长期积累和多机同步后依然打开顺手、占用克制、后台安静运行。",
        highlights: [
          {
            title: "搜索、统计和页面加载更快",
            description:
              "新增消息定位索引和按范围裁剪的费用查询，让大历史下的搜索、文件活动、Dashboard 和项目视图更快响应。预压缩前端资源、zstd 接口压缩、内联配置引导与按需加载语言包减少了冷启动和刷新时的数据传输。",
          },
          {
            title: "本地缓存更省磁盘空间",
            description:
              "已缓存的消息正文以可中断续做的方式分批使用 zstd 压缩，无需重建数据表；未匹配定价检查改为走局部索引，不再全表扫描会话元数据。",
          },
          {
            title: "Worker 同步更轻，服务日志更安静",
            description:
              "小体积会话更新直接内联在单次提交请求中，减少往返并兼容旧版 Worker。常规快速心跳与上传日志降至 debug 级别，重复扫描报错按间隔节流，后台服务日志超过 5 MiB 自动轮转。",
          },
          {
            title: "修正 Kimi 消息计数并补充使用指南",
            description:
              "已缓存的 Kimi 会话会按需重新解析，显示真实的解析消息数而不再为零。产品站新增了 Claude Code 与 Codex 会话历史专题指南，方便查阅各工具的本地存储路径与检索方式。",
          },
        ],
      },
      {
        version: "1.5.0",
        date: "2026-11-20",
        title: "会话内查找，返回时保留搜索结果",
        summary:
          "CodeSesh 1.5.0 支持在单个 AI 编码会话内查找，在父子会话之间跳转，打开会话后按浏览器返回即可回到原来的全局搜索结果。代码标识符更容易搜到，会话可导出为 Markdown 文件；长会话、大历史以及常驻的 Hub 和 Worker 也减少了重复处理。",
        direction: "缩短从模糊记忆到具体消息的路径，并让本地历史在跨项目、跨机器增长时保持流畅。",
        highlights: [
          {
            title: "在会话内查找",
            description:
              "按 f 搜索当前会话，范围包括折叠的工具输出、推理、计划和尚未加载的消息。按 Enter 逐个跳转，命中的卡片自动展开。子会话可直接返回父会话，父会话列出全部子会话。",
          },
          {
            title: "保留搜索结果，按名称找代码",
            description:
              "搜索词和筛选条件写入 URL，打开会话后按返回即可回到结果列表。代码和工具输出中的命中会高亮，搜索 auth 也能找到 useAuth 和 auth_token。",
          },
          {
            title: "以 Markdown 复用会话",
            description:
              "可复制单条消息，或将整个会话下载为 .md 文件。代码块显示语言并提供复制按钮，明确的网页链接在新标签页打开，远程图片仍被拦截。",
          },
          {
            title: "项目排序与图表下钻",
            description:
              "按最近活动、会话数或成本对全部项目排序。在 Dashboard 点击某天、某个 Agent 或模型即可缩小范围，也可随时在定价抽屉中更新模型价格。",
          },
        ],
      },
      {
        version: "1.4.7",
        date: "2026-11-17",
        title: "自定义模型定价，汇总 Antigravity Desktop 历史",
        summary:
          "CodeSesh 1.4.7 支持为模型别名和未收录模型设置价格，将 Antigravity Desktop 纳入本地 AI 编码历史搜索，并在 worktree 消失后保留项目归属。后台统计未匹配用量时，仍可查看和管理定价规则。",
        direction:
          "让模型目录和自定义网关的用量都能用于费用估算，同时保留会话已记录的项目归属与时间。",
        highlights: [
          {
            title: "为实际使用的模型设置价格",
            description:
              "将模型别名映射到目录模型，或自行填写 Token 单价，免费模型可设为零。单机与 Hub 模式均可直接重算已保存的估算，无需重新扫描来源历史，清理缓存也会保留规则。",
          },
          {
            title: "管理定价不必等待统计",
            description:
              "已保存的规则独立于未匹配模型统计加载。后台统计明确区分待完成、更新中、失败和已确认结果，大历史查询也减少了重复的元数据处理。",
          },
          {
            title: "搜索 Antigravity Desktop 对话",
            description:
              "自动发现新 SQLite 格式的对话，与其他 Agent 一起浏览已记录的工具、用量和子会话。Desktop 与 CLI 历史保持独立，旧 .pb 历史仍不支持。",
          },
          {
            title: "保留项目和日期上下文",
            description:
              "目录消失后，Codex 与 Grok 会话可从已记录的 Git remote 恢复项目身份，T3 Antigravity 会话也能归入实际项目。消息、会话更新、线程轮次和收据均显示本地完整日期与时间。",
          },
        ],
      },
      {
        version: "1.4.6",
        date: "2026-11-14",
        title: "工具结果和任务过程更完整",
        summary:
          "CodeSesh 1.4.6 在会话回放中保留更多已记录的工具输出、错误和委派任务上下文。同时采集 T3 Code 隔离的 Antigravity 历史，并恢复 Pi 原生记录中的 fork 和 clone 关系。",
        direction:
          "让本地 AI 编码历史能用于核对实际过程：保留请求、已记录的结果和任务关系，缺少依据的内容继续保持未知。",
        highlights: [
          {
            title: "看清已记录的输出和错误",
            description:
              "修正多个 Agent 工具卡片中的源码转义、文件内容、编辑失败、读取范围、退出码和截断信息。回放时能区分请求的修改与已记录的结果，并查看完整原始输入。",
          },
          {
            title: "带着上下文查看委派任务",
            description:
              "更多任务卡片展示完整请求与回复、已记录的问答和待办状态。DeepChat 子任务结果更易读，OpenCode 任务链接可进入对应子会话，Grok 后台启动回执与任务结果分开展示。",
          },
          {
            title: "找回通过 T3 Code 创建的 Antigravity 历史",
            description:
              "隔离的 Antigravity ACP profile 与 CLI 历史归入同一个 Agent。会话根据已记录的工作区上下文选择项目，回放保留已确认的工具文本、明确错误和子 Agent 名称。",
          },
          {
            title: "保留 Pi 结果和会话来源关系",
            description:
              "Pi 卡片保留写入内容、Agent 回复和执行信息。原生 fork 与 clone 记录关联父子会话，父记录变化时刷新关系，不将分叉会话显示为委派任务。",
          },
        ],
      },
      {
        version: "1.4.5",
        date: "2026-11-11",
        title: "更准确的工具状态，更清楚的会话导航",
        summary:
          "CodeSesh 1.4.5 更准确地显示工具结果和待审批计划，后台刷新失败时保留已加载的会话内容，并让搜索和子会话更容易浏览。",
        direction:
          "让本地 AI 编码历史忠实反映 Agent 的原始记录，并在持续采集和实时更新时保持可读。",
        highlights: [
          {
            title: "工具与计划状态以来源记录为准",
            description:
              "空工具结果也能结束调用，Kimi 失败结果会正确标记，较早轮次中未结束的调用显示为未知。没有审批记录的计划保持待审批，Codex 计划保留在提出它的轮次。",
          },
          {
            title: "刷新失败也能继续阅读",
            description:
              "后台刷新失败不再移除已打开的会话。加载全部消息遇到分页失败时会停止，完整会话列表也不再因后台刷新而提示结果尚未完整。",
          },
          {
            title: "更方便的搜索和子会话导航",
            description:
              "点击 Esc 按钮即可退出搜索，会话树直接显示子会话数量和缩进引导线。会话菜单按钮在各语言下保持一致样式。",
          },
          {
            title: "多机采集状态更准确",
            description:
              "Worker 会显示连接中或恢复中，仍在采集的历史不会提前标记完成；Worker 无响应时，已下发的重新扫描任务也能取消。",
          },
        ],
      },
      {
        version: "1.4.4",
        date: "2026-11-03",
        title: "重连后更快恢复同步",
        summary:
          "CodeSesh 1.4.4 在实时连接中断后更快让 Web UI 恢复同步，会话刷新不再记作会话打开，产品站下载的字体数据也更少。",
        direction:
          "在会话于后台持续变化时，保持浏览本地 AI 编码历史的流畅，并让衡量流畅度的日志保持准确。",
        highlights: [
          {
            title: "重连后更快同步",
            description:
              "实时连接恢复时，CodeSesh 同时刷新会话和页面其余数据，并跳过重复请求，“正在同步”提示更快消失。",
          },
          {
            title: "会话打开日志更准确",
            description: "已打开会话的更新记为刷新，打开次数和打开耗时只反映你真正打开的会话。",
          },
          {
            title: "产品站更轻",
            description: "产品站只加载页面实际使用的字体字符，每个页面的字体数据减少约 44%。",
          },
        ],
      },
      {
        version: "1.4.3",
        date: "2026-10-25",
        title: "Pi 历史持续同步，界面更简洁",
        summary:
          "CodeSesh 1.4.3 在 pi-subagents 扩展写入委派转录文件时仍能继续采集 Pi 与 oh-my-pi 会话，并删除了与页面内容重复的标签和说明。",
        direction:
          "Agent 新增自己的文件时，本地 AI 编码历史的采集不应中断；让布局说明页面，把注意力留给会话本身。",
        highlights: [
          {
            title: "Pi 采集不再被子代理文件阻塞",
            description:
              "pi-subagents 扩展生成的委派转录文件不再让每次刷新失败，新的 Pi 与 oh-my-pi 会话会随工作持续出现。",
          },
          {
            title: "减少重复文字",
            description:
              "概览、项目、会话和搜索页面删除了重复标题或顶栏的说明。数量和上限只在有意义时显示，没有费用的消息也不再多出一个 0。",
          },
        ],
      },
      {
        version: "1.4.2",
        date: "2026-10-21",
        title: "连接更安全，不再遗留临时数据库",
        summary:
          "CodeSesh 1.4.2 在刷新定价和多机同步时不再信任已泄露的 eMudhra 证书，并在 codesesh --no-cache 运行结束时删除它创建的临时数据库。",
        direction: "保护承载 AI 编码历史的网络连接与本地文件，运行结束后不留下不再需要的数据。",
        highlights: [
          {
            title: "拒绝已泄露的证书",
            description:
              "定价刷新和通过 HTTPS 进行的 Worker 到 Hub 同步，不再接受私钥已公开的 8 个 eMudhra 中间 CA 签发的证书。旧版本在升级前仍受影响。",
          },
          {
            title: "--no-cache 运行后自动清理",
            description:
              "使用 --no-cache 运行时，退出后会删除临时数据库，启动出错或被取消时也会清理，反复运行不再在临时目录中积累大文件。",
          },
        ],
      },
      {
        version: "1.4.1",
        date: "2026-10-17",
        title: "中文搜索更快，空闲时开销更少",
        summary:
          "CodeSesh 1.4.1 加快大体量本地 AI 编码历史中的中文会话搜索，减少后台扫描与内存保留，并避免慢速请求期间实时更新不断积压。",
        direction: "让历史采集与浏览的开销随实际变化增长，同时保留搜索准确性和记录中的上下文。",
        highlights: [
          {
            title: "减少中文搜索的无关读取",
            description:
              "中文搜索只为填满结果数量所需的会话确认原文，保留精确匹配与排序，避免在大量历史中读取所有命中消息。",
          },
          {
            title: "减少后台重复工作",
            description:
              "Worker 在来源变化后扫描对应 Agent，取代对全部 Agent 的反复轮询。定价刷新跳过已完成的工作，不重写费用未变化的会话，减少 Hub 同步期间的无关开销。",
          },
          {
            title: "活动结束后释放更多缓存",
            description:
              "清理闲置解析状态、过期分页快照与旧统计缓存。慢速实时更新会合并处理，详情刷新失败也不再让未打开会话的缓存持续增长。",
          },
          {
            title: "回放中保留 DeepChat 会话引用",
            description:
              "引用其他 DeepChat 会话的消息会显示引用时保存的标题与会话 ID 文本，让回放保留原始消息中的关联上下文。",
          },
        ],
      },
      {
        version: "1.4.0",
        date: "2026-10-15",
        title: "更清楚地查看用量、项目与会话历史",
        summary:
          "CodeSesh 1.4.0 更新本地 AI 编码历史的浏览体验，提供以 token 用量为核心的 Dashboard、宽屏搜索预览，以及风格统一的项目和会话页面。",
        direction:
          "通过一致的导航和明确的数据标注，让用量与历史活动更容易检查，并区分已记录的数据和估算价值。",
        highlights: [
          {
            title: "集中理解用量变化",
            description:
              "对比当前与上一周期的 token、API 价值和会话数，查看每日 token 构成、模型与 Agent 占比和活跃时段；估算值会明确标注。",
          },
          {
            title: "更方便地查找和回看会话",
            description:
              "宽屏下可随键盘选择预览搜索结果。项目会话按日期排列，子会话保留层级关系，回放中的工具卡片可原地展开。",
          },
          {
            title: "统一导航，改进上手指引",
            description:
              "搜索、项目、书签和偏好设置集中在侧边栏。新版产品站提供交互式预览、更清晰的指南、可复制命令和版本时间线。",
          },
        ],
      },
      {
        version: "1.3.4",
        date: "2026-10-13",
        title: "汇集更多 Agent 历史，更准确地查看用量与费用",
        summary:
          "CodeSesh 1.3.4 将 Qoder、Qoder CN、Gemini CLI、Factory Droid 和 oh-my-pi 纳入本地 AI 编码历史搜索，同时补全会话回放与用量，让费用估算更准确地反映已记录的请求信息。",
        direction:
          "把更多编码工具的历史放到同一个界面，同时清楚区分已记录的活动、估算费用和各来源的支持边界。",
        highlights: [
          {
            title: "统一搜索 19 个 Agent 的历史",
            description:
              "Qoder、Qoder CN、Gemini CLI、Droid 和 oh-my-pi 的会话、工具调用与子 Agent 可以和现有历史一起查找和回放。Droid 提供会话级用量；oh-my-pi 目前支持默认 profile。",
          },
          {
            title: "补全会话中发生的事情",
            description:
              "正确显示 Claude Code workflow 子 Agent 和重命名后的会话。Codex 时间线补全内置网页搜索、工具搜索和图片生成调用，OpenCode 向 V2 迁移期间仍可浏览历史。",
          },
          {
            title: "更准确地理解用量与估算费用",
            description:
              "补全 Antigravity CLI 用量与 Kimi-Cli 子 Agent 用量，避免重复计算可识别的 Codex 分叉回放用量。估算覆盖支持的长上下文与服务档位、一小时缓存写入，并修正模型价格。",
          },
          {
            title: "让历史采集更可靠",
            description:
              "损坏的文本行不再导致整个 JSONL 来源扫描失败。闲置记录不再保留解析状态，临时 git 超时也不会触发整个项目重复读取。升级后首次刷新会重新解析缓存历史，可能需要更长时间。",
          },
        ],
      },
      {
        version: "1.3.3",
        date: "2026-10-11",
        title: "同步更可靠，会话记录更准确",
        summary:
          "CodeSesh 1.3.3 修复可能阻塞 Worker 同步的上传问题，补全 Agent 回复与 token 用量解析，并让 Dashboard 日期与请求指定的时区一致。",
        direction:
          "本地 AI 编码历史应准确保留执行过程与用量，同时让多机器采集中的中断可见、可恢复。",
        highlights: [
          {
            title: "让 Worker 同步继续推进",
            description:
              "含可空字段的上传不再反复校验失败而卡住队列。无法恢复增量内容的会话会显示为缺失，直到收到完整副本。请先升级 Hub，再升级 Worker。",
          },
          {
            title: "准确读取回复、失败与用量",
            description:
              "正确读取 Kimi 文本回复和用量、OpenCode V1 缓存与推理 token，以及 Claude Code 工具失败结果。Codex 推理 token 不再重复计数。",
          },
          {
            title: "找到并查看需要的历史",
            description:
              "搜索可重建缺失索引，并保留父会话引用。Agent 没有近期会话时链接仍可使用，深层工具数据也可以展开查看。",
          },
          {
            title: "按你的时区查看每日统计",
            description:
              "Dashboard 每日统计、迷你图与对比周期按请求指定的时区计算，服务器位于其他时区时也能保持一致。",
          },
        ],
      },
      {
        version: "1.3.2",
        date: "2026-10-10",
        title: "减少重复扫描，更清楚地排查 Worker 问题",
        summary:
          "CodeSesh 1.3.2 避免因 Agent 写入无关数据库数据而重新读取未变化的 AI 编码会话。Worker 日志现在能记录采集何时暂停、恢复或失败，方便排查多机同步问题。",
        direction: "让本地 AI 编码历史采集的开销取决于实际会话变化，并让采集中断有据可查。",
        highlights: [
          {
            title: "跳过未变化的数据库会话",
            description:
              "DeepChat、Cherry Studio、MiniMax Code、OpenCode 和 ZCode 的无关数据库写入不再导致全部会话重新解析。OpenCode 和 ZCode 的子会话变化仍会更新所属父会话历史。",
          },
          {
            title: "追踪 Worker 中断原因",
            description:
              "带时间戳的结构化日志记录连接、暂停、恢复以及请求或扫描失败，并附带 Hub 错误码，便于确认问题发生的时间和原因。",
          },
        ],
      },
      {
        version: "1.3.1",
        date: "2026-10-09",
        title: "缓存更小，实时更新更轻",
        summary:
          "CodeSesh 1.3.1 缩小本地会话缓存，并降低大体量 AI 编码历史下实时更新、Dashboard 统计和 Hub 同步的开销。本版还修复了跨机器的文件筛选，以及 Agent 仍在写入时 codesesh --json 失败的问题。",
        direction:
          "CodeSesh 应能在 Agent 工作时全天开着。磁盘、CPU 和网络开销应随实际变化增长，而不是随整个历史的体量增长。",
        highlights: [
          {
            title: "同样的历史占用更少磁盘",
            description:
              "消息数据改为压缩存储。在一份 11 GB 的真实缓存上，体积降到 8 GB 以内。升级后首次启动会原地转换现有缓存，可能需要数分钟。",
          },
          {
            title: "进行中的会话与 Dashboard 更流畅",
            description:
              "进行中的 Claude Code 和 Codex 会话从上次位置继续解析，Dashboard 和项目统计读取紧凑的用量汇总。浏览器标签页隐藏时暂停更新，回到页面后再统一刷新。",
          },
          {
            title: "Worker 同步流量大幅减少",
            description:
              "Worker 只向 Hub 发送新消息，不再上传整个会话；空闲时的磁盘和 CPU 开销也明显降低。请先升级 Hub，再升级 Worker。",
          },
          {
            title: "筛选与 JSON 输出结果正确",
            description:
              "搜索中的文件和操作类型筛选只匹配会话所在机器的文件活动，响应也快得多。Agent 正在写入时，codesesh --json 也能正常完成。",
          },
        ],
      },
      {
        version: "1.3.0",
        date: "2026-10-07",
        title: "大体量历史搜索更快，多机来源更清楚",
        summary:
          "CodeSesh 1.3.0 在本地 AI 编码历史持续增长时，显著降低会话搜索与实时刷新的开销。Hub 模式下，每个 Worker 展示所在机器与各 Agent 的活动情况；每个受支持的 Agent 也明确声明 CodeSesh 能读取哪些内容。",
        direction:
          "本地历史增长到数 GB 后仍应快速可搜，每个来源都应说明历史来自哪里、包含哪些内容。",
        highlights: [
          {
            title: "以更少开销搜索大体量历史",
            description:
              "搜索按消息建立索引，并跳过内嵌图片。中文检索使用索引，正在进行的长 Codex 会话刷新时不再重读整个文件。",
          },
          {
            title: "本地缓存占用更小",
            description:
              "会话缓存和 Worker 队列在打开时回收空闲空间。升级后首次启动会重建搜索索引，超大缓存可能需要数分钟。",
          },
          {
            title: "看清每个来源属于哪台机器",
            description:
              "Worker 展示主机名、操作系统，以及各 Agent 的会话数与最近活动。可以忽略预期缺失的来源，并按来源节点筛选项目。",
          },
          {
            title: "了解每个 Agent 的支持范围",
            description:
              "能力矩阵列出每个 Agent 是否提供用量、记录成本、工具结果、推理过程和会话树。",
          },
        ],
      },
      {
        version: "1.2.9",
        date: "2026-10-06",
        title: "看清采集进度，找回更多编码历史",
        summary:
          "CodeSesh 1.2.9 展示本机与 Worker 中仍在采集或需要处理的来源，支持读取 Codex 归档及压缩会话，并通过 Antigravity CLI 的部分支持，将更多本地 AI 编码历史纳入搜索与回放。",
        direction:
          "历史浏览应说明已经采集了什么，并在 Agent 归档或压缩文件后继续保留访问能力。接入新来源时，也应明确兼容范围。",
        highlights: [
          {
            title: "了解每台机器的采集状态",
            description:
              "在本机状态面板或 Worker 详情中，按 Agent 查看来源发现、采集进度、完成、来源缺失及错误。",
          },
          {
            title: "读取归档及压缩的 Codex 会话",
            description:
              "查找归档目录或 Zstandard 压缩文件中的历史。压缩及恢复后仍对应同一个会话，避免重复记录。",
          },
          {
            title: "浏览 Antigravity CLI 对话",
            description:
              "读取本地 SQLite 对话与工具调用，结合标题和工作区定位历史。目前为部分支持：不包含 IDE 历史，工具结果和用量未知，消息时间采用会话更新时间。",
          },
        ],
      },
      {
        version: "1.2.8",
        date: "2026-10-05",
        title: "减少 Dashboard 等待，Hub 重启后及时恢复同步",
        summary:
          "CodeSesh 1.2.8 减少 Dashboard 加载活动统计时对无关历史的读取。Hub 重启后，Worker 更快恢复同步，已采集的 AI 编码历史继续保留并等待上传。",
        direction: "历史增长后仍应便于浏览，日常服务重启后应能恢复同步，减少不必要的等待。",
        highlights: [
          {
            title: "减少加载活动统计的读取量",
            description:
              "Dashboard 活跃时段查询通过已有索引读取所选日期范围，跳过无关历史和消息正文，并保留来源与项目筛选。",
          },
          {
            title: "Hub 重启后继续同步",
            description:
              "Worker 不再因上一次 Hub 进程留下的连接状态或固定一分钟的重试间隔而等待。已有配对、已确认进度和待上传历史都会保留。",
          },
          {
            title: "定位启动与 Dashboard 的耗时环节",
            description:
              "更细的耗时日志区分启动阶段与 Dashboard 计算步骤，便于排查大型本地或共享历史库打开缓慢的问题。",
          },
        ],
      },
      {
        version: "1.2.7",
        date: "2026-10-04",
        title: "共享历史完整可见，近期活动随日期更新",
        summary:
          "CodeSesh 1.2.7 让 Hub 无需在本机安装对应 Agent，也能展示已归档和远程会话。默认日期范围持续更新，重新设计的产品站与三语指南帮助你了解并配置本地 AI 编码历史工作流。",
        direction:
          "历史记录应当跨机器持续可用，近期视图应当反映当前工作，配置指南应当让这些工作流更容易上手。",
        highlights: [
          {
            title: "本机未安装 Agent，也能找到历史",
            description:
              "Hub 的项目与 Dashboard 会包含已归档和远程 Agent 会话，不再要求 Hub 所在机器安装对应 Agent。显式 Agent 筛选仍然生效。",
          },
          {
            title: "近期日期范围持续滚动",
            description:
              "默认的 7、14、30、90 天视图随当前本地日期更新，服务器运行多天后也不会停留在启动时的范围。明确设置结束日期的范围保持固定。",
          },
          {
            title: "按三语指南完成实际配置",
            description:
              "英文、中文、日文指南覆盖安装、会话搜索、局域网访问、Hub/Worker 配置、后台服务，以及 token 和费用解读。",
          },
          {
            title: "安装前看清产品能力",
            description:
              "重新设计的产品站将产品预览、支持的 Agent、指南和安装方式组织成更清楚的导览，并提供明暗主题与移动端导航。",
          },
        ],
      },
      {
        version: "1.2.6",
        date: "2026-10-03",
        title: "更快补齐历史，看清重采集进度",
        summary:
          "CodeSesh 1.2.6 减少 Worker 采集和上传 AI 编码历史时的空等。重采集任务现在会说明触发原因，并显示可用的扫描计数，让耗时较长的恢复过程更容易跟进。",
        direction: "多机历史应减少不必要的等待，进度应对应已经保存和确认的工作。",
        highlights: [
          {
            title: "让历史采集与上传持续推进",
            description:
              "历史未扫完时继续扫描，上一条上传确认后立即处理下一条。失败请求仍会等待后重试，待上传内容持续保存在本地。",
          },
          {
            title: "知道重采集为何开始",
            description:
              "任务详情区分手动操作、Hub 数据恢复和 Worker 替换，自动触发的恢复也有清楚的原因。",
          },
          {
            title: "区分扫描进度与上传确认",
            description:
              "有可用上报时显示待完成 Agent 的来源项扫描计数，不将过期或离线上报当作当前进度。只有相关上传得到确认，任务才会完成。",
          },
        ],
      },
      {
        version: "1.2.5",
        date: "2026-10-03",
        title: "让中断恢复的 Worker 继续同步",
        summary:
          "CodeSesh 1.2.5 修复 Hub 在恢复过程中再次变更后，Worker 持续暂停同步的问题。Worker 会核实 Hub 身份、更新恢复状态，并继续上传排队的 AI 编码历史，解决此前重启仍无法恢复的情况。",
        direction:
          "多机器历史同步应能从中断中恢复，同时保留已经采集的内容，并确认数据发往正确的 Hub。",
        highlights: [
          {
            title: "从过期同步状态中恢复",
            description:
              "Hub 再次变更时，Worker 会更新恢复状态，避免反复尝试过期的恢复请求、在 Hub 中持续显示离线。",
          },
          {
            title: "保留排队历史并继续上传",
            description:
              "恢复时保留已排队的会话内容，即使来源日志已不再可用。先前恢复的确认响应丢失、Hub 随后再次变更时，也能继续恢复。",
          },
        ],
      },
      {
        version: "1.2.4",
        date: "2026-10-03",
        title: "找到命中消息，分段阅读长对话",
        summary:
          "CodeSesh 1.2.4 支持在连续中文文本中搜索词语，并从消息搜索结果直接定位到命中消息。长对话分批加载，来源机器更清楚，本地 AI 编码历史增多时，浏览与同步也能减少重复处理。",
        direction:
          "历史不断积累时，搜索和阅读仍应方便。按阅读需要加载内容，保留完整对话，并清楚标明来源。",
        highlights: [
          {
            title: "搜到中文词语，直接打开命中消息",
            description:
              "在较长的中文文本中找到短词，从消息搜索结果跳到首条命中消息。搜索会说明当前范围、时间范围和最多展示 50 个会话的限制，便于进一步筛选。",
          },
          {
            title: "无需先加载全部内容，就能开始阅读长对话",
            description:
              "接近底部时自动加载下一页，失败后可重试，也可选择加载全部消息，同时保留阅读位置。复制 Markdown 和查看收据仍会使用完整对话。",
          },
          {
            title: "确认会话来自哪台机器",
            description:
              "搜索结果标明来源机器，会话详情展示同步状态，并说明复制的恢复命令应在哪里运行，方便回到正确的工作环境。",
          },
          {
            title: "历史增多时减少重复处理",
            description:
              "复用未变消息和已有列表分页，统计仅读取所选会话的数据，并减少 Hub/Worker 同步过程中的临时内存占用。",
          },
        ],
      },
      {
        version: "1.2.3",
        date: "2026-10-01",
        title: "更清楚地回看对话、代码结果与问答",
        summary:
          "CodeSesh 1.2.3 通过清楚的表格、Code Mode 文本与图片、Codex 线程摘录和问题回答，改善本地 AI 编码历史回放。打开旧 Codex 对话也不再改变记录的活动时间。",
        direction: "会话回放应保留对话、工具结果与用户决策，最近活动应反映来源中记录的实际工作。",
        highlights: [
          {
            title: "回看 Codex 线程与已有回答",
            description:
              "查看线程读取结果中的用户消息和最终回复，按需展开更多轮次，并在异步问题旁查看记录的用户回答。",
          },
          {
            title: "查看 Code Mode 输出与源码",
            description:
              "DeepChat、Codex 和 Pi 的 Code Mode 按原顺序展示文本与图片。可展开并复制源码、查看失败详情，以及可用的 Pi 执行信息。",
          },
          {
            title: "表格易读，最近活动准确",
            description:
              "Agent 回复中的 Markdown 表格正常展示，宽表格在消息内滚动。Codex 设置等元数据不再将旧对话移入最近活动，下次扫描会修正已有时间记录。",
          },
        ],
      },
      {
        version: "1.2.2",
        date: "2026-10-01",
        title: "历史增多时，Dashboard 加载减少读取",
        summary:
          "CodeSesh 1.2.2 减少打开大型本地或 Hub 历史库的 Dashboard 和收藏时读取的数据，并完善加载诊断，便于排查仍然缓慢的页面。",
        direction:
          "AI 编码历史不断积累时，日常浏览应仅读取所需数据，加载问题也应有明确的排查依据。",
        highlights: [
          {
            title: "浏览已保存历史时减少读取",
            description:
              "Dashboard 查询通过索引读取会话摘要、用量和活动。收藏仅读取对应的会话，无需读取整个历史库。",
          },
          {
            title: "排查完整的页面加载过程",
            description:
              "加载日志在会话之外也覆盖项目、Dashboard 和收藏。慢查询日志记录各阶段耗时，便于定位本地服务或 Hub 的加载延迟。",
          },
        ],
      },
      {
        version: "1.2.1",
        date: "2026-09-29",
        title: "消息计数变化时，Worker 上传继续进行",
        summary:
          "CodeSesh 1.2.1 修复会话消息计数变化、可回放对话未变时的 Hub/Worker 同步失败。这类更新不再阻塞上传队列。",
        direction:
          "跨机器浏览 AI 编码历史需要可靠的同步：接受有效的会话更新，同时保留已经采集的对话内容。",
        highlights: [
          {
            title: "同步计数，不再阻塞上传",
            description:
              "Hub 现在接受纯元数据更新中的消息计数变化，包括 Codex 新增环境上下文或开发者指令、但未增加可回放消息的情况。",
          },
          {
            title: "保留已有对话内容",
            description: "Hub 保存最新计数时不重写已有消息和搜索内容，保留可用于回放和搜索的对话。",
          },
        ],
      },
      {
        version: "1.2.0",
        date: "2026-09-29",
        title: "在一个界面浏览多台机器的 AI 编码历史",
        summary:
          "CodeSesh 1.2.0 新增可选的自托管 Hub 与 Worker，将多台机器的本地 AI 编码历史汇总到同一个可搜索的 Web UI，同时保留各自的来源身份。",
        direction:
          "工作在不同机器间切换时，历史仍应便于检索。会话发送到哪里由使用者明确配置，采集问题也应清楚可查。",
        highlights: [
          {
            title: "汇总多台机器，按来源浏览",
            description:
              "将 Worker 与自己的 Hub 配对，按来源筛选会话。单机模式继续保留；Worker 会向你选择的 Hub 发送会话正文和元数据。",
          },
          {
            title: "查看采集问题并安排重采集",
            description:
              "查看队列和各 Agent 错误，按 Agent 范围排队重采集，并查阅任务历史。Worker 离线时仍可采集变化，恢复连接后再上传。",
          },
          {
            title: "替换 Worker，保留原有历史",
            description:
              "配对引导覆盖同机、局域网和公网 HTTPS 连接。更换 Worker 时保留归档历史、收藏、别名和项目分组。",
          },
          {
            title: "简化安装与本地数据管理",
            description:
              "新增 curl、Homebrew 和 Scoop 原生安装渠道。数据库、价格缓存和日志统一到 ~/.codesesh/，并引导旧目录迁移。",
          },
        ],
      },
      {
        version: "1.1.1",
        date: "2026-09-27",
        title: "看清会话费用，保存完整收据",
        summary:
          "CodeSesh 1.1.1 为会话收据增加模型和 Token 类别明细，支持将完整收据保存为 PNG。重新打开本地 AI 编码历史时，读取的缓存元数据也更少。",
        direction:
          "会话费用应当便于核对和保存，估算值与缺失明细应明确区分。浏览已保存的历史时，只加载当前视图需要的数据。",
        highlights: [
          {
            title: "查看模型与用量明细",
            description:
              "按模型和供应商查看用量及可用费用，区分未缓存输入、输出、缓存读取与缓存写入。估算费用有明确标记，缺失明细保留为未知。",
          },
          {
            title: "保存完整会话收据",
            description:
              "导出带有 CodeSesh 标识的 PNG，包含整张收据，即使明细超出抽屉可见区域也能完整保存。",
          },
          {
            title: "重新打开历史时减少读取",
            description: "会话列表从精简的展示元数据恢复，不再读取列表无需使用的定价明细。",
          },
        ],
      },
      {
        version: "1.1.0",
        date: "2026-09-26",
        title: "用原生程序浏览本地 AI 编码历史",
        summary:
          "CodeSesh 1.1.0 使用内嵌 Web UI 的原生后端。独立可执行文件无需 Node.js，模型价格在后台刷新，打开已保存的会话不必等待价格下载。",
        direction: "本地 AI 编码历史应该易于运行，打开已保存的工作不应依赖定价服务。",
        highlights: [
          {
            title: "选择独立程序或 npm 启动",
            description:
              "在受支持的 macOS、Linux 和 Windows 系统上使用原生可执行文件，也可以继续运行 npx codesesh。npm 启动器需要 Node.js 22 或更高版本。",
          },
          {
            title: "价格刷新不打断历史浏览",
            description: "模型价格在后台更新，费用估算使用缓存用量重新计算，无需重新读取会话文件。",
          },
          {
            title: "再次打开时复用已有工作",
            description:
              "通过缓存会话元数据、增量扫描和减少快照解码，降低启动时需要重复处理的工作量。",
          },
        ],
      },
      {
        version: "1.0.12",
        date: "2026-09-24",
        title: "升级到 OpenCode V2 后，继续查看会话历史",
        summary:
          "CodeSesh 现在支持基于 2.0.15 版本的 OpenCode V2 历史，同时保留 V1 支持。可以回看对话、思考与工具结果，避免重复计算 fork 复制的历史用量，并在切换数据库后刷新缓存历史。",
        direction:
          "本地 AI 编码工具改变存储格式后，历史记录仍应可查、可读，并保留对话上下文和数据源记录的用量。",
        highlights: [
          {
            title: "搜索与回放 OpenCode V2 会话",
            description:
              "查看已保存的消息、思考、工具结果、子会话与上下文压缩记录，也可以复制恢复命令，回到 OpenCode 继续会话。",
          },
          {
            title: "fork 与子任务用量不重复累计",
            description:
              "会话用量与费用采用 OpenCode 记录的累计值，避免再次计入 fork 复制的历史和子会话用量，明确记录的零费用也保持为零。",
          },
          {
            title: "历史记录跟随所选数据库",
            description:
              "支持选择自定义 OpenCode 数据库，并同步已保存的消息变化。切换数据库路径后，即使所选数据库早于上次扫描，也会重新读取并更新缓存会话。",
          },
        ],
      },
      {
        version: "1.0.11",
        date: "2026-09-21",
        title: "后台任务运行时也能正常退出",
        summary:
          "按 Ctrl+C 退出时，后台刷新和历史补扫现在会正常取消，不再显示误导性的失败信息。CodeSesh 保留已有会话视图，真正的错误仍会报告。",
        direction: "日常操作应有清楚的反馈，让本地 AI 编码历史中的错误提示对应需要处理的问题。",
        highlights: [
          {
            title: "停止后台刷新时不再出现错误堆栈",
            description:
              "在扫描会话或建立搜索索引时关闭 CodeSesh，不再将退出引起的取消误报为会话刷新失败。",
          },
          {
            title: "历史补扫采用一致的取消处理",
            description: "加载较早会话时退出也会正常取消任务，避免将预期的关闭记录为补扫失败。",
          },
        ],
      },
      {
        version: "1.0.10",
        date: "2026-09-21",
        title: "将 MiniMax Code 历史与其他会话一起浏览",
        summary:
          "CodeSesh 现在可以统一查看 MiniMax Code CLI 0.4.12 的本地 AI 编码历史，包含父子会话、思考、工具详情与用量。已保存的消息变化会持续同步，产品站移动端首屏插图也减少了纵向占用。",
        direction:
          "接入本地工具时，应保留其对话结构并反映已保存的变化，让用户能追溯工作过程，也能带着已有上下文继续会话。",
        highlights: [
          {
            title: "查看 MiniMax Code 会话与子任务",
            description:
              "浏览父子对话、查看思考、工具详情与用量，并复制恢复命令，在 MiniMax Code 中继续原有会话。",
          },
          {
            title: "同步已保存的历史变化",
            description:
              "自动刷新会识别 MiniMax Code 的新增消息、修改和删除，目录监听遗漏的写入也能被检测。",
          },
          {
            title: "移动端为内容留出更多空间",
            description: "产品站首屏插图在移动端更矮，为页面内容留出更多可见空间。",
          },
        ],
      },
      {
        version: "1.0.9",
        date: "2026-09-19",
        title: "在同一界面查看 DeepChat 与 Cherry Studio 历史",
        summary:
          "CodeSesh 现在可以将 DeepChat、Cherry Studio 对话与其他本地 AI 编码历史一起浏览。会话布局更易阅读，小额费用清晰可见，Claude Code 刷新时也会移除已停用数据目录中的缓存记录。",
        direction:
          "支持更多本地工具时，应保留各来源的对话结构与用量记录，并清楚说明哪些历史可以查找和回放。",
        highlights: [
          {
            title: "统一浏览 DeepChat 与编码会话",
            description:
              "读取 DeepChat 新版未加密本地数据库中的原生及 ACP 会话，回放消息、查看用量，并随记录变化更新。",
          },
          {
            title: "支持 Cherry Studio Agent 与助手聊天",
            description:
              "查看 Cherry Studio 2.x 的 Agent 会话及其工作目录，按当前选中的分支阅读普通助手聊天，并统计该分支的用量。",
          },
          {
            title: "看清日期、消息与小额费用",
            description:
              "日期分隔与适应较窄屏幕的布局让长对话更易阅读。不足一美分的正数费用显示为 <$0.01，不再显示为 $0.00。",
          },
          {
            title: "查找本地历史的指南",
            description:
              "英文、中文、日文指南说明 Claude Code 与 Codex 记录的位置、搜索和回放方法，以及会话缺失时的排查步骤。",
          },
        ],
      },
      {
        version: "1.0.8",
        date: "2026-09-13",
        title: "看清各模型的 Token 用量占比",
        summary:
          "概览与项目 Dashboard 现在展示所选日期范围内各模型的 Token 总量与占比，包含缓存 Token。导航悬停反馈更加一致，产品站也更新了天体视觉与资源加载方式。",
        direction: "本地 AI 编码历史应让用量对比易于理解，并让每项细分统计遵循用户选择的时间范围。",
        highlights: [
          {
            title: "按模型比较 Token 用量",
            description:
              "在概览与项目 Dashboard 中比较各模型的 Token 总量和百分比，通过指针或键盘查看详情。",
          },
          {
            title: "统计遵循所选日期",
            description: "模型用量与 Dashboard 日期范围保持一致，范围外的会话活动不再计入比较。",
          },
          {
            title: "一致的导航反馈与更轻的加载",
            description:
              "导航使用统一悬停反馈，Agent 介绍页按需加载，产品站资源使用缓存并预加载首页主视觉。",
          },
        ],
      },
      {
        version: "1.0.7",
        date: "2026-09-08",
        title: "活跃时段概览与更稳健的实时同步",
        summary:
          "Overview 概览面板新增活跃时段分布，直观呈现全天不同时段的 AI 交互节奏。实时更新大幅加固断线重连与异常自愈能力，临时不可用的会话详情支持一键重试，自定义会话别名在实时流中得到完整保护。",
        direction:
          "本地编码历史工具不仅要忠实记录会话，更要帮助开发者洞察自己的 AI 协作节奏；而无论本地环境或连接如何波动，实时同步都必须始终稳定自愈。",
        highlights: [
          {
            title: "一日活跃时段分布",
            description:
              "按上午、下午、晚间等时段清晰汇总与 Agent 的交互频次，配合直观的气泡强度图例呈现工作节奏。",
          },
          {
            title: "自愈式实时状态同步",
            description:
              "网络重连或偶发更新异常后自动完成状态恢复，重叠更新后及时刷新统计指标，无需手动刷新页面。",
          },
          {
            title: "会话按需重试与别名保护",
            description:
              "临时读取失败的会话详情可直接重试恢复，自定义设置的会话别名在实时更新推送期间不会被覆盖或丢失。",
          },
        ],
      },
      {
        version: "1.0.6",
        date: "2026-09-05",
        title: "多语言界面与更快的历史分析",
        summary:
          "CodeSesh 正式支持简体中文、英文与日文三语界面并持久化偏好设置。模型定价现已接入 models.dev 自动同步最新标准，全量历史分析与会话层级浏览速度显著提升。",
        direction:
          "本地历史查看器应当以你最熟悉的母语呈现，并在数月高频使用、积累海量 Agent 会话后，依然保持即时响应与准确透明。",
        highlights: [
          {
            title: "原生三语界面支持",
            description:
              "支持在简体中文、英文和日文间自由切换并记住偏好，会话对话原文与代码片段始终保持原始语言。",
          },
          {
            title: "实时同步模型定价",
            description:
              "扫描前自动从 models.dev 获取并缓存最新定价数据，让日益丰富的 Agent 模型用量与花费估算更准更全。",
          },
          {
            title: "全历史分析显著加速",
            description:
              "通过消息用量索引与层级遍历优化，大幅加快 Dashboard 指标加载，大型历史库浏览更流畅。",
          },
        ],
      },
      {
        version: "1.0.5",
        date: "2026-08-31",
        title: "刷新更快，实时状态更可信",
        summary:
          "大型历史库刷新时只更新发生变化的搜索文档，冷会话详情交给后台 Worker 加载。现在也可以从操作菜单把任意会话复制为结构清晰的 Markdown。",
        direction:
          "随着本地历史持续增长，CodeSesh 仍应保持即时响应；扫描进度、会话内容和项目状态也必须始终清楚可信。",
        highlights: [
          {
            title: "复制会话为 Markdown",
            description: "完整对话可以直接带到文档、issue 或其他工具，无需手工重新整理消息结构。",
          },
          {
            title: "只刷新发生变化的内容",
            description: "增量扫描不再重建整份搜索索引，大型历史库的刷新工作量显著减少。",
          },
          {
            title: "保持交互响应",
            description: "冷会话详情移出主线程加载，重新加载期间的会话与项目实时状态也能保持一致。",
          },
        ],
      },
      {
        version: "1.0.4",
        date: "2026-08-24",
        title: "访问更安全，大型历史更稳定",
        summary:
          "本次更新带来完整的日语产品站、受保护的环回 API 访问、失败时保留的最近一次可用扫描结果，并减少大型历史库中的索引与渲染工作。",
        direction:
          "本地优先不仅意味着数据留在设备上，也意味着访问边界明确、失败后可以可靠恢复，而且这些能力不应随数据规模增长而变得难以理解。",
        highlights: [
          {
            title: "完整的日语产品站",
            description: "日语用户可以用自己的语言了解 CodeSesh、本地数据边界与核心使用流程。",
          },
          {
            title: "更严格的本地访问控制",
            description:
              "环回 API 请求需要认证，可信代理部署也必须使用更安全的 host 与 HTTPS 配置。",
          },
          {
            title: "失败时保留可用状态",
            description:
              "扫描中断、Agent 不可用或缓存迁移失败时，不再用不完整状态覆盖已有的可用历史。",
          },
        ],
      },
      {
        version: "1.0.3",
        date: "2026-08-16",
        title: "用量更准确，失败恢复更可靠",
        summary:
          "用量、Token 与成本现在按每条消息发生的时间归属。扫描与缓存失败会被明确呈现，不再看起来像空历史，同时减少了重复解析、查询与渲染。",
        direction:
          "CodeSesh 首先保证历史事实正确，再通过保留事实和消除不必要的重复工作来获得性能。",
        highlights: [
          {
            title: "用量跟随消息时间",
            description: "跨越多天的会话不再把所有 Token 与成本集中计算到某一天。",
          },
          {
            title: "失败保持明确",
            description: "Agent、扫描、缓存与 Web 加载失败不再被伪装成空数据或成功发布。",
          },
          {
            title: "减少重复工作",
            description: "通过缓存元数据、复用查询和局部渲染，降低启动、搜索与实时更新开销。",
          },
        ],
      },
    ],
  },
  ja: {
    meta: {
      title: "CodeSesh 更新履歴 | 製品アップデートと方向性",
      description:
        "CodeSesh の更新履歴で、各リリースの変更点とその意味、ローカル AI コーディング履歴ビューアーの性能、安全性、信頼性に関する方向性を確認できます。",
    },
    navigation: "更新履歴",
    hero: {
      title: "変更点と、その理由を伝える",
      body: "CodeSesh の製品更新履歴では、各リリースの変更点、ローカル AI コーディング履歴にもたらす価値、開発の背景にある製品の方向性を利用者向けの言葉で説明します。",
    },
    latest: {
      label: "最新アップデート",
      title: "コミットではなく、製品の変化を追う。",
      link: "製品更新履歴を読む",
    },
    release: {
      historyLabel: "リリース履歴",
      changed: "主な変更点",
      direction: "製品の方向性",
      details: "技術的なリリース詳細",
    },
    page: {
      eyebrow: "製品の進捗と方向性",
      home: "ホーム",
      breadcrumb: "パンくずリスト",
      latestVersion: "最新バージョン",
      included: "掲載リリース",
      since: "v{version}（{date}）から",
      allReleases: "GitHub ですべてのリリースを見る",
      jump: "バージョンへ移動",
      index: "バージョン一覧",
      latestBadge: "最新",
      expand: "このリリースを表示",
      collapse: "閉じる",
      items: "{count} 件",
      itemsOne: "{count} 件",
    },
    releases: [
      {
        version: "1.6.5",
        date: "2027-01-02",
        title: "Dim マルチチャネル履歴の取り込みと専用ツール表示に対応",
        summary:
          "CodeSesh 1.6.5 では、Dim（dimcode）の安定版・alpha・nightly 各チャネルの SQLite 履歴を読み取り専用で取り込めるようになり、Web コンソール向けの専用ツール表示とサブエージェントツリーを追加しました（対応エージェントは計 22 種）。",
        direction:
          "新しいコーディングエージェントや複数チャネルが登場しても、読み取り専用の正確な解析と分かりやすいツール再生でローカル履歴を一元管理し続けます。",
        highlights: [
          {
            title: "Dim の複数チャネル SQLite 検出と正確なトークン集計（22 エージェント）",
            description:
              "~/.dimcode・~/.dimcode-alpha・~/.dimcode-nightly 配下の SQLite ストア（および DIMCODE_HOME 指定先）を自動検出し、複数スキーマ世代のイベント・ストリーム記録を復元します。推論トークンと出力トークンの重複計上を防ぎつつ、サブエージェントのツリー構造も再現します。",
          },
          {
            title: "Web コンソールに Dim アイコンと専用ツール表示を追加",
            description:
              "シェル実行の終了コードや所要時間、行番号を除いたコード閲覧と構造化 diff、検索、ask_user の応答、JavaScript 実行、サブエージェント連携、ブラウザ・Web ツールなどを読みやすく表示します。",
          },
        ],
      },
      {
        version: "1.6.4",
        date: "2027-01-02",
        title: "多言語テキストに data: が含まれる際の索引書き込みクラッシュを修正",
        summary:
          "CodeSesh 1.6.4 では、1.6.3 の検索テキスト整形処理で発生していた UTF-8 文字境界のパニックを修正しました。日本語・中国語・三点リーダーなどのマルチバイト文字の近くに data: が現れた際に書き込みスレッドが停止し、Hub やリモート Worker が HTTP 503 でオフラインになる問題を防ぎます。",
        direction:
          "どの言語や文字が混在する会話ログであっても、ローカル索引の更新と複数マシン間の Hub/Worker 同期を途切れさせず安定稼働させていきます。",
        highlights: [
          {
            title: "Base64 除去時の安全な UTF-8 バイト走査",
            description:
              "検索索引向けの ;base64, 検出を固定バイト位置での文字列スライスからバイト列ウィンドウ検索へ改め、data: の周囲に日本語・中国語・記号・絵文字があってもパニックしないようにしました。",
          },
          {
            title: "ローカル更新と Worker 同期の安定性を維持",
            description:
              "書き込みスレッドの異常終了を防ぐことで、ローカル収集やリモート Worker の接続・送信が継続してオンラインに保たれます。マルチバイト境界の全オフセットを網羅する回帰テストも追加しました。",
          },
        ],
      },
      {
        version: "1.6.3",
        date: "2027-01-02",
        title: "全体的な高速化、キャッシュ軽量化、主要エージェントの探索・解析強化",
        summary:
          "CodeSesh 1.6.3 では、バックグラウンドの差分スキャン、Web コンソールの描画、SQLite 検索、CLI/MCP や利用量レポートの起動、Worker-Hub 同期までを一貫して高速化しました。大きなインライン画像を収集時に取り除き、既存キャッシュも中断再開可能な一度きりの整理で軽量化するとともに、Claude Code・Factory Droid・Kimi-Code・Pi・DSH の探索範囲と集計精度を引き上げています。",
        direction:
          "会話履歴が増えてもディスク容量・起動時間・閲覧の軽快さを保ち続けながら、進化する各エージェントの保存形式や使用量仕様へ着実に追随していきます。",
        highlights: [
          {
            title: "スキャン・検索・CLI 起動・Worker 同期をまとめて高速化",
            description:
              "複数ページにわたるバックフィル時の再解析ループや、Cursor・OpenCode・DeepChat・Antigravity・Pi・Grok の無駄な再走査を解消しました。新しい SQLite インデックス、価格キャッシュのストリーミング読込、読み取り専用の CLI/MCP 高速経路、期間絞り込み対応の利用量集計、ストリーミング Zstd、滞留に強い SSE、適応的な Worker バッチ送信で日常操作の待ち時間を減らしています。",
          },
          {
            title: "長いセッションの操作を滑らかに保ち、ブラウザメモリを上限管理",
            description:
              "セッション内検索、コードハイライト、ツール開閉、長大セッションのスクロール、タイムライン描画、ライブ更新時の不要な再計算とレイアウト負荷を抑えました。追記時の差分反映、効果音の遅延読み込み、直リンク起動の並列化に加え、非アクティブなキャッシュ詳細のメモリ上限を設けてタブ肥大化を防ぎます。",
          },
          {
            title: "巨大なインライン画像を除外し、既存キャッシュを一度だけ自動整理",
            description:
              "新規収集や Hub 受信時に大きなインライン Base64 画像データを取り除き、画像メタデータや外部・ファイル参照は保持します。アップグレード時には中断しても再開できる一度きりの整理とコンパクションを実行し、過去の画像データや旧メタデータが占めていた容量を安全に回収します。",
          },
          {
            title: "Claude Code・Droid・Kimi-Code・Pi・DSH の対応範囲と精度を拡充",
            description:
              "Claude Code は複数設定ルート・XDG・macOS Desktop セッションの自動探索とキャッシュ階層・advisor 呼び出しの計上に対応しました。Factory Droid は ~/.factory/projects と turn figures 集計を取り込み、Kimi-Code はサブエージェントのツリー化と forkedFrom 連携・注入プロンプト判別を追加、Pi はプロバイダ実測コストの優先、DSH は parentSessionId と平文ログ優先に対応しています。",
          },
        ],
      },
      {
        version: "1.6.2",
        date: "2026-12-30",
        title: "見通しのよい Worker ペアリング、Solid 2 移行、誤検知解消とガイド拡充",
        summary:
          "CodeSesh 1.6.2 では、接続トポロジー図やマスク表示・更新時失効を備えた Worker ペアリング刷新と不要な失効ノードの削除に対応しました。Web コンソールを React から Solid 2 へ全面移行してクライアントをスリム化し、一時的な空ソースによる誤警告を解消するとともに、4 つのエージェント向け新ガイドとモバイル初期表示の高速化を届けています。",
        direction:
          "複数マシン間の同期設定を迷わず安全に運用できるようにしつつ、ローカルコンソールの軽快さと各エージェント向け実用ガイドの充実を続けていきます。",
        highlights: [
          {
            title: "Worker ペアリング画面を刷新し、トークン管理を安全に",
            description:
              "接続方式と起動モードを一覧できるセグメント切替へ改め、ローカル・LAN/Tailscale プライベート網・公開 HTTPS の構成図を画面内に表示します。ワンタイムトークンは既定でマスクされ、そのままコピーや更新時の旧トークン自動失効が行え、古いペアリングファイルの自動整理で重複ノード作成も防ぎます。",
          },
          {
            title: "履歴のない失効ノードを削除可能にし、空ソースの誤警告を解消",
            description:
              "アーカイブ履歴を持たない失効済みリモートノードを分けて表示し、アクティブなノードや保存済み履歴を守りながら安全に削除できるようになりました。また、履歴が空のまま消えた一時ソースで欠落警告を出さないようにし、実際に収集済み履歴が失われたときだけ即座に通知します。",
          },
          {
            title: "ローカル Web コンソールを Solid 2 へ全面移行",
            description:
              "Web UI を React から Solid 2 へ移行して React 関連の実行時依存を取り除きました。ページ追加読み込み時の表示モデル再構築を抑えながら、長い会話でのスクロール位置維持やダイアログのフォーカス制御もそのまま保っています。",
          },
          {
            title: "4 つのエージェントガイドを追加し、モバイル表示と OGP を改善",
            description:
              "Antigravity、Pi、Factory Droid、Kimi CLI の日・英・中ガイドを新設し、OpenCode・Codex・コスト管理ガイドも掘り下げました。モバイルではデスクトップ向けエフェクトを省いて初期描画を早め、各言語・各ガイド別の OGP 画像と 301 リダイレクトも整えています。",
          },
        ],
      },
      {
        version: "1.6.1",
        date: "2026-12-26",
        title: "Pi Roam 対応、大規模履歴の全面高速化、快適なスクロールと検索体験",
        summary:
          "CodeSesh 1.6.1 では Widget 表示を備えた Pi Roam の読み取り専用サポート（対応エージェントは計 21 種）を追加しました。SQLite 検索、CLI/MCP の差分更新、バックグラウンド監視、Zstd 圧縮による Worker-Hub 同期、長大セッションの描画とページ内検索をまとめて高速化し、控えめな数値アニメーション、検索位置を示すオーバーレイスクロールバー、紙とクリップの効果音、軽量化した製品サイトと新しい Claude Code ガイドも届けています。",
        direction:
          "ローカルの会話ログが数千件・数 GB 規模へ増えても起動・監視・同期・閲覧の軽快さを保ちつつ、対応エージェントの広がりと長いセッションの見通しやすさを両立していきます。",
        highlights: [
          {
            title: "Pi Roam セッション対応と Widget の構造化再生（21 エージェント）",
            description:
              "macOS・Linux・Windows で複数インスタンスの Pi Roam SQLite 履歴を読み取り専用で検出し、フォーク元の重複計上を避けながらサブエージェントを紐付けます。Widget の名称や HTML も復元し、送信イベントや状態変化をセッション再生上で見やすく確認できます。",
          },
          {
            title: "検索、CLI/MCP の差分更新、Zstd 圧縮による Hub 同期を高速化",
            description:
              "SQLite インデックスとクエリ計画の最適化でファイル検索・複数語検索・CLI ページ取得を高速化しました。CLI や MCP は既存指紋を再利用して変更分のみ再解析し、ファイル監視の起動軽量化とメモリ解放、Worker の Zstd 圧縮バッチ送信と途中切断からの回復にも対応しています。",
          },
          {
            title: "長大セッションを軽快に保ち、軌道マーカー付きスクロールバーを追加",
            description:
              "目的メッセージ周辺のピンポイント取得、ETag 検証、遅延評価による高速なセッション内検索、不要な SSE 再同期やスクロール飛びの解消で大きな会話も滑らかに扱えます。KPI の控えめな数値遷移、検索一致を軌道上に示すオーバーレイスクロールバー、レシートとブックマーク向けの紙・クリップ効果音も備えました。",
          },
          {
            title: "製品サイトの軽量化と Claude Code ガイドの拡充",
            description:
              "共有プレビュー画像の圧縮、外部スタイルシート化、共通アイコンスプライトによってページ転送量を削減し、Claude Code のセッション再生とトークン・コスト管理を解説する日・英・中の新ガイドを追加しました。",
          },
        ],
      },
      {
        version: "1.6.0",
        date: "2026-12-21",
        title: "CLI 利用量レポート、7 エージェントの解析強化、高速化と WCAG 2.2 対応",
        summary:
          "CodeSesh 1.6.0 では、ターミナルからトークンとコストを集計できる codesesh usage コマンドを追加し、7 つのエージェントでツール・推論・画像・サブセッションの再現精度を引き上げました。検索や並列スキャン、モデル別集計、Hub の差分同期を高速化しつつ展開・アップロード量の上限保護を導入し、Web UI も整理されたレイアウトと WCAG 2.2 準拠のアクセシビリティへ磨き上げています。",
        direction:
          "履歴が増えても軽快かつ安全に扱え、どのエージェントのセッションも細部まで正確に振り返れる環境を、ターミナルとブラウザの両面から育てていきます。",
        highlights: [
          {
            title: "ターミナルで日次・週次・月次・セッション別の利用量を確認",
            description:
              "サーバーを起動せずに codesesh usage で Web ダッシュボードと同じ基準のトークン・コスト表や JSON を出力できます。モデル別の内訳表示、タイムゾーン指定、エージェント・プロジェクト・期間での絞り込みにも対応しました。",
          },
          {
            title: "7 つのコーディングエージェントで履歴の再現性を向上",
            description:
              "Codex の非同期ツールやバックグラウンド PTY・マルチエージェント発言、Antigravity の推論とエラー通知、Grok のサブエージェント紐付けと巻き戻し統計、Pi の文脈編集・画像・codemode、OpenCode V2 のパート本文、DeepChat の画像と子セッションに対応し、T3 ラッパーや合成ゼロ使用量の誤計上も整理しました。",
          },
          {
            title: "検索・スキャン・モデル絞り込みを高速化し、同期と展開を保護",
            description:
              "全文・日本語検索の重複走査を省き、モデル別インデックスと並列バッチスキャン、Hub の差分コミットで応答を軽快にしました。Zstd のストリーミング展開や Hub 受信チャンクには明確な上限を設け、異常データによるメモリ・ディスク圧迫を防ぎます。",
          },
          {
            title: "見通しのよいレイアウト、控えめな効果音、WCAG 2.2 アクセシビリティ",
            description:
              "料金・ノード・検索・セッション各パネルの枠線を整理し、メニューの自動反転や空状態モーション、オン/オフ可能な Web Audio 効果音を追加しました。ライトモードのコントラストを WCAG AA へ調整し、一貫したフォーカスリング、モバイルトレイのフォーカストラップ、単一キーショートカットの切り替えにも対応しています。",
          },
        ],
      },
      {
        version: "1.5.5",
        date: "2026-12-11",
        title: "読み取り専用 CLI 検索、ローカル MCP サーバー、即時コマンドパレット",
        summary:
          "CodeSesh 1.5.5 では、ターミナルや AI エージェントから履歴を直接参照できる読み取り専用コマンド（search / show）とローカル stdio MCP サーバーを追加しました。さらに Cmd/Ctrl+K をライブプレビュー付きのコマンドパレットへ刷新し、ダッシュボードの拡充、セッション上部バーの省スペース化、省略表示の改善、SQLite WAL サイズ抑制とサービス状態の JSON 出力にも対応しています。",
        direction:
          "ブラウザでもターミナルでも AI コーディングエージェントの中からでも、元の履歴を一切書き換えずに必要な過去セッションへすぐ辿り着ける体験を広げていきます。",
        highlights: [
          {
            title: "読み取り専用 CLI クエリとローカル stdio MCP サーバー",
            description:
              "シェルから codesesh search / codesesh show でローカル履歴を検索・閲覧できるほか、codesesh mcp を通じて AI コーディングエージェントからセッション検索、内容取得、プロジェクト一覧、ファイル変更履歴を安全に参照できます。",
          },
          {
            title: "ライブプレビュー付きのフローティング・コマンドパレット",
            description:
              "Web UI のどこからでも Cmd/Ctrl+K で画面を切り替えずにリアルタイム検索できます。入力前は最近のセッション・ブックマーク・クイック移動を表示し、デスクトップでは右側にプレビューを確認でき、Shift+Enter で詳細検索へ進めます。",
          },
          {
            title: "ダッシュボードの充実、コンパクトなセッションヘッダーと表示改善",
            description:
              "ダッシュボードに最近のセッション一覧と検索へ絞り込める作業タイプ別の内訳を追加し、料金設定ボタンを独立させました。セッション詳細は統計と Markdown 出力をスリムな上部バーへ統合し、長いパスやモデル名、パンくずの省略表示も読みやすく整えています。",
          },
          {
            title: "SQLite WAL の肥大化抑制、Git 呼び出し削減、JSON ステータス出力",
            description:
              "チェックポイント後に SQLite の WAL ファイルを 8 MiB 以内へ切り詰めてディスク消費を抑え、プロジェクト検出時の不要な Git 起動を削減しました。codesesh hub / worker status --json によりスクリプトからの状態監視も確実に行えます。",
          },
        ],
      },
      {
        version: "1.5.4",
        date: "2026-12-04",
        title: "モバイル PWA 対応、Tailscale マルチホスト接続、表示の高速化と安定化",
        summary:
          "CodeSesh 1.5.4 では、フローティングボトムナビゲーションとインストール可能な PWA シェルを備えたモバイル向け Web UI を追加しました。さらにカンマ区切りの複数 --host バインド、Tailscale リモートアクセス、プライベート網向けの --no-auth オプションに対応し、バックエンド応答・転送サイズ・レイアウトシフトも大幅に改善しています。",
        direction:
          "デスクトップでも手元のスマートフォンからプライベートネットワーク経由でも、ローカル AI コーディング履歴を軽快かつ揺れのない画面で振り返れる体験を目指します。",
        highlights: [
          {
            title: "フローティングドックと PWA シェルによるモバイル Web UI",
            description:
              "モバイル画面ではスクロールに応じてコンパクトに折りたたまれるボトムドックから検索・ダッシュボード・プロジェクト・ブックマークへ素早く移動できます。セッション詳細にも移動・フィルタ・ファイル・ページ内検索の専用ドック、スクロール位置復元、テーマ連動の PWA シェルを備えました。",
          },
          {
            title: "複数 --host バインド、Tailscale 対応、--no-auth オプション",
            description:
              "ループバック・LAN・Tailscale MagicDNS アドレスを 1 回の起動でまとめてバインドでき、Worker のローカル接続チェックも Tailscale の 100.64.0.0/10 を許可します。信頼できるプライベート網や認証付きリバースプロキシ配下では --no-auth でブラウザのトークン認証を明示的に無効化でき、3 言語の Tailscale ガイドも追加しました。",
          },
          {
            title: "API 遅延・転送量・フロントエンドバンドルを削減",
            description:
              "コンパクトなコスト集計、スナップショット索引キャッシュ、読み込み前 ETag 304、ゼロコピーストリーミングによりバックエンド処理を高速化。フロントエンドも不要な全件取得の遅延、軽量ポップオーバー化、初期表示後の SSE 接続とリビジョン照合で初回表示と再読み込みを軽くしました。",
          },
          {
            title: "コンソールと製品サイトのレイアウトシフトを解消",
            description:
              "スクロールバー幅の固定、ローディングスケルトンとフォールバックフォントの整合、ボタン幅の固定、非同期通知のフローティング化、JPEG EXIF 向き対応のインライン画像サイズ予約、日次トークングラフ上部の見切れ修正により、読み込みや操作時のガタつきを抑えました。",
          },
        ],
      },
      {
        version: "1.5.3",
        date: "2026-11-29",
        title: "バックグラウンド監視と増分スキャンを軽量化し、対応ガイドを拡充",
        summary:
          "CodeSesh 1.5.3 では、アクティブ監視対象のインデックス化、ソース指紋の SQLite 増分永続化、ローカル Git 設定の直接読み取り、アクティブ会話チェックポイントの拡充により、macOS の待機時監視負荷と不要な再スキャンを削減しました。製品サイトには Cursor・OpenCode・Gemini CLI の履歴ガイドも追加しています。",
        direction:
          "会話ログや SQLite データベースが数千件規模に増えても、ローカル AI コーディング履歴の収集と再起動後の同期を静かで軽快に保ち続けます。",
        highlights: [
          {
            title: "macOS ファイル監視の待機 CPU 負荷を低減",
            description:
              "監視ルートをキャッシュし、直近で更新されたファイルと休止中の SQLite 履歴を分けて追跡することで、2 秒ごとの全件走査を解消しました。休止中のデータベース巡回を緩やかにしつつ、変化した Antigravity 会話 DB は即座に高頻度追跡へ昇格します。",
          },
          {
            title: "増分ソース指紋で無駄な再解析を回避",
            description:
              "ファイル・セッション単位の指紋を専用の SQLite テーブルへ移行して差分更新し、再起動や権限変更でも Unix ファイルスタンプが失効しないようにしました。変更のない SQLite ソースは再起動時にスキップされ、Claude Code と Codex の進行中チェックポイント保持数も増えています。",
          },
          {
            title: "ローカル Git 直接解決と新しいエージェント別ガイド",
            description:
              "標準的なローカル Git 設定を直接読み取ってサブプロセス起動を減らし、Antigravity のライブ更新ではサマリー差分のみを対象に再読み込みします。あわせて Cursor・OpenCode・Gemini CLI のセッション履歴ガイドを英・中・日で公開しました。",
          },
        ],
      },
      {
        version: "1.5.2",
        date: "2026-11-27",
        title: "Antigravity ツール再生を明瞭化し、監視負荷を低減",
        summary:
          "CodeSesh 1.5.2 では、Antigravity の組み込みツールと MCP ツールに実際の実行ステータスと構造化された入出力表示を追加し、サブエージェントの子セッション連携にも対応しました。あわせてプロファイル監視の対象を絞り込んで不要な再スキャンを防ぎ、製品サイトのヒーローとフッターも刷新しています。",
        direction:
          "対応するすべてのエージェントのセッション履歴を推測なしで読み返せるようにしつつ、ディスク書き込みが多い環境でもバックグラウンド収集を静かに保ちます。",
        highlights: [
          {
            title: "Antigravity のツール状態と構造化表示を改善",
            description:
              "実行中・完了・エラーのステータスを不明のままにせず正しく反映し、組み込みツールや MCP 呼び出しの入出力を構造化して表示します。タイムスタンプ層を取り除き、失敗や未確定の編集でも要求内容と実行結果を分けて確認できます。",
          },
          {
            title: "サブエージェント連携とファイル活動を補完",
            description:
              "invoke_subagent で起動された子セッションを親セッションからたどれるようになり、ファイル閲覧・編集・作成もファイル活動に集計されます。未対応ステップがないセッションでは部分インポート通知を出さなくなりました。",
          },
          {
            title: "Antigravity プロファイル監視の無駄な再スキャンを削減",
            description:
              "更新頻度の高い brain や log ディレクトリを含めて再帰監視するのをやめ、各プロファイルの会話データベースと履歴ファイルだけを動的に監視することで、バックグラウンド負荷を抑えています。",
          },
        ],
      },
      {
        version: "1.5.1",
        date: "2026-11-24",
        title: "読み込みを高速化し、キャッシュとバックグラウンド同期を軽量化",
        summary:
          "CodeSesh 1.5.1 では、大きなローカル AI コーディング履歴の読み込み・検索・集計表示を高速化し、キャッシュ内のメッセージ本文を圧縮してディスク使用量を抑えました。Worker から Hub への同期通信やサービスログのノイズも減らし、Kimi セッションのメッセージ件数を修正するとともに、Claude Code と Codex の履歴ガイドを追加しています。",
        direction:
          "数か月分のセッションや複数マシンの同期が積み重なっても、ローカルの AI コーディング履歴を軽快・省容量・静かに保ち続けます。",
        highlights: [
          {
            title: "検索・分析・ページ読み込みを高速化",
            description:
              "メッセージ参照インデックスと範囲指定のコスト集計により、大きな履歴でも検索・ファイル活動・Dashboard・プロジェクト一覧が速く応答します。事前圧縮アセット、zstd API 圧縮、設定のインライン読み込み、言語パックの遅延読み込みで転送量も削減しました。",
          },
          {
            title: "キャッシュのディスク使用量を削減",
            description:
              "保存済みのメッセージ本文をテーブル再構築なしで中断再開可能なバッチにより zstd 圧縮し、料金未対応モデルの確認も部分インデックスでメタデータ全件走査を省きます。",
          },
          {
            title: "Worker 同期とサービスログを整理",
            description:
              "小さなセッション更新を 1 回のコミット要求にインライン化して往復を減らしつつ、旧 Worker との互換性を維持しました。高速な定期通信は debug ログに移し、同一のスキャンエラーを間引き、5 MiB を超えたサービスログは自動ローテーションします。",
          },
          {
            title: "Kimi のメッセージ件数修正と履歴ガイド追加",
            description:
              "キャッシュ済みの Kimi セッションを再解析し、件数が 0 ではなく実際のメッセージ数になるよう修正しました。製品サイトには Claude Code と Codex のセッション履歴を調べる専用ガイドも追加しています。",
          },
        ],
      },
      {
        version: "1.5.0",
        date: "2026-11-20",
        title: "セッション内を検索し、検索結果にすぐ戻る",
        summary:
          "CodeSesh 1.5.0 では、1 つの AI コーディングセッションの中を検索し、親セッションと子セッションを行き来できます。セッションを開いた後もブラウザの「戻る」で同じグローバル検索結果に戻れます。コードの識別子が見つけやすくなり、セッションを Markdown ファイルとして書き出せます。長いセッションや大量の履歴、常時稼働する Hub と Worker の重複処理も減りました。",
        direction:
          "あいまいな記憶から目的のメッセージまでを短くし、プロジェクトやマシンをまたいで履歴が増えてもローカルで快適に使えるようにします。",
        highlights: [
          {
            title: "セッション内を検索",
            description:
              "f キーで開いているセッションを検索します。折りたたまれたツール出力、推論、計画、まだ読み込んでいないメッセージも対象です。Enter で一致箇所を順に移動し、該当するカードは自動で開きます。子セッションから親に戻れ、親にはすべての子セッションが並びます。",
          },
          {
            title: "検索結果を保ち、名前でコードを探す",
            description:
              "検索語とフィルターは URL に残るため、セッションを開いた後も「戻る」で結果一覧に戻れます。コードやツール出力の一致箇所も強調表示され、auth で検索すると useAuth や auth_token も見つかります。",
          },
          {
            title: "Markdown でセッションを再利用",
            description:
              "1 件のメッセージをコピーしたり、セッション全体を .md ファイルとしてダウンロードしたりできます。コードブロックには言語名とコピーボタンが付き、明示的な Web リンクは新しいタブで開きます。リモート画像は引き続きブロックします。",
          },
          {
            title: "プロジェクトの並べ替えとグラフからの絞り込み",
            description:
              "すべてのプロジェクトを最新のアクティビティ、セッション数、コストで並べ替えられます。Dashboard で日付、Agent、モデルをクリックすると範囲を絞り込め、料金設定のドロワーからいつでもモデル料金を更新できます。",
          },
        ],
      },
      {
        version: "1.4.7",
        date: "2026-11-17",
        title: "モデル料金を設定し、Antigravity Desktop の履歴も検索",
        summary:
          "CodeSesh 1.4.7 では、モデルの別名や未登録モデルに料金を設定できます。Antigravity Desktop の会話もローカルの AI コーディング履歴に加わり、worktree がなくなった後もプロジェクトの情報を保持します。未対応の使用量を集計している間も料金ルールを管理できます。",
        direction:
          "カタログのモデルと独自ゲートウェイの両方で費用を見積もれるようにし、セッションに記録されたプロジェクトと時刻の情報を保ちます。",
        highlights: [
          {
            title: "使っているモデルに料金を設定",
            description:
              "モデルの別名をカタログのモデルに対応付けるか、トークン単価を入力できます。無料モデルはゼロに設定できます。単体モードでも Hub モードでも、元の履歴を再スキャンせずに保存済みの推定費用を再計算し、キャッシュを消去してもルールを保持します。",
          },
          {
            title: "集計を待たずに料金ルールを管理",
            description:
              "保存済みのルールは、料金未対応モデルの統計とは別に読み込みます。バックグラウンド集計では待機中、更新中、失敗、確定した結果を区別し、大量の履歴に対するクエリでもメタデータの重複処理を減らしました。",
          },
          {
            title: "Antigravity Desktop の会話を検索",
            description:
              "新しい SQLite 形式の会話を自動検出し、ほかの Agent と一緒に、記録されたツール、使用量、子セッションを閲覧できます。Desktop と CLI の履歴は分けて扱います。旧 .pb 形式は引き続き未対応です。",
          },
          {
            title: "プロジェクトと日時を確認",
            description:
              "ディレクトリがなくなっても、Codex と Grok のセッションは記録済みの Git remote からプロジェクトを復元できます。T3 の Antigravity セッションも本来のプロジェクトに分類し、メッセージ、更新時刻、スレッドのターン、レシートにはローカルの年月日と時刻を表示します。",
          },
        ],
      },
      {
        version: "1.4.6",
        date: "2026-11-14",
        title: "ツール結果とタスクの経緯をより詳しく",
        summary:
          "CodeSesh 1.4.6 は、記録済みのツール出力、エラー、委任タスクの文脈をセッション再生に反映します。T3 Code が隔離した Antigravity 履歴を収集し、Pi に記録された fork と clone の関係も復元します。",
        direction:
          "ローカルの AI コーディング履歴で実際の経緯を確認できるように、依頼、記録済みの結果、タスクの関係を残し、根拠のない内容は不明のままにします。",
        highlights: [
          {
            title: "記録された出力とエラーを確認",
            description:
              "対象エージェントのツールカードで、コードのエスケープ、ファイル内容、編集失敗、読み取り範囲、終了コード、切り詰め情報を保持します。依頼した変更と記録済みの結果を区別し、元の入力も確認できます。",
          },
          {
            title: "委任した作業を文脈とともにたどる",
            description:
              "より多くのタスクカードで依頼と返信の全文、記録済みの回答、ToDo の状態を表示します。DeepChat の子タスク結果は読みやすくなり、OpenCode のタスクリンクから子セッションへ移動できます。Grok のバックグラウンド起動受付はタスク結果と分けて表示します。",
          },
          {
            title: "T3 Code 経由の Antigravity 履歴を見つける",
            description:
              "隔離された Antigravity ACP プロファイルを CLI 履歴と同じエージェントにまとめます。記録済みのワークスペース情報からプロジェクトを選び、確認できたツールのテキスト、明示的なエラー、子エージェント名を再生に残します。",
          },
          {
            title: "Pi の結果とセッションの派生関係を保持",
            description:
              "Pi のカードに書き込んだ内容、Agent の返信、実行情報を残します。元の fork・clone 記録から親子セッションを関連付け、親の記録が変わると関係を更新します。分岐したセッションを委任タスクとしては扱いません。",
          },
        ],
      },
      {
        version: "1.4.5",
        date: "2026-11-11",
        title: "ツールの状態とセッション構造をわかりやすく",
        summary:
          "CodeSesh 1.4.5 は、ツールの結果と承認待ちの計画をより正確に表示します。更新に失敗しても読み込み済みのセッションを表示し続け、検索やサブセッションもたどりやすくなりました。",
        direction:
          "ローカルの AI コーディング履歴をエージェントの記録に忠実に保ち、収集やライブ更新が続いても読みやすくします。",
        highlights: [
          {
            title: "元の記録に基づくツールと計画の状態",
            description:
              "空の結果でもツール呼び出しが完了し、Kimi の失敗を正しく認識します。以前のターンで未完了の呼び出しは不明となり、承認の記録がない計画は承認待ちのままです。Codex の計画は提案されたターンに残ります。",
          },
          {
            title: "更新に失敗しても読み続けられる",
            description:
              "バックグラウンド更新に失敗しても、開いているセッションは消えません。全メッセージの読み込みはページ取得に失敗すると停止し、完全なセッション一覧が更新中に不完全と表示されることもなくなりました。",
          },
          {
            title: "検索とサブセッションをたどりやすく",
            description:
              "Esc ボタンをクリックして検索を終了でき、セッションツリーにはサブセッション数とインデントガイドが表示されます。メニューボタンのスタイルもすべての言語で統一しました。",
          },
          {
            title: "複数マシンの収集状態を正確に表示",
            description:
              "Worker は接続中や復旧中の状態を表示し、収集中の履歴を完了扱いにしません。Worker が応答しない場合は、送信済みの再スキャンも取り消せます。",
          },
        ],
      },
      {
        version: "1.4.4",
        date: "2026-11-03",
        title: "再接続後の同期がより速く",
        summary:
          "CodeSesh 1.4.4 は、ライブ接続が切れた後に Web UI がより早く同期を取り戻します。セッションの更新はセッションを開いた記録に含まれなくなり、製品サイトのフォントのダウンロード量も減りました。",
        direction:
          "バックグラウンドでセッションが変わり続けても、ローカルの AI コーディング履歴を快適に閲覧でき、その快適さを測るログも正確に保ちます。",
        highlights: [
          {
            title: "再接続後の同期を短縮",
            description:
              "ライブ接続が戻ると、CodeSesh はセッションとページの他のデータを同時に更新し、重複したリクエストを省くため、同期中の表示が早く消えます。",
          },
          {
            title: "正確なセッションを開いた記録",
            description:
              "開いているセッションへの更新はリフレッシュとして記録され、開いた回数と所要時間は実際に開いたセッションだけを反映します。",
          },
          {
            title: "軽くなった製品サイト",
            description:
              "製品サイトはページで使う文字だけのフォントを読み込み、ページあたりのフォントデータを約 44% 削減しました。",
          },
        ],
      },
      {
        version: "1.4.3",
        date: "2026-10-25",
        title: "Pi の履歴を継続して同期、すっきりした画面に",
        summary:
          "CodeSesh 1.4.3 は、pi-subagents 拡張が委任トランスクリプトを書き込んでも Pi と oh-my-pi のセッションを収集し続けます。ページの内容と重複するラベルや説明も削除しました。",
        direction:
          "エージェントが独自のファイルを追加しても AI コーディング履歴の収集を止めず、レイアウトでページを説明してセッションそのものに集中できるようにします。",
        highlights: [
          {
            title: "サブエージェントのファイルで Pi の収集が止まらない",
            description:
              "pi-subagents 拡張の委任トランスクリプトがあっても更新が毎回失敗することはなくなり、新しい Pi と oh-my-pi のセッションが作業に合わせて表示され続けます。",
          },
          {
            title: "重複する文字を削減",
            description:
              "概要、プロジェクト、セッション、検索の各ページで、タイトルやページバーを繰り返す説明を削除しました。件数や上限は意味があるときだけ表示し、コストのないメッセージに余分な 0 も表示されません。",
          },
        ],
      },
      {
        version: "1.4.2",
        date: "2026-10-21",
        title: "より安全な接続と、一時データベースの確実な削除",
        summary:
          "CodeSesh 1.4.2 は、料金情報の更新と複数マシン間の同期で、漏えいした eMudhra 証明書を信頼しないようにしました。codesesh --no-cache で作成した一時データベースも、実行の終了時に削除します。",
        direction:
          "AI コーディング履歴を運ぶ通信とローカルファイルを守り、実行後に不要なデータを残さないようにします。",
        highlights: [
          {
            title: "漏えいした証明書を拒否",
            description:
              "料金情報の更新と HTTPS 経由の Worker から Hub への同期で、秘密鍵が公開された 8 つの eMudhra 中間 CA が発行した証明書を受け付けません。以前のバージョンは、アップグレードするまで影響を受けます。",
          },
          {
            title: "--no-cache 実行後に自動で削除",
            description:
              "--no-cache で実行すると、終了時に一時データベースを削除します。起動エラーや起動の中断でも削除するため、繰り返し実行しても一時ディレクトリに大きなファイルがたまりません。",
          },
        ],
      },
      {
        version: "1.4.1",
        date: "2026-10-17",
        title: "中国語検索を高速化し、待機中の負荷を削減",
        summary:
          "CodeSesh 1.4.1 は、大量のローカル AI コーディング履歴での中国語検索を高速化し、バックグラウンドのスキャンとメモリ保持を削減します。応答が遅い場合も、リアルタイム更新が積み重ならないようにしました。",
        direction:
          "検索の正確さと記録された文脈を保ちながら、履歴の収集と閲覧にかかる処理を実際の変更に見合う量に抑えます。",
        highlights: [
          {
            title: "中国語検索で読むデータを削減",
            description:
              "結果の件数を満たすために必要なセッションだけ原文を確認します。完全一致と表示順を保ち、大量の履歴でヒットした全メッセージを読む処理を避けます。",
          },
          {
            title: "バックグラウンドの重複処理を削減",
            description:
              "Worker は全 Agent を繰り返し確認する代わりに、変更されたソースをスキャンします。料金の再計算は完了済みの処理を省き、費用が変わらないセッションを書き直さず、Hub 同期中の余分な処理を減らします。",
          },
          {
            title: "操作後に残るキャッシュを削減",
            description:
              "使われなくなった解析状態、期限切れのページ情報、古い統計キャッシュを解放します。遅いリアルタイム更新はまとめて処理し、詳細の再取得に失敗しても、開いていないセッションのキャッシュが増え続けるのを防ぎます。",
          },
          {
            title: "DeepChat のセッション参照を保持",
            description:
              "別の DeepChat セッションを参照するメッセージには、参照時のタイトルとセッション ID をテキストで表示し、リプレイでも元の文脈を確認できます。",
          },
        ],
      },
      {
        version: "1.4.0",
        date: "2026-10-15",
        title: "使用量、プロジェクト、会話履歴を見やすく",
        summary:
          "CodeSesh 1.4.0 はローカルの AI コーディング履歴の閲覧画面を刷新しました。トークン使用量を中心とした Dashboard、ワイド画面での検索プレビュー、統一されたプロジェクト・会話画面を提供します。",
        direction:
          "一貫したナビゲーションと明確な表示で、使用量と記録された活動を確認しやすくし、記録データと推定値を区別します。",
        highlights: [
          {
            title: "使用量の変化をまとめて確認",
            description:
              "トークン、API 価値、会話数を前の期間と比較できます。日別のトークン構成、モデル・Agent 別の割合、活動時間帯を確認でき、推定値は明示されます。",
          },
          {
            title: "必要な会話を探して振り返る",
            description:
              "ワイド画面ではキーボードで選択した検索結果をプレビューできます。プロジェクトの会話は日付別に並び、子会話の階層を確認でき、再生中のツールカードはその場で展開できます。",
          },
          {
            title: "操作と導入手順をわかりやすく",
            description:
              "検索、プロジェクト、ブックマーク、設定をサイドバーに集約しました。製品サイトには操作できるプレビュー、読みやすいガイド、コピー可能なコマンド、リリースのタイムラインを追加しました。",
          },
        ],
      },
      {
        version: "1.3.4",
        date: "2026-10-13",
        title: "より多くのエージェントの履歴と、より正確な使用量・コスト表示",
        summary:
          "CodeSesh 1.3.4では、Qoder、Qoder CN、Gemini CLI、Factory Droid、oh-my-piのローカルAIコーディング履歴を検索できるようになりました。セッション再生と使用量の欠落も補い、記録されたリクエストの情報をコスト推定に反映します。",
        direction:
          "さまざまなコーディングツールの履歴を一か所に集め、記録された操作、推定コスト、各ソースの対応範囲を明確にします。",
        highlights: [
          {
            title: "19種類のエージェントの履歴をまとめて検索",
            description:
              "Qoder、Qoder CN、Gemini CLI、Droid、oh-my-piのセッションやツール呼び出し、サブエージェントを、既存の履歴と一緒に検索・再生できます。Droidの使用量はセッション単位で、oh-my-piは現在デフォルトプロファイルに対応しています。",
          },
          {
            title: "セッション内の操作をより詳しく確認",
            description:
              "Claude Codeのワークフロー用サブエージェントと変更後のセッション名を正しく表示します。Codexでは組み込みのWeb検索、ツール検索、画像生成の呼び出しを表示し、OpenCodeはV2への移行中も履歴を閲覧できます。",
          },
          {
            title: "使用量と推定コストをより正確に把握",
            description:
              "Antigravity CLIの使用量とKimi-Cliのサブエージェントの使用量を補い、識別できるCodexの分岐元履歴の使用量は重複して数えません。対応する長文コンテキスト・サービス階層、1時間キャッシュ書き込み、修正されたモデル価格を推定に反映します。",
          },
          {
            title: "履歴収集の安定性を改善",
            description:
              "破損したテキスト行があってもJSONLソース全体の読み取りは失敗しません。更新のない履歴の解析状態を保持せず、一時的なgitのタイムアウトによるプロジェクト全体の再読み取りも防ぎます。更新後の初回読み込みではキャッシュ済み履歴を再解析するため、時間がかかる場合があります。",
          },
        ],
      },
      {
        version: "1.3.3",
        date: "2026-10-11",
        title: "同期の安定性と会話履歴の正確さを改善",
        summary:
          "CodeSesh 1.3.3 は Worker 同期を妨げるアップロードの問題を修正し、Agent の応答とトークン使用量の読み取りを補完します。Dashboard の日付もリクエストで指定したタイムゾーンに揃います。",
        direction:
          "ローカルの AI コーディング履歴では、実行内容と使用量を正確に残し、複数マシンでの収集中断を確認・復旧できることを重視しています。",
        highlights: [
          {
            title: "Worker の同期が滞る問題を修正",
            description:
              "null を含むアップロードがチェックサム検証で繰り返し失敗する問題を修正しました。差分を復元できない会話は、完全なコピーが届くまで欠落として表示されます。Worker より先に Hub を更新してください。",
          },
          {
            title: "応答・失敗・使用量を正確に読み取る",
            description:
              "Kimi のテキスト応答と使用量、OpenCode V1 のキャッシュと推論トークン、Claude Code のツール失敗を正しく読み取ります。Codex の推論トークンの二重計上も修正しました。",
          },
          {
            title: "必要な履歴を検索して確認",
            description:
              "欠落した検索インデックスを再構築し、検索結果の親会話への参照を保持します。最近の会話がない Agent のリンクも開け、深くネストしたツールデータを展開できます。",
          },
          {
            title: "自分のタイムゾーンで日別統計を見る",
            description:
              "Dashboard の日別集計、スパークライン、比較期間が指定のタイムゾーンに従います。サーバーが別のタイムゾーンで動いていても日付が揃います。",
          },
        ],
      },
      {
        version: "1.3.2",
        date: "2026-10-10",
        title: "不要な再スキャンを削減し、Worker の問題を追いやすく",
        summary:
          "CodeSesh 1.3.2 は、Agent が会話と無関係なデータベース情報を書き込んだ際に、変更のない AI コーディングセッションを読み直す処理を省きます。Worker ログには収集の一時停止、復旧、失敗の時刻が残り、複数マシン間の同期の問題を調べやすくなります。",
        direction:
          "ローカルの AI コーディング履歴の収集負荷を実際の会話の変更に合わせ、中断の経緯を確認できるようにします。",
        highlights: [
          {
            title: "変更のないデータベース内の会話をスキップ",
            description:
              "DeepChat、Cherry Studio、MiniMax Code、OpenCode、ZCode では、無関係なデータベース書き込みによる全会話の再解析を避けます。OpenCode と ZCode の子セッションの変更は、引き続き親の履歴に反映されます。",
          },
          {
            title: "Worker の中断をログで確認",
            description:
              "接続、一時停止、復旧、リクエストやスキャンの失敗を、時刻付きの構造化ログに記録します。Hub のエラーコードも残るため、問題の経緯を追えます。",
          },
        ],
      },
      {
        version: "1.3.1",
        date: "2026-10-09",
        title: "キャッシュを小さく、リアルタイム更新を軽く",
        summary:
          "CodeSesh 1.3.1 では、ローカルのセッションキャッシュを小さくし、大規模な AI コーディング履歴でのリアルタイム更新、Dashboard の統計、Hub 同期の負荷を抑えます。あわせて、複数マシン間のファイルフィルターと、Agent の書き込み中に codesesh --json が失敗する問題を修正しました。",
        direction:
          "作業中の Agent の横で CodeSesh を一日中開いたままにできるようにします。ディスク・CPU・ネットワークの負荷は、履歴全体の大きさではなく実際の変更量に応じたものにします。",
        highlights: [
          {
            title: "同じ履歴をより少ないディスクで保持",
            description:
              "メッセージデータを圧縮して保存します。実際の 11 GB のキャッシュでは 8 GB 未満になりました。アップグレード後の初回起動で既存のキャッシュをその場で変換するため、数分かかることがあります。",
          },
          {
            title: "進行中のセッションと Dashboard を軽快に",
            description:
              "進行中の Claude Code と Codex のセッションは前回の位置から解析を再開し、Dashboard とプロジェクトの統計はコンパクトな使用量の集計から読み込みます。ブラウザのタブが非表示の間は更新を保留し、戻ったときにまとめて反映します。",
          },
          {
            title: "Worker の同期通信を大幅に削減",
            description:
              "Worker はセッション全体ではなく新しいメッセージだけを Hub に送ります。アイドル時のディスクと CPU の負荷も大きく下がりました。Hub を先にアップグレードしてから Worker を更新してください。",
          },
          {
            title: "フィルターと JSON 出力を正確に",
            description:
              "検索のファイルフィルターと操作種別フィルターは、セッションと同じマシンで記録されたファイル操作だけに一致し、応答も大幅に速くなりました。Agent の書き込み中でも codesesh --json が完了します。",
          },
        ],
      },
      {
        version: "1.3.0",
        date: "2026-10-07",
        title: "大規模な履歴の検索を高速化し、複数マシンのソースを明確に",
        summary:
          "CodeSesh 1.3.0 では、ローカル AI コーディング履歴が大きくなっても、セッション検索とリアルタイム更新の負荷を大きく抑えます。Hub モードでは各 Worker のマシン情報と Agent ごとのアクティビティを表示し、対応 Agent ごとに CodeSesh が読み取れる内容を明示します。",
        direction:
          "ローカル履歴が数 GB に増えても素早く検索でき、各ソースについて履歴の出どころと含まれる内容がわかるようにします。",
        highlights: [
          {
            title: "大規模な履歴を少ない負荷で検索",
            description:
              "検索インデックスをメッセージ単位で作成し、埋め込み画像を除外します。中国語の検索もインデックスを使い、進行中の長い Codex セッションはファイル全体を読み直さずに更新します。",
          },
          {
            title: "ローカルキャッシュを小さく保つ",
            description:
              "セッションキャッシュと Worker キューは、開くときに空き領域を回収します。アップグレード後の初回起動では検索インデックスを再構築するため、非常に大きなキャッシュでは数分かかることがあります。",
          },
          {
            title: "各ソースのマシンを確認",
            description:
              "Worker のホスト名、OS、Agent ごとのセッション数と最終アクティビティを表示します。想定どおり存在しないソースは無視でき、プロジェクトはソースノードで絞り込めます。",
          },
          {
            title: "Agent ごとの対応範囲を把握",
            description:
              "機能マトリクスで、各 Agent が使用量、記録済みコスト、ツール結果、推論、セッションツリーを提供するかを確認できます。",
          },
        ],
      },
      {
        version: "1.2.9",
        date: "2026-10-06",
        title: "収集状況を確認し、より多くの履歴を読む",
        summary:
          "CodeSesh 1.2.9 では、ローカルと Worker のどのソースが収集中か、対応が必要かを確認できます。アーカイブ済み・圧縮済みの Codex セッションを読み取り、Antigravity CLI の部分対応により、検索・再生できるローカル AI コーディング履歴を広げます。",
        direction:
          "何が収集されたかを明確にし、Agent がファイルをアーカイブや圧縮した後も履歴を参照できるようにします。新しいソースへの対応では、互換性の範囲も明示します。",
        highlights: [
          {
            title: "各マシンの収集状況を確認",
            description:
              "ローカルのステータスパネルや Worker の詳細で、Agent ごとのソース検出、収集の進捗、完了、ソースの消失、エラーを確認できます。",
          },
          {
            title: "Codex のアーカイブ・圧縮履歴を読む",
            description:
              "アーカイブ先や Zstandard 圧縮ファイルに保存された履歴を検索できます。圧縮や再開の前後で同じセッションとして扱い、重複を防ぎます。",
          },
          {
            title: "Antigravity CLI の会話を閲覧",
            description:
              "ローカル SQLite の会話とツール呼び出しを、タイトルやワークスペース情報とともに確認できます。部分対応のため IDE 履歴は対象外です。ツールの結果と使用量は不明として扱い、各メッセージの時刻にはセッションの更新時刻を使います。",
          },
        ],
      },
      {
        version: "1.2.8",
        date: "2026-10-05",
        title: "ダッシュボードの待ち時間を減らし、Hub 再起動後の同期を早く再開",
        summary:
          "CodeSesh 1.2.8 は、ダッシュボードの活動統計を読み込む際に、不要な履歴の読み取りを減らします。Hub の再起動後も Worker がより早く同期を再開し、収集済みの AI コーディング履歴を保持したままアップロードを続けられます。",
        direction:
          "履歴が増えても閲覧しやすく、日常的なサービス再起動後は不要な待ち時間なく同期を再開できることを重視します。",
        highlights: [
          {
            title: "活動統計の読み取りを必要な範囲に限定",
            description:
              "ダッシュボードの活動時間帯の集計では、既存のインデックスで指定期間を読み取ります。無関係な履歴やメッセージ本文を読まずに、取得元とプロジェクトの絞り込みを維持します。",
          },
          {
            title: "Hub の再起動後に同期を再開",
            description:
              "前の Hub プロセスが残した接続状態や、固定の1分間の再試行待ちによる遅れを解消します。ペアリング、確認済みの進捗、送信待ちの履歴は保持されます。",
          },
          {
            title: "起動やダッシュボードの遅延箇所を確認",
            description:
              "処理時間のログで起動の各段階とダッシュボードの計算を区別できるようにし、大きなローカル履歴や共有履歴を開く際の遅延を調べやすくしました。",
          },
        ],
      },
      {
        version: "1.2.7",
        date: "2026-10-04",
        title: "共有履歴を見落とさず、直近の活動を最新の日付で確認",
        summary:
          "CodeSesh 1.2.7 では、Hub に対応する Agent をインストールしていなくても、保存済みの履歴や別マシンのセッションを表示できます。既定の日付範囲も現在の日付に追従します。刷新した製品サイトと3言語のガイドで、ローカル AI コーディング履歴の使い方や設定を確認しやすくしました。",
        direction:
          "履歴はマシンをまたいで利用でき、直近の表示は現在の作業を反映するべきです。設定ガイドも、こうした使い方を実践できる内容に整えます。",
        highlights: [
          {
            title: "Agent が未インストールでも履歴を確認",
            description:
              "Hub のプロジェクトとダッシュボードに、保存済みの履歴や別マシンの Agent セッションを表示します。Hub 側への Agent のインストールは不要で、明示した Agent フィルターは引き続き適用されます。",
          },
          {
            title: "直近の日付範囲を自動で更新",
            description:
              "既定の7・14・30・90日間の表示は、サーバーを何日も稼働させた後も現在のローカル日付に追従します。終了日を明示した範囲は固定のままです。",
          },
          {
            title: "3言語のガイドで設定を進める",
            description:
              "英語・中国語・日本語のガイドで、インストール、セッション検索、LAN アクセス、Hub/Worker 設定、バックグラウンドサービス、トークンと費用の読み方を説明します。",
          },
          {
            title: "インストール前に製品の使い方を確認",
            description:
              "製品プレビュー、対応 Agent、ガイド、インストール方法をわかりやすく整理しました。ライト・ダークテーマとモバイル向けナビゲーションも利用できます。",
          },
        ],
      },
      {
        version: "1.2.6",
        date: "2026-10-03",
        title: "履歴の収集を速め、再収集の進捗をわかりやすく",
        summary:
          "CodeSesh 1.2.6 は、Worker が AI コーディング履歴を収集・アップロードする際の不要な待ち時間を減らします。再収集タスクに開始理由と取得できたスキャン件数を表示し、長い復旧処理の進み具合を確認しやすくしました。",
        direction:
          "複数マシンの履歴を不要な待ち時間なく集約し、保存済みの処理と確認済みのアップロードに基づいて進捗を伝えます。",
        highlights: [
          {
            title: "履歴の収集とアップロードを続けて処理",
            description:
              "未収集の履歴がある間はスキャンを続け、アップロードの確認が届いたら次の送信に進みます。失敗時は待ってから再試行し、送信待ちの内容はローカルに保持します。",
          },
          {
            title: "再収集が始まった理由を確認",
            description:
              "手動操作、Hub のデータ復旧、Worker の置き換えをタスク詳細で区別します。自動的に始まった復旧処理も理由がわかります。",
          },
          {
            title: "スキャンとアップロード確認を区別",
            description:
              "報告がある場合は、未完了の Agent がスキャンしたソース項目数を表示します。古い報告やオフライン時の値を現在の進捗として扱わず、対象のアップロードが確認されてからタスクを完了します。",
          },
        ],
      },
      {
        version: "1.2.5",
        date: "2026-10-03",
        title: "復旧が中断した Worker の同期を再開",
        summary:
          "CodeSesh 1.2.5 は、復旧中に Hub の状態が再び変わると Worker の同期が停止したままになる問題を修正します。接続先の Hub を確認して復旧状態を更新し、キューに保存した AI コーディング履歴のアップロードを再開します。Worker を再起動しても解消しなかったケースに対応します。",
        direction:
          "複数マシンの履歴同期は、中断から復旧できることが必要です。収集済みの内容を保持し、送信先の Hub を確認しながら同期を再開します。",
        highlights: [
          {
            title: "古い同期状態から復旧",
            description:
              "Hub の状態が再び変わったときに Worker の復旧状態を更新します。古い復旧要求を繰り返して Hub 上でオフラインのままになる問題を解消します。",
          },
          {
            title: "キュー内の履歴を保持してアップロード",
            description:
              "元のログが利用できなくなっていても、キューに保存済みの会話内容を保持します。復旧の確認応答が失われた後に Hub の状態が再び変わった場合も復旧を続けられます。",
          },
        ],
      },
      {
        version: "1.2.4",
        date: "2026-10-03",
        title: "一致したメッセージを見つけ、長い会話を少しずつ読む",
        summary:
          "CodeSesh 1.2.4では、続けて書かれた中国語の中から語句を検索でき、メッセージの検索結果から一致した箇所を開けます。長い会話をページ単位で読み込み、ソースのマシンを明示するとともに、履歴の増加に伴う閲覧や同期の重複処理を減らしました。",
        direction:
          "履歴が増えても検索と閲覧を使いやすく保つため、読むために必要な内容から読み込み、会話全体を保持し、そのソースを明確にします。",
        highlights: [
          {
            title: "中国語の語句を検索し、一致したメッセージを開く",
            description:
              "長い中国語の文章に含まれる短い語句を検索し、メッセージの検索結果から最初に一致した箇所へ移動できます。検索対象、期間、最大50セッションの表示上限も確認でき、結果を絞り込みやすくなります。",
          },
          {
            title: "すべての読み込みを待たずに長い会話を読む",
            description:
              "末尾に近づくと次のページを読み込みます。失敗したページの再試行や全メッセージの読み込みも選べ、読んでいる位置を保ちます。Markdownのコピーとレシートには会話全体を使います。",
          },
          {
            title: "セッションがどのマシンのものかを確認",
            description:
              "検索結果にソースのマシンを表示します。セッションの詳細では同期状態と、コピーした再開コマンドを実行する場所を確認でき、元の作業環境に戻りやすくなります。",
          },
          {
            title: "履歴が増えても重複処理を抑える",
            description:
              "変更のないメッセージや保持済みの一覧ページを再利用し、統計の読み取りを選択したセッションに絞ります。Hub/Worker同期中の一時的なメモリ使用量も減らしました。",
          },
        ],
      },
      {
        version: "1.2.3",
        date: "2026-10-01",
        title: "会話、コードの実行結果、回答を読みやすく",
        summary:
          "CodeSesh 1.2.3では、表の表示、Code Modeのテキストと画像、Codexのスレッド抜粋と質問への回答を改善し、ローカルAIコーディング履歴を確認しやすくしました。古いCodexチャットを開いても、記録された活動時刻は変わりません。",
        direction:
          "履歴の再生では会話、ツールの結果、ユーザーの判断を保持し、最近のアクティビティはソースに記録された作業を反映することを重視しています。",
        highlights: [
          {
            title: "Codexのスレッドと記録済みの回答を確認",
            description:
              "スレッド取得結果のユーザーメッセージと最終回答を読み、必要に応じて会話の続きを展開できます。非同期の質問には、記録されたユーザーの回答も表示されます。",
          },
          {
            title: "Code Modeの出力とソースを確認",
            description:
              "DeepChat、Codex、PiのCode Modeでは、テキストと画像を元の順序で表示します。ソースの展開とコピー、失敗の詳細、記録されているPiの実行情報を確認できます。",
          },
          {
            title: "読みやすい表と正確な活動時刻",
            description:
              "Agentの回答に含まれるMarkdownの表を表示し、横長の表はメッセージ内でスクロールできます。Codexの設定などのメタデータで古いチャットが最近のアクティビティに移ることはなく、次のスキャンで保存済みの時刻も修正されます。",
          },
        ],
      },
      {
        version: "1.2.2",
        date: "2026-10-01",
        title: "履歴が増えても、ダッシュボードの読み取りを抑える",
        summary:
          "CodeSesh 1.2.2では、大きなローカル履歴やHubの履歴でダッシュボードとブックマークを開く際のデータ読み取りを減らしました。読み込みの診断情報も充実し、遅いページの原因を調べやすくなります。",
        direction:
          "AIコーディング履歴が増えても、日常の閲覧では必要なデータだけを読み取り、読み込みの問題を追跡できることを重視しています。",
        highlights: [
          {
            title: "保存した履歴の読み取りを削減",
            description:
              "ダッシュボードはインデックスからセッション概要、使用量、アクティビティを読み取ります。ブックマークは対象のセッションだけを取得し、履歴全体を読み取りません。",
          },
          {
            title: "ページ全体の読み込みを診断",
            description:
              "読み込みログはセッションに加え、プロジェクト、ダッシュボード、ブックマークも対象にします。遅いクエリの段階別の所要時間から、ローカルサーバーやHubの遅延を調べられます。",
          },
        ],
      },
      {
        version: "1.2.1",
        date: "2026-09-29",
        title: "メッセージ数が変わってもWorkerのアップロードを継続",
        summary:
          "CodeSesh 1.2.1では、再生できる会話が変わらずメッセージ数だけが変化した場合のHub/Worker同期エラーを修正しました。この更新でアップロードキューが止まることはなくなります。",
        direction:
          "複数のマシンのAIコーディング履歴を確実に参照できるよう、有効な更新を受け入れながら、収集済みの会話を保持します。",
        highlights: [
          {
            title: "メッセージ数の更新で同期を止めない",
            description:
              "Hubがメタデータのみの更新でもメッセージ数の変更を受け入れるようになりました。Codexで環境コンテキストや開発者指示が追加され、再生対象のメッセージが増えない場合も同期できます。",
          },
          {
            title: "保存済みの会話を維持",
            description:
              "Hubは既存のメッセージや検索内容を書き換えずに最新の件数を保存し、再生や検索に使う会話を保持します。",
          },
        ],
      },
      {
        version: "1.2.0",
        date: "2026-09-29",
        title: "複数のマシンのAIコーディング履歴を一か所で確認",
        summary:
          "CodeSesh 1.2.0では、任意で利用できるセルフホストのHubとWorkerを追加しました。複数のマシンのローカル履歴を、取得元を区別したまま一つのWeb UIで検索できます。",
        direction:
          "作業するマシンが変わっても、履歴を検索できることを重視しています。セッションの送信先は利用者が設定し、収集の問題も確認できるようにします。",
        highlights: [
          {
            title: "複数のマシンの履歴をまとめて表示",
            description:
              "Workerを自分のHubとペアリングし、取得元でセッションを絞り込めます。単体モードも引き続き利用可能です。Workerは選択したHubへセッション本文とメタデータを送信します。",
          },
          {
            title: "収集状況を確認し、再収集を依頼",
            description:
              "キューやAgentごとのエラーを確認し、対象Agentを指定して再収集を予約できます。タスク履歴も確認でき、オフライン中の変更は再接続後にアップロードされます。",
          },
          {
            title: "履歴を引き継いでWorkerを交換",
            description:
              "同一マシン、LAN、公開HTTPS接続のペアリングを案内します。Workerを交換しても、保存済み履歴、ブックマーク、別名、プロジェクトグループを維持できます。",
          },
          {
            title: "インストールとデータ管理を簡単に",
            description:
              "curl、Homebrew、Scoopによるネイティブ版のインストールに対応しました。データベース、価格キャッシュ、ログを ~/.codesesh/ にまとめ、旧ディレクトリからの移行を案内します。",
          },
        ],
      },
      {
        version: "1.1.1",
        date: "2026-09-27",
        title: "セッションの費用を確認し、レシート全体を保存",
        summary:
          "CodeSesh 1.1.1 では、セッションのレシートにモデル別・トークン種別の内訳が加わり、全体を PNG として保存できるようになりました。ローカルの AI コーディング履歴を開き直す際に読み込むキャッシュのメタデータも削減しました。",
        direction:
          "セッションの費用は確認しやすく、保存しやすい形で示し、推定値と不明な内訳を明確に区別します。保存済みの履歴を閲覧するときは、その表示に必要なデータだけを読み込みます。",
        highlights: [
          {
            title: "モデルと用途ごとに使用量を確認",
            description:
              "モデルとプロバイダーごとに、非キャッシュ入力、出力、キャッシュ読み取り・書き込みの使用量と取得可能な費用を確認できます。推定費用にはラベルを付け、不明な内訳をゼロとして表示しません。",
          },
          {
            title: "レシート全体を保存",
            description:
              "CodeSesh のロゴ入り PNG としてレシート全体を書き出せます。ドロワーの表示範囲を超える長い明細も含まれます。",
          },
          {
            title: "履歴を開くときの読み込みを削減",
            description:
              "セッション一覧は表示用の小さなメタデータから復元し、一覧に不要な料金計算の詳細を読み込まなくなりました。",
          },
        ],
      },
      {
        version: "1.1.0",
        date: "2026-09-26",
        title: "ネイティブアプリでローカルのAIコーディング履歴を閲覧",
        summary:
          "CodeSesh 1.1.0は、Web UIを内蔵したネイティブバックエンドを採用しました。単体の実行ファイルにはNode.jsが不要です。モデル料金はバックグラウンドで更新されるため、料金のダウンロードを待たずに保存済みのセッションを開けます。",
        direction:
          "ローカルのAIコーディング履歴は手軽に閲覧できるべきです。保存済みの作業を開くために、料金サービスの応答を待つ必要はありません。",
        highlights: [
          {
            title: "単体の実行ファイルでもnpmでも起動",
            description:
              "対応するmacOS、Linux、Windowsでネイティブ実行ファイルを使うか、引き続きnpx codeseshで起動できます。npmランチャーにはNode.js 22以降が必要です。",
          },
          {
            title: "料金の更新中も履歴を閲覧",
            description:
              "モデル料金をバックグラウンドで更新します。推定費用はキャッシュ済みの使用量から再計算するため、会話ファイルの再読み込みは不要です。",
          },
          {
            title: "再起動時に処理済みの情報を活用",
            description:
              "セッションのメタデータキャッシュと差分スキャンを活用し、スナップショットのデコード処理を減らすことで、起動時の重複処理を抑えます。",
          },
        ],
      },
      {
        version: "1.0.12",
        date: "2026-09-24",
        title: "OpenCode V2 への移行後も会話履歴を確認",
        summary:
          "CodeSesh が OpenCode 2.0.15 に基づく V2 の履歴に対応しました。V1 への対応も維持しています。会話、思考内容、ツールの結果を確認でき、フォークでコピーされた履歴の使用量を二重計上しません。データベースを切り替えると、キャッシュされた履歴も更新します。",
        direction:
          "ローカル AI コーディングツールの保存形式が変わっても、履歴を検索して読み返せることを重視しています。会話の文脈と、各データソースが記録した使用量を保ちます。",
        highlights: [
          {
            title: "OpenCode V2 の会話を検索して振り返る",
            description:
              "保存されたメッセージ、思考内容、ツールの結果、子セッション、コンテキスト圧縮の記録を確認できます。再開コマンドをコピーして OpenCode で会話を続けることもできます。",
          },
          {
            title: "フォークや子タスクの使用量を二重計上しない",
            description:
              "使用量と費用には OpenCode が記録したセッション合計を使い、フォークでコピーされた履歴や子セッションの使用量を重ねて加算しません。明示的にゼロと記録された費用もそのまま表示します。",
          },
          {
            title: "選択したデータベースに履歴を合わせる",
            description:
              "OpenCode のデータベースを指定し、保存されたメッセージの変更を反映できます。データベースのパスを切り替えると、選択したデータベースが前回のスキャンより古い場合も、キャッシュされたセッションを更新します。",
          },
        ],
      },
      {
        version: "1.0.11",
        date: "2026-09-21",
        title: "バックグラウンド処理中も正常に終了",
        summary:
          "Ctrl+C で終了するとき、バックグラウンド更新や過去の履歴の読み込みを中止しても、誤解を招く失敗メッセージが表示されなくなりました。既存のセッション表示を保ち、実際のエラーは引き続き報告します。",
        direction:
          "日常的な操作には明確なフィードバックが必要です。ローカル AI コーディング履歴のエラー表示は、対処が必要な問題を伝えるものにします。",
        highlights: [
          {
            title: "バックグラウンド更新をエラースタックなしで停止",
            description:
              "セッションのスキャンや検索索引の作成中に CodeSesh を閉じても、終了に伴うキャンセルを更新失敗として表示しなくなりました。",
          },
          {
            title: "過去の履歴の読み込みも同じように中止",
            description:
              "古いセッションの読み込み中も同じキャンセル処理を使い、通常の終了が履歴の読み込み失敗として記録されることを防ぎます。",
          },
        ],
      },
      {
        version: "1.0.10",
        date: "2026-09-21",
        title: "MiniMax Code の履歴をほかのセッションとまとめて閲覧",
        summary:
          "MiniMax Code CLI 0.4.12 の履歴を、ほかのローカル AI コーディング履歴と一緒に確認できるようになりました。親子セッション、思考内容、ツールの詳細、使用量を表示し、保存済みメッセージの変更も反映します。製品サイトではモバイル表示の冒頭画像を低くしました。",
        direction:
          "ローカルツールへの対応では、会話の構造を保ち、保存された変更を反映することを重視しています。作業の経緯をたどり、これまでの文脈を引き継いでセッションを再開できるようにします。",
        highlights: [
          {
            title: "MiniMax Code のセッションとサブタスクを確認",
            description:
              "親子の会話を閲覧し、思考内容、ツールの詳細、使用量を確認できます。再開コマンドをコピーすれば、MiniMax Code で元のセッションを続けられます。",
          },
          {
            title: "保存済みの履歴を最新に保つ",
            description:
              "MiniMax Code の新規メッセージ、編集、削除を自動更新で反映します。ディレクトリ監視で見逃す書き込みも検出します。",
          },
          {
            title: "モバイル画面でコンテンツの表示領域を確保",
            description:
              "製品サイトの冒頭画像をモバイル画面では低くし、ページの内容を表示するための空間を増やしました。",
          },
        ],
      },
      {
        version: "1.0.9",
        date: "2026-09-19",
        title: "DeepChat と Cherry Studio の履歴をひとつの画面で",
        summary:
          "DeepChat と Cherry Studio の会話を、ほかのローカル AI コーディング履歴と一緒に閲覧できるようになりました。セッションの読みやすさと少額費用の表示を改善し、Claude Code の更新時には使わなくなったデータディレクトリのキャッシュ記録を除外します。",
        direction:
          "対応するローカルツールを増やす際も、各ツールの会話構造と使用量の記録を保ち、どの履歴を検索・再生できるかを明確に伝えることを重視しています。",
        highlights: [
          {
            title: "DeepChat の会話もまとめて閲覧",
            description:
              "DeepChat の現行の暗号化されていないローカルデータベースから、ネイティブおよび ACP セッションを読み取ります。メッセージの再生や使用量の確認ができ、記録の変更も反映されます。",
          },
          {
            title: "Cherry Studio の Agent とアシスタントチャットに対応",
            description:
              "Cherry Studio 2.x の Agent セッションをワークスペースとともに確認できます。アシスタントチャットは選択中の分岐を表示し、その分岐に沿って使用量を集計します。",
          },
          {
            title: "日付、メッセージ、少額費用を読み取りやすく",
            description:
              "日付の区切りと狭い画面に対応したレイアウトで、長い会話を追いやすくしました。1 セント未満の正の費用は $0.00 ではなく <$0.01 と表示します。",
          },
          {
            title: "ローカル履歴を探すためのガイド",
            description:
              "英語、中国語、日本語のガイドで、Claude Code と Codex の記録場所、検索と再生の方法、セッションが見つからない場合の確認手順を説明しています。",
          },
        ],
      },
      {
        version: "1.0.8",
        date: "2026-09-13",
        title: "モデルごとのトークン使用割合を把握",
        summary:
          "概要とプロジェクトのダッシュボードで、選択した期間のモデル別トークン数と割合を確認できるようになりました。キャッシュトークンも含まれます。ナビゲーションのホバー表示を統一し、製品サイトの天体ビジュアルとリソース読み込みも更新しました。",
        direction:
          "ローカルの AI コーディング履歴では、使用量を比較しやすくし、すべての内訳を選択した期間に揃えることを重視しています。",
        highlights: [
          {
            title: "モデル別のトークン使用割合",
            description:
              "概要とプロジェクトのダッシュボードでモデル別のトークン数と割合を比較でき、ポインターやキーボードで詳細を確認できます。",
          },
          {
            title: "選択期間に沿った集計",
            description:
              "モデル使用量がダッシュボードの日付範囲に揃い、期間外のセッション内の使用量が比較に含まれなくなりました。",
          },
          {
            title: "統一された操作感と読み込みの改善",
            description:
              "ナビゲーションのホバー表示を統一しました。Agent 紹介ページは必要時に読み込み、製品サイトではリソースのキャッシュとトップ画像の先読みを利用します。",
          },
        ],
      },
      {
        version: "1.0.7",
        date: "2026-09-08",
        title: "アクティブ時間帯の可視化とリアルタイム同期の堅牢化",
        summary:
          "ダッシュボードにアクティブ時間帯の分布表示が加わり、1 日のどの時間帯に AI と対話しているかがひと目で把握できるようになりました。ネットワーク再接続や一時的なエラーからの自動復旧を強化し、セッション詳細の再試行やカスタム別名の保護も向上しています。",
        direction:
          "ローカルの履歴ツールは開発の記録を保つだけでなく、日々の作業リズムを直感的に捉えられるべきです。そして接続の変動があっても、リアルタイム同期は常に自律して正常な状態を維持しなければなりません。",
        highlights: [
          {
            title: "時間帯別のアクティブ状況",
            description:
              "朝、昼、夜などの時間区分ごとに Agent との対話頻度をまとめ、バブルの濃淡で作業リズムを直感的に示します。",
          },
          {
            title: "自律復旧するリアルタイム同期",
            description:
              "接続切断や一時的なストリーム障害の後も自動で状態を復元し、重複した更新の後も統計値を正しく再計算します。",
          },
          {
            title: "セッションの再試行と別名保護",
            description:
              "一時的に読み込めなかったセッション詳細はその場で再試行でき、設定したカスタム別名がリアルタイム更新で消えるのを防ぎます。",
          },
        ],
      },
      {
        version: "1.0.6",
        date: "2026-09-05",
        title: "多言語 UI と高速化された履歴分析",
        summary:
          "CodeSesh が日本語、英語、簡体字中国語の 3 言語 UI に対応し、言語設定を保存できるようになりました。models.dev から最新のモデル価格を自動取得してコスト試算の精度を高め、全期間の履歴分析と階層表示も大幅に高速化しています。",
        direction:
          "ローカル履歴ビューアーは使い慣れた言語で自然に操作でき、長期間にわたる膨大な Agent 会話が蓄積されても素早く軽快に動作し続けるべきだと考えています。",
        highlights: [
          {
            title: "ネイティブな 3 言語対応",
            description:
              "日本語、英語、簡体字中国語を自由に切り替えられ、設定を保持します。会話の原文やコードはそのまま維持されます。",
          },
          {
            title: "モデル価格の自動更新",
            description:
              "スキャン前に models.dev から最新の価格情報を自動キャッシュし、多様化するモデルの利用コストをより正確に把握できます。",
          },
          {
            title: "全期間の分析を高速化",
            description:
              "メッセージ使用量へのインデックス追加と階層巡回の最適化により、ダッシュボードの表示や大規模な履歴の閲覧がさらに軽快になりました。",
          },
        ],
      },
      {
        version: "1.0.5",
        date: "2026-08-31",
        title: "更新を高速化し、ライブ状態の信頼性を向上",
        summary:
          "大規模な履歴では、変更された検索ドキュメントだけを更新するようになりました。未読み込みのセッション詳細はバックグラウンド Worker で処理され、任意のセッションを操作メニューから Markdown としてコピーできます。",
        direction:
          "ローカル履歴が増えても CodeSesh は素早く応答し、スキャンやセッションの現在の状態を常に信頼できる製品であるべきだと考えています。",
        highlights: [
          {
            title: "セッションを Markdown としてコピー",
            description:
              "会話の構造を手作業で整え直さずに、ドキュメント、issue、ほかのツールへ移せます。",
          },
          {
            title: "変更された内容だけを更新",
            description:
              "増分スキャンで検索索引全体を再構築せず、大規模な履歴の更新作業を減らします。",
          },
          {
            title: "操作中の応答性を維持",
            description:
              "セッション詳細をメインスレッド外で読み込み、再読み込み中もプロジェクトとセッションの状態を一貫させます。",
          },
        ],
      },
      {
        version: "1.0.4",
        date: "2026-08-24",
        title: "より安全なアクセスと、安定した大規模履歴",
        summary:
          "日本語の製品サイトを追加し、ループバック API へのアクセスを保護しました。障害時も最後に正常だったスキャンを維持し、大規模な履歴に対する索引作成と描画の処理量を減らしています。",
        direction:
          "ローカル優先には、予測可能なアクセス制御と確実な復旧も含まれます。データが増えても、どちらも分かりやすく保つことを重視します。",
        highlights: [
          {
            title: "日本語の製品サイト",
            description:
              "CodeSesh の目的、ローカルデータの境界、基本的な使い方を日本語で確認できます。",
          },
          {
            title: "ローカルアクセス制御を強化",
            description:
              "ループバック API を認証し、信頼済みプロキシには安全な host と HTTPS の設定を必須にしました。",
          },
          {
            title: "障害時も正常な状態を維持",
            description:
              "スキャンの中断、Agent の停止、キャッシュ移行の失敗が、利用可能な履歴を不完全な状態で上書きしません。",
          },
        ],
      },
      {
        version: "1.0.3",
        date: "2026-08-16",
        title: "より正確な使用量と、確実な復旧",
        summary:
          "使用量、Token、コストを各メッセージの時刻に基づいて集計するようになりました。スキャンやキャッシュの障害を空の履歴に見せず、重複する解析、問い合わせ、描画も削減しています。",
        direction:
          "CodeSesh は履歴の正確さを土台にします。事実を守り、同じ処理を繰り返さないことが性能改善につながると考えています。",
        highlights: [
          {
            title: "使用量をメッセージ時刻に集計",
            description:
              "複数日にわたるセッションの Token とコストが、特定の 1 日だけにまとめて計上されなくなりました。",
          },
          {
            title: "障害を明確に表示",
            description:
              "Agent、スキャン、キャッシュ、Web の障害を、空データや正常な公開状態として扱いません。",
          },
          {
            title: "重複処理を削減",
            description:
              "メタデータのキャッシュ、問い合わせの再利用、局所的な描画により、起動、検索、ライブ更新の負荷を減らします。",
          },
        ],
      },
    ],
  },
} satisfies Record<Locale, ChangelogCopy>;

export function formatReleaseDate(locale: Locale, date: string): string {
  return new Intl.DateTimeFormat(localeConfig[locale].language, {
    dateStyle: "long",
    timeZone: "UTC",
  }).format(new Date(`${date}T00:00:00Z`));
}

export function createChangelogPageConfig(locale: Locale) {
  const t = changelogCopy[locale];
  const canonicalUrl = new URL(changelogRoutes[locale], siteUrl).toString();
  const webpageId = `${canonicalUrl}#webpage`;
  const blogId = `${canonicalUrl}#updates`;
  const authorId = `${siteUrl}/#author`;
  const organizationId = `${siteUrl}/#organization`;
  const softwareId = `${siteUrl}/#software`;

  return {
    title: t.meta.title,
    description: t.meta.description,
    route: changelogRoutes[locale],
    alternateRoutes: changelogRoutes,
    schema: [
      {
        "@type": "SoftwareApplication",
        "@id": softwareId,
        name: "CodeSesh",
        applicationCategory: "DeveloperApplication",
        operatingSystem: "Windows, macOS, Linux",
        url: new URL(localeConfig[locale].route, siteUrl).toString(),
        codeRepository: "https://github.com/xingkaixin/codesesh",
        isAccessibleForFree: true,
        author: { "@id": authorId },
        creator: { "@id": authorId },
        publisher: { "@id": organizationId },
      },
      {
        "@type": "CollectionPage",
        "@id": webpageId,
        url: canonicalUrl,
        name: t.meta.title,
        description: t.meta.description,
        inLanguage: localeConfig[locale].language,
        isPartOf: { "@id": `${siteUrl}/#website` },
        about: { "@id": softwareId },
        mainEntity: { "@id": blogId },
      },
      {
        "@type": "BreadcrumbList",
        "@id": `${canonicalUrl}#breadcrumb`,
        itemListElement: [
          {
            "@type": "ListItem",
            position: 1,
            name: "CodeSesh",
            item: new URL(localeConfig[locale].route, siteUrl).toString(),
          },
          {
            "@type": "ListItem",
            position: 2,
            name: t.navigation,
            item: canonicalUrl,
          },
        ],
      },
      {
        "@type": "Blog",
        "@id": blogId,
        name: t.meta.title,
        description: t.meta.description,
        url: canonicalUrl,
        inLanguage: localeConfig[locale].language,
        publisher: { "@id": organizationId },
        blogPost: t.releases.map((release) => ({
          "@type": "BlogPosting",
          "@id": `${canonicalUrl}#v${release.version.replaceAll(".", "-")}`,
          headline: `CodeSesh ${release.version}: ${release.title}`,
          description: release.summary,
          datePublished: release.date,
          dateModified: release.date,
          inLanguage: localeConfig[locale].language,
          author: { "@id": organizationId },
          publisher: { "@id": organizationId },
          about: { "@id": softwareId },
          mainEntityOfPage: { "@id": webpageId },
          articleBody: [
            release.summary,
            release.direction,
            ...release.highlights.map((item) => `${item.title}: ${item.description}`),
          ].join("\n\n"),
        })),
      },
    ],
  };
}

export const latestReleaseDate = changelogCopy.en.releases[0]!.date;

export const sitemapEntries = [
  ...locales.map((locale) => ({
    locale,
    route: localeConfig[locale].route,
    alternates: Object.fromEntries(
      locales.map((alternate) => [localeConfig[alternate].language, localeConfig[alternate].route]),
    ),
    priority: locale === "en" ? "1.0" : "0.9",
  })),
  ...locales.map((locale) => ({
    locale,
    route: changelogRoutes[locale],
    alternates: Object.fromEntries(
      locales.map((alternate) => [localeConfig[alternate].language, changelogRoutes[alternate]]),
    ),
    priority: locale === "en" ? "0.8" : "0.7",
  })),
];
