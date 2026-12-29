import { AGENT_CATALOG } from "@codesesh/contract";

export const locales = ["en", "zh", "ja"] as const;

export type Locale = (typeof locales)[number];

export type HeadingCopy = string | string[];

export type IconName =
  | "bar-chart-3"
  | "bookmark"
  | "database"
  | "eye"
  | "file"
  | "keyboard"
  | "list-tree"
  | "play"
  | "search"
  | "shield"
  | "tags"
  | "terminal"
  | "timer";

export interface ProductScene {
  title: string;
  description: string;
}

export interface FeatureItem {
  icon: IconName;
  title: string;
  description: string;
}

export interface FeatureGroup {
  title: string;
  items: FeatureItem[];
}

export interface FAQItem {
  question: string;
  answer: string;
  link?: { href: string; label: string };
}

interface LandingCopy {
  meta: {
    title: string;
    description: string;
  };
  header: {
    tour: string;
    capabilities: string;
    hub: string;
    agents: string;
    changelog: string;
    faq: string;
    github: string;
    languageLabel: string;
    themeLabel: string;
    themeLight: string;
    themeDark: string;
    themeSystem: string;
    themeSwitchTo: string;
    soundLabel: string;
    soundOn: string;
    soundOff: string;
    soundSwitchTo: string;
  };
  hero: {
    eyebrow: string;
    title: HeadingCopy;
    body: string;
    command: string;
    endpoint: string;
    copied: string;
    copyFailed: string;
    copyCommand: string;
    previewCta: string;
    trustNote: string;
    otherInstalls: string;
    moreAgents: string;
  };
  tour: {
    sampleLabel: string;
    range: string;
    overview: string;
    projects: string;
    replay: string;
    filters: string;
    visibleStatus: string;
    userMessages: string;
    agentResponses: string;
    toolCalls: string;
  };
  scenes: ProductScene[];
  features: {
    title: HeadingCopy;
    groups: FeatureGroup[];
  };
  faq: {
    title: HeadingCopy;
    items: FAQItem[];
  };
  cta: {
    github: string;
  };
  footer: {
    note: string;
    productHeading: string;
    guidesHeading: string;
    openSourceHeading: string;
    guideStart: string;
    guideHistory: string;
    guideClaude: string;
    guideClaudeReplay: string;
    guideClaudeCost: string;
    guideCodex: string;
    guideCursor: string;
    guideOpenCode: string;
    guideGemini: string;
    guideAntigravity: string;
    guidePi: string;
    guideDroid: string;
    guideKimi: string;
    guideLan: string;
    guideTailscale: string;
    guideMultiMachine: string;
    guideUsage: string;
    guideBackground: string;
    changelog: string;
    docs: string;
    issues: string;
    blog: string;
    blogUrl: string;
    agentDump: string;
  };
}

export const landingUpdated = "2026-12-29";

export const siteUrl = "https://codesesh.xingkaixin.me";

interface LocaleConfig {
  route: string;
  language: string;
  ogLocale: string;
  switchLabel: string;
  primaryNavigationLabel: string;
  siteControlsLabel: string;
  footerNavigationLabel: string;
}

export const localeConfig = {
  en: {
    route: "/",
    language: "en",
    ogLocale: "en_US",
    switchLabel: "EN",
    primaryNavigationLabel: "Primary navigation",
    siteControlsLabel: "Site controls",
    footerNavigationLabel: "Footer navigation",
  },
  zh: {
    route: "/zh/",
    language: "zh-CN",
    ogLocale: "zh_CN",
    switchLabel: "中文",
    primaryNavigationLabel: "主导航",
    siteControlsLabel: "站点控制",
    footerNavigationLabel: "页脚导航",
  },
  ja: {
    route: "/ja/",
    language: "ja",
    ogLocale: "ja_JP",
    switchLabel: "日本語",
    primaryNavigationLabel: "メインナビゲーション",
    siteControlsLabel: "サイト設定",
    footerNavigationLabel: "フッターナビゲーション",
  },
} satisfies Record<Locale, LocaleConfig>;

const agentDisplayNames = AGENT_CATALOG.map(({ displayName }) => displayName);
const agentCount = agentDisplayNames.length;
const agentNamesEn = `${agentDisplayNames.slice(0, -1).join(", ")}, and ${agentDisplayNames.at(-1)}`;
const agentNamesZh = `${agentDisplayNames.slice(0, -1).join("、")} 和 ${agentDisplayNames.at(-1)}`;
const agentNamesJa = agentDisplayNames.join("、");

export const agents = AGENT_CATALOG.map((entry) => ({
  name: entry.displayName,
  icon: entry.icon,
  iconColored: "iconColored" in entry && entry.iconColored,
  partial: entry.support.tier === "partial",
}));

export const copy = {
  zh: {
    meta: {
      title: "CodeSesh — Claude Code、Codex 与 Cursor 本地会话查看器",
      description: `免费开源的本地 AI 编码历史搜索、回放与 Token 成本查看器。支持 Claude Code、Codex、Cursor 等 ${agentCount} 种工具，按项目归档，无需账号。`,
    },
    header: {
      tour: "产品导览",
      capabilities: "能力",
      hub: "多机同步",
      agents: "支持的 Agent",
      changelog: "更新日志",
      faq: "FAQ",
      github: "GitHub",
      languageLabel: "语言",
      themeLabel: "主题",
      themeLight: "浅色",
      themeDark: "深色",
      themeSystem: "跟随系统",
      themeSwitchTo: "，点击切换到{next}",
      soundLabel: "音效",
      soundOn: "开启",
      soundOff: "关闭",
      soundSwitchTo: "，点击{next}",
    },
    hero: {
      eyebrow: `本地运行 / 零配置 / ${agentCount} 个 Agent`,
      title: ["搜索并回放本机所有", "AI 编码历史会话"],
      body: `自动发现本机 Claude Code、Codex、Cursor 等 ${agentCount} 种工具的历史会话，按项目整理消息、工具调用、文件变更与 Token 成本。`,
      command: "npx codesesh",
      endpoint: "http://localhost:4521",
      copied: "已复制",
      copyFailed: "复制失败，请手动复制命令",
      copyCommand: "复制启动命令",
      previewCta: "查看交互预览",
      trustNote: "MIT 开源 · 纯本地只读 · 无需 Node 可用",
      otherInstalls: "brew / curl / Scoop",
      moreAgents: "+{count} 种 Agent",
    },
    tour: {
      sampleLabel: "示例数据",
      range: "示例数据时间范围",
      overview: "概览示例界面",
      projects: "项目树示例界面",
      replay: "会话回放示例界面",
      filters: "切换消息类型的显示与隐藏",
      visibleStatus: "当前显示 {count} 条消息",
      userMessages: "用户消息",
      agentResponses: "Agent 回复",
      toolCalls: "工具调用",
    },
    scenes: [
      {
        title: "打开就知道这周花在哪儿了",
        description:
          "会话、消息、Token、成本与最近活跃都来自同一个本地索引。切换时间窗口，概览同步重算。",
      },
      {
        title: "会话回到它该在的项目里",
        description:
          "按仓库和项目身份归组，子 Agent 会话保留在父会话下，消息、Token 与成本按层级汇总。",
      },
      {
        title: "一次任务的完整路径逐条还原",
        description:
          "消息、工具调用和文件变更按发生顺序呈现，类型过滤与文件追踪帮助你快速定位关键上下文。",
      },
    ],
    features: {
      title: ["发现、组织、找回、复盘。", "四步之后，历史才真正能用。"],
      groups: [
        {
          title: "发现",
          items: [
            {
              icon: "play",
              title: "零配置启动",
              description: "运行一条命令，自动扫描文件系统里的受支持 Agent 会话。",
            },
            {
              icon: "eye",
              title: "统一时间线",
              description: `${agentCount} 种 Agent 的历史会话进入同一个界面。`,
            },
            {
              icon: "timer",
              title: "实时刷新",
              description: "本地会话变更自动进入索引，界面无需重启。",
            },
          ],
        },
        {
          title: "组织",
          items: [
            {
              icon: "list-tree",
              title: "项目与嵌套会话树",
              description: "按仓库归组，并将子 Agent 会话保留在父会话下。",
            },
            {
              icon: "tags",
              title: "智能标签",
              description: "自动识别修复、重构、功能、测试、文档与规划等工作。",
            },
            {
              icon: "bookmark",
              title: "会话别名",
              description: "给重要会话一个易记名称，并在搜索与收藏中沿用。",
            },
          ],
        },
        {
          title: "找回",
          items: [
            {
              icon: "search",
              title: "结构化全局搜索",
              description: "搜索标题、消息、工具输出和文件路径，再按项目、标签与工具筛选。",
            },
            {
              icon: "file",
              title: "文件活动索引",
              description: "从一个文件反查读取或修改过它的相关会话。",
            },
            {
              icon: "keyboard",
              title: "键盘导航",
              description: "切换视图、聚焦搜索和移动分组，全程不离键盘。",
            },
          ],
        },
        {
          title: "复盘",
          items: [
            {
              icon: "terminal",
              title: "完整会话回放",
              description: "消息、工具调用和推理步骤按发生顺序保留。",
            },
            {
              icon: "bar-chart-3",
              title: "成本与 Token 可见",
              description: "并列查看 Token、缓存命中、记录成本与按模型估算。",
            },
            {
              icon: "database",
              title: "本地 SQLite 索引",
              description: "一个本地数据库支撑快速恢复、检索与 schema 迁移。",
            },
          ],
        },
      ],
    },
    faq: {
      title: "常见问题",
      items: [
        {
          question: "CodeSesh 是什么？",
          answer: `CodeSesh 是一个本地开发者工具，用来发现、聚合、搜索和回放 AI 编码会话历史。它把 ${agentNamesZh} 的本地记录整理成按项目组织的工程记忆层。`,
        },
        {
          question: "CodeSesh 会上传本地 AI 会话数据吗？",
          answer:
            "默认单机模式下，会话数据留在本机，通过本地 SQLite 索引和 Web UI 浏览。可选的 Worker 模式会将会话正文、文件路径、用量和成本等元数据发送到你配置的自托管 Hub，不传输附件或来源文件。无需账号，不采集会话遥测。",
        },
        {
          question: "如何安装和启动 CodeSesh？",
          answer:
            "在终端运行 npx codesesh。CodeSesh 会扫描受支持的本地 AI 编码会话，并在 http://localhost:4521 打开 Web UI；如果默认端口被占用，它会尝试下一个可用端口。npm 启动器需要 Node.js 22 或更高版本，独立原生可执行文件不需要 Node。",
          link: { href: "/zh/guides/session-history/", label: "历史会话查找指南" },
        },
        {
          question: "为什么找不到某次会话？",
          answer:
            "启动后默认显示最近 7 天活跃的会话，更早的历史在后台继续扫描。在界面的时间范围里切换到 30 天、90 天、全部或自定义区间，就能查看更早的会话；首次扫描完成前，旧记录可能暂时不全。仍然找不到时，检查 Agent 筛选、源文件和自定义数据目录。CodeSesh 不能恢复已删除的原始记录。",
          link: {
            href: "/zh/guides/session-history/#troubleshooting",
            label: "查看缺失会话排查步骤",
          },
        },
        {
          question: "历史会话很多时，CodeSesh 如何保持流畅？",
          answer:
            "首次扫描会持久化回填进度，中断后可以继续。后续启动从本地 SQLite 缓存恢复，文件监听只增量更新发生变化的会话；长会话的消息列表按视口虚拟化，避免一次渲染全部内容。",
        },
      ],
    },
    cta: {
      github: "GitHub",
    },
    footer: {
      note: "MIT 许可，会话数据与 SQLite 索引始终保留在本机。",
      productHeading: "产品",
      guidesHeading: "使用指南",
      openSourceHeading: "开源",
      guideStart: "快速开始",
      guideHistory: "查找历史会话",
      guideClaude: "Claude Code 历史",
      guideClaudeReplay: "Claude Code 会话回放",
      guideClaudeCost: "Claude Code Token 与成本",
      guideCodex: "Codex 历史",
      guideCursor: "Cursor 历史",
      guideOpenCode: "OpenCode 历史",
      guideGemini: "Gemini CLI 历史",
      guideAntigravity: "Antigravity 历史",
      guidePi: "Pi 历史",
      guideDroid: "Droid 历史",
      guideKimi: "Kimi CLI 历史",
      guideLan: "局域网访问",
      guideTailscale: "Tailscale 访问",
      guideMultiMachine: "多机同步",
      guideUsage: "用量与成本核算",
      guideBackground: "后台服务",
      changelog: "更新日志",
      docs: "文档",
      issues: "问题反馈",
      blog: "XingKaiXin 的博客",
      blogUrl: "https://xingkaixin.me/",
      agentDump: "Agent Dump",
    },
  },
  en: {
    meta: {
      title: "CodeSesh — Local Session Viewer: Claude Code, Codex & Cursor",
      description: `Search, replay, and track token costs for Claude Code, Codex, Cursor, and ${agentCount - 3} local AI coding agents. Open-source local Web UI, no account.`,
    },
    header: {
      tour: "Tour",
      capabilities: "Capabilities",
      hub: "Multi-machine",
      agents: "Agents",
      changelog: "Changelog",
      faq: "FAQ",
      github: "GitHub",
      languageLabel: "Language",
      themeLabel: "Theme",
      themeLight: "Light",
      themeDark: "Dark",
      themeSystem: "System",
      themeSwitchTo: ". Switch to {next}.",
      soundLabel: "Sound",
      soundOn: "On",
      soundOff: "Off",
      soundSwitchTo: ". Turn {next}.",
    },
    hero: {
      eyebrow: `Local / Zero config / ${agentCount} agents`,
      title: ["Search & replay every", "local AI coding session"],
      body: `Automatically discover local history from Claude Code, Codex, Cursor, and ${agentCount - 3} other agents. Browse messages, tool calls, file changes, and costs by project.`,
      command: "npx codesesh",
      endpoint: "http://localhost:4521",
      copied: "Copied",
      copyFailed: "Copy failed. Copy the command manually.",
      copyCommand: "Copy command",
      previewCta: "Explore live preview",
      trustNote: "MIT open source · 100% local & read-only · No Node?",
      otherInstalls: "brew / curl / Scoop",
      moreAgents: "+{count} agents",
    },
    tour: {
      sampleLabel: "Sample data",
      range: "Sample data time range",
      overview: "Overview demo interface",
      projects: "Project tree demo interface",
      replay: "Session replay demo interface",
      filters: "Toggle message types on or off",
      visibleStatus: "Showing {count} messages",
      userMessages: "User",
      agentResponses: "Agent responses",
      toolCalls: "Tools",
    },
    scenes: [
      {
        title: "Open it and see where the week went",
        description:
          "Sessions, messages, tokens, cost, and recent activity come from one local index. Change the time window and the overview recomputes.",
      },
      {
        title: "Sessions go back where they belong",
        description:
          "Group history by repository and project, keep subagent sessions under their parent, and aggregate messages, tokens, and cost by hierarchy.",
      },
      {
        title: "Replay the complete path of a task",
        description:
          "Read messages, tool calls, and file changes in sequence, then use type filters and file tracking to find the context that matters.",
      },
    ],
    features: {
      title: ["Discover, organize, recover, replay.", "History becomes useful after all four."],
      groups: [
        {
          title: "Discover",
          items: [
            {
              icon: "play",
              title: "Zero configuration",
              description: "Run one command and scan supported agent sessions on your filesystem.",
            },
            {
              icon: "eye",
              title: "Unified timeline",
              description: `Browse histories from ${agentCount} AI coding agents in one interface.`,
            },
            {
              icon: "timer",
              title: "Live refresh",
              description: "Add local session changes to the index without restarting the UI.",
            },
          ],
        },
        {
          title: "Organize",
          items: [
            {
              icon: "list-tree",
              title: "Project and session tree",
              description: "Group by repository and keep subagent sessions under their parent.",
            },
            {
              icon: "tags",
              title: "Smart tags",
              description: "Label fixes, refactors, features, tests, docs, planning, and more.",
            },
            {
              icon: "bookmark",
              title: "Session aliases",
              description:
                "Give key sessions memorable names that persist in search and bookmarks.",
            },
          ],
        },
        {
          title: "Recover",
          items: [
            {
              icon: "search",
              title: "Structured global search",
              description:
                "Search titles, messages, tool output, and paths, then filter the results.",
            },
            {
              icon: "file",
              title: "File activity index",
              description: "Start with a file and find sessions that read or changed it.",
            },
            {
              icon: "keyboard",
              title: "Keyboard navigation",
              description: "Switch views, focus search, and move through groups from the keyboard.",
            },
          ],
        },
        {
          title: "Replay",
          items: [
            {
              icon: "terminal",
              title: "Full conversation replay",
              description: "Keep messages, tool calls, and reasoning steps in sequence.",
            },
            {
              icon: "bar-chart-3",
              title: "Cost and token visibility",
              description: "Compare tokens, cache hits, recorded cost, and model estimates.",
            },
            {
              icon: "database",
              title: "Local SQLite index",
              description:
                "Use one local database for fast restore, search, and schema migrations.",
            },
          ],
        },
      ],
    },
    faq: {
      title: "Frequently asked questions",
      items: [
        {
          question: "What is CodeSesh?",
          answer: `CodeSesh is a local developer tool for discovering, aggregating, searching, and replaying AI coding session history. It turns local records from ${agentNamesEn} into a project-aware engineering memory layer.`,
        },
        {
          question: "Does CodeSesh upload local AI session data?",
          answer:
            "In default standalone mode, session data stays on your computer in a local SQLite index. Optional Workers send session content and metadata, including paths, usage, and costs, to your configured self-hosted Hub. Attachments and source files are not transferred. No account is required, and no session telemetry is collected.",
        },
        {
          question: "How do I install and start CodeSesh?",
          answer:
            "Run npx codesesh in a terminal. CodeSesh scans supported local AI coding sessions and opens its Web UI at http://localhost:4521. If the default port is busy, it tries the next available port. The npm launcher requires Node.js 22 or later. The standalone native executable does not require Node.",
          link: { href: "/guides/session-history/", label: "Session history guide" },
        },
        {
          question: "Why is a session missing?",
          answer:
            "CodeSesh opens with sessions active in the last 7 days and keeps scanning older history in the background. Switch the time range in the UI to 30 days, 90 days, All, or a custom range to see older sessions. Until the first scan finishes, older records may be incomplete. If a session is still missing, check the agent filter, source files, and custom data directories. CodeSesh cannot recover deleted source records.",
          link: {
            href: "/guides/session-history/#troubleshooting",
            label: "Troubleshoot missing sessions",
          },
        },
        {
          question: "How does CodeSesh stay responsive with a large history?",
          answer:
            "The first scan persists backfill progress and can resume after interruption. Later starts restore from the local SQLite cache, while file watchers incrementally update changed sessions. Long conversation timelines use viewport virtualization instead of rendering every message at once.",
        },
      ],
    },
    cta: {
      github: "GitHub",
    },
    footer: {
      note: "MIT licensed. Session data and SQLite indexes stay on your machine.",
      productHeading: "Product",
      guidesHeading: "Guides",
      openSourceHeading: "Open source",
      guideStart: "Getting started",
      guideHistory: "Session history",
      guideClaude: "Claude Code history",
      guideClaudeReplay: "Claude Code replay",
      guideClaudeCost: "Claude Code token costs",
      guideCodex: "Codex history",
      guideCursor: "Cursor history",
      guideOpenCode: "OpenCode history",
      guideGemini: "Gemini CLI history",
      guideAntigravity: "Antigravity history",
      guidePi: "Pi history",
      guideDroid: "Droid history",
      guideKimi: "Kimi CLI history",
      guideLan: "LAN access",
      guideTailscale: "Tailscale access",
      guideMultiMachine: "Multi-machine sync",
      guideUsage: "Usage and costs",
      guideBackground: "Background services",
      changelog: "Changelog",
      docs: "Docs",
      issues: "Issues",
      blog: "XingKaiXin's Blog",
      blogUrl: "https://xingkaixin.me/en/",
      agentDump: "Agent Dump",
    },
  },
  ja: {
    meta: {
      title: "CodeSesh — Claude Code・Codex・Cursor ローカル履歴ビューアー",
      description: `Claude Code、Codex、Cursorなど${agentCount}種のAIコーディング履歴をローカルで横断検索・再生。トークン消費量やコストも可視化。無料・オープンソース・アカウント不要。`,
    },
    header: {
      tour: "製品ツアー",
      capabilities: "機能",
      hub: "マルチマシン",
      agents: "対応エージェント",
      changelog: "更新履歴",
      faq: "FAQ",
      github: "GitHub",
      languageLabel: "言語",
      themeLabel: "テーマ",
      themeLight: "ライト",
      themeDark: "ダーク",
      themeSystem: "システム",
      themeSwitchTo: "。クリックして{next}に切り替えます。",
      soundLabel: "効果音",
      soundOn: "オン",
      soundOff: "オフ",
      soundSwitchTo: "。クリックして{next}にします。",
    },
    hero: {
      eyebrow: `ローカル実行 / 設定不要 / ${agentCount}エージェント`,
      title: ["ローカルの AI 開発履歴を、", "横断検索・再生する"],
      body: `Claude Code、Codex、Cursor など ${agentCount} 種類のローカル履歴を自動検出し、メッセージ、ツール呼び出し、ファイル変更、コストをプロジェクト別に整理します。`,
      command: "npx codesesh",
      endpoint: "http://localhost:4521",
      copied: "コピーしました",
      copyFailed: "コピーできませんでした。コマンドを手動でコピーしてください。",
      copyCommand: "コマンドをコピー",
      previewCta: "デモ画面を見る",
      trustNote: "MIT オープンソース · ローカル読み取り専用 · Node 不要版:",
      otherInstalls: "brew / curl / Scoop",
      moreAgents: "+{count} 種",
    },
    tour: {
      sampleLabel: "サンプルデータ",
      range: "サンプルデータの期間",
      overview: "概要のデモ画面",
      projects: "プロジェクトツリーのデモ画面",
      replay: "セッション再生のデモ画面",
      filters: "メッセージ種別の表示と非表示を切り替える",
      visibleStatus: "{count}件のメッセージを表示中",
      userMessages: "ユーザーメッセージ",
      agentResponses: "エージェントの応答",
      toolCalls: "ツール呼び出し",
    },
    scenes: [
      {
        title: "今週、何に時間を使ったかがひと目でわかる",
        description:
          "セッション、メッセージ、トークン、コスト、最近のアクティビティを1つのローカルインデックスから表示。期間を変えると、概要全体が再集計されます。",
      },
      {
        title: "セッションを、本来のプロジェクトへ",
        description:
          "リポジトリとプロジェクト単位で履歴をまとめ、サブエージェントのセッションを親セッションの下に保持。メッセージ、トークン、コストを階層ごとに集計します。",
      },
      {
        title: "タスクの全工程を時系列で再現",
        description:
          "メッセージ、ツール呼び出し、ファイル変更を発生順に表示。種別フィルターとファイル追跡で、必要なコンテキストをすばやく見つけられます。",
      },
    ],
    features: {
      title: [
        "取り込む、整理する、見つける、振り返る。",
        "4つがそろって、履歴は使える資産になる。",
      ],
      groups: [
        {
          title: "取り込む",
          items: [
            {
              icon: "play",
              title: "設定不要",
              description:
                "コマンドを1つ実行するだけで、ファイルシステム上の対応エージェントのセッションを自動検出します。",
            },
            {
              icon: "eye",
              title: "統合タイムライン",
              description: `${agentCount}種類のAIコーディングエージェントの履歴を1つの画面で確認できます。`,
            },
            {
              icon: "timer",
              title: "リアルタイム更新",
              description:
                "ローカルセッションの変更を自動的にインデックスへ反映し、画面を再起動せずに更新します。",
            },
          ],
        },
        {
          title: "整理する",
          items: [
            {
              icon: "list-tree",
              title: "プロジェクトとセッションツリー",
              description:
                "リポジトリ別にグループ化し、サブエージェントのセッションを親セッションの下に保持します。",
            },
            {
              icon: "tags",
              title: "スマートタグ",
              description:
                "修正、リファクタリング、機能、テスト、ドキュメント、計画などの作業を自動で分類します。",
            },
            {
              icon: "bookmark",
              title: "セッションの別名",
              description:
                "重要なセッションに覚えやすい名前を付け、検索やブックマークでも同じ名前を使えます。",
            },
          ],
        },
        {
          title: "見つける",
          items: [
            {
              icon: "search",
              title: "構造化グローバル検索",
              description:
                "タイトル、メッセージ、ツール出力、ファイルパスを検索し、プロジェクト、タグ、ツールで絞り込めます。",
            },
            {
              icon: "file",
              title: "ファイルアクティビティ索引",
              description:
                "ファイルを起点に、そのファイルを読み取りまたは変更したセッションを探せます。",
            },
            {
              icon: "keyboard",
              title: "キーボード操作",
              description:
                "表示の切り替え、検索へのフォーカス、グループ間の移動をキーボードだけで行えます。",
            },
          ],
        },
        {
          title: "振り返る",
          items: [
            {
              icon: "terminal",
              title: "会話全体の再生",
              description: "メッセージ、ツール呼び出し、推論ステップを発生順に確認できます。",
            },
            {
              icon: "bar-chart-3",
              title: "コストとトークンの可視化",
              description:
                "トークン、キャッシュヒット、記録済みコスト、モデル別の推定値を並べて確認できます。",
            },
            {
              icon: "database",
              title: "ローカルSQLiteインデックス",
              description:
                "1つのローカルデータベースで、高速な復元、検索、スキーマ移行を支えます。",
            },
          ],
        },
      ],
    },
    faq: {
      title: "よくある質問",
      items: [
        {
          question: "CodeSeshとは何ですか？",
          answer: `CodeSeshは、AIコーディングのセッション履歴を検出、集約、検索、再生するためのローカル開発者ツールです。${agentNamesJa}のローカル記録を、プロジェクトに結び付いた開発履歴として整理します。`,
        },
        {
          question: "CodeSeshはローカルのAIセッションデータをアップロードしますか？",
          answer:
            "既定の単体モードでは、セッションデータは端末内のSQLiteインデックスに保持されます。任意のWorkerモードでは、本文、パス、使用量、コストなどのメタデータを、設定したセルフホストのHubへ送信します。添付ファイルや元のファイルは転送しません。アカウントは不要で、セッションのテレメトリも収集しません。",
        },
        {
          question: "CodeSeshをインストールして起動するには？",
          answer:
            "ターミナルでnpx codeseshを実行してください。対応するローカルAIコーディングセッションをスキャンし、http://localhost:4521 でWeb UIを開きます。既定のポートが使用中の場合は、次に利用可能なポートを試します。npmランチャーにはNode.js 22以降が必要です。単体のネイティブ実行ファイルにNodeは不要です。",
          link: { href: "/ja/guides/session-history/", label: "会話履歴の検索ガイド" },
        },
        {
          question: "会話が見つからないのはなぜですか？",
          answer:
            "起動直後は直近7日間に活動があった会話を表示し、それより古い履歴はバックグラウンドでスキャンを続けます。画面の期間を30日、90日、全期間、またはカスタム期間に切り替えると、古い会話も表示できます。初回スキャンが終わるまでは古い記録が揃っていない場合があります。それでも見つからない場合は、エージェントのフィルター、元ファイル、独自のデータ保存先を確認してください。削除された元の記録は復元できません。",
          link: {
            href: "/ja/guides/session-history/#troubleshooting",
            label: "会話が見つからない場合の確認手順",
          },
        },
        {
          question: "大量の履歴があっても快適に動作しますか？",
          answer:
            "初回スキャンではバックフィルの進捗を保存し、中断後も再開できます。次回以降はローカルSQLiteキャッシュから復元し、ファイル監視によって変更されたセッションだけを増分更新します。長い会話は、すべてのメッセージを一度に描画せず、表示領域に合わせて仮想化されます。",
        },
      ],
    },
    cta: {
      github: "GitHub",
    },
    footer: {
      note: "MITライセンス。セッションデータと SQLite 索引はローカルに保持されます。",
      productHeading: "製品",
      guidesHeading: "使い方",
      openSourceHeading: "オープンソース",
      guideStart: "はじめ方",
      guideHistory: "会話履歴の探し方",
      guideClaude: "Claude Code 履歴",
      guideClaudeReplay: "Claude Code セッション再生",
      guideClaudeCost: "Claude Code トークン・コスト",
      guideCodex: "Codex 履歴",
      guideCursor: "Cursor 履歴",
      guideOpenCode: "OpenCode 履歴",
      guideGemini: "Gemini CLI 履歴",
      guideAntigravity: "Antigravity 履歴",
      guidePi: "Pi 履歴",
      guideDroid: "Droid 履歴",
      guideKimi: "Kimi CLI 履歴",
      guideLan: "LAN アクセス",
      guideTailscale: "Tailscale アクセス",
      guideMultiMachine: "マルチマシン同期",
      guideUsage: "使用量とコスト",
      guideBackground: "バックグラウンド実行",
      changelog: "更新履歴",
      docs: "ドキュメント",
      issues: "問題を報告",
      blog: "XingKaiXin のブログ",
      blogUrl: "https://xingkaixin.me/en/",
      agentDump: "Agent Dump",
    },
  },
} satisfies Record<Locale, LandingCopy>;
