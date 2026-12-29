import type { AgentPreviewKey } from "../components/GuidePreview.astro";
import { localeConfig, locales, siteUrl, type FAQItem, type Locale } from "./landing";

interface GuideLocaleCopy {
  title: string;
  description: string;
  faq?: FAQItem[];
}

interface GuideQuickAnswer {
  storagePath: string;
  nativeCommand?: string;
  nativeNote?: Record<Locale, string>;
  searchCommand: string;
}

interface Guide {
  slug: string;
  category: "start" | "connect" | "understand";
  published: string;
  updated: string;
  quickCommand?: string;
  quickAnswer?: GuideQuickAnswer;
  previewAgent?: AgentPreviewKey;
  copy: Record<Locale, GuideLocaleCopy>;
}

export const guides: Guide[] = [
  {
    slug: "getting-started",
    category: "start",
    published: "2026-10-03",
    updated: "2026-11-24",
    copy: {
      en: {
        title: "Install CodeSesh and browse AI coding sessions",
        description:
          "Install CodeSesh on macOS, Linux, or Windows. Choose npm or a standalone binary, open local Claude Code and Codex history, and select a time range.",
      },
      zh: {
        title: "安装 CodeSesh，浏览本地 AI 编码会话",
        description:
          "在 macOS、Linux 或 Windows 上安装 CodeSesh。选择 npm 或独立可执行文件，查看 Claude Code、Codex 历史，并设置时间和项目范围。",
      },
      ja: {
        title: "CodeSesh をインストールして AI コーディング履歴を見る",
        description:
          "macOS、Linux、Windows で CodeSesh を起動する手順。npm と単体バイナリの選び方、Claude Code や Codex の履歴、期間とプロジェクトの指定を説明します。",
      },
    },
  },
  {
    slug: "session-history",
    category: "start",
    published: "2026-10-03",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --days 0",
    copy: {
      en: {
        title: "Compare AI Coding Agent Session History Paths",
        description:
          "Compare default local storage paths and environment overrides across 21 AI coding agents, and search past sessions across tools in one Web UI.",
        faq: [
          {
            question: "How do I find a past conversation when I forgot which agent I used?",
            answer:
              "Run npx codesesh --days 0 to index supported local agents into one searchable Web UI. You can search prompts, tool output, and touched file paths across all repositories and tools, or open a dedicated guide for each tool.",
          },
          {
            question: "Why does npx codesesh only show recent conversations at first?",
            answer:
              "By default, CodeSesh opens with sessions active in the last 7 local calendar days while older history scans in the background. Run npx codesesh --days 0 or switch the time range in the UI to view all indexed history.",
          },
          {
            question: "Can CodeSesh recover deleted AI coding sessions?",
            answer:
              "No. CodeSesh is a read-only viewer and local search index. It keeps already-indexed records if a source disappears temporarily, but it cannot recover transcripts deleted before they were scanned.",
          },
        ],
      },
      zh: {
        title: "AI 编码 Agent 本地历史路径总表与跨工具搜索",
        description:
          "汇总 21 种本地 AI 编码 Agent 的默认历史路径与环境变量覆盖，解决忘记所用工具或跨仓库查找旧对话的问题，并用 CodeSesh 统一检索。",
        faq: [
          {
            question: "不记得某次改动用的是哪个 AI 编码工具，怎么找回对话？",
            answer:
              "运行 npx codesesh --days 0，CodeSesh 会将本机受支持的多个 Agent 会话汇总到同一个可检索的本地 Web 界面，支持跨仓库搜索消息正文、命令输出和文件路径；单个工具的目录与恢复细节可查看对应专题指南。",
          },
          {
            question: "为什么默认运行 npx codesesh 只看到最近几天的对话？",
            answer:
              "默认命令只展示最近 7 个本地日历日内活跃的会话，更早的历史会在后台继续扫描。运行 npx codesesh --days 0 或在界面切换时间范围为「全部」，即可查看所有历史。",
          },
          {
            question: "CodeSesh 能恢复已经被删掉的会话记录吗？",
            answer:
              "不能。CodeSesh 是只读查看器和本地搜索索引，不会修改原始文件，也无法恢复在扫描前已被 Agent 删除的本地历史记录。",
          },
        ],
      },
      ja: {
        title: "AI コーディング履歴の保存先比較表と横断検索",
        description:
          "21 種のローカル AI コーディングエージェントの既定保存先と環境変数を一覧比較し、ツールをまたいで過去の会話を CodeSesh で横断検索する方法を整理します。",
        faq: [
          {
            question:
              "どの AI エージェントで作業したか覚えていない場合、どうやって履歴を探せますか？",
            answer:
              "npx codesesh --days 0 を実行すると、対応する複数のローカルエージェントの履歴を 1 つの Web UI に索引化し、リポジトリ横断で本文・ツール出力・ファイルパスを検索できます。個別ツールの詳細は各専用ガイドを参照してください。",
          },
          {
            question: "npx codesesh で最近の会話しか表示されないのはなぜですか？",
            answer:
              "既定ではローカル日付で直近 7 日間に活動があった会話だけを表示し、古い履歴はバックグラウンドで取り込みます。npx codesesh --days 0 で起動するか、画面の期間を「全期間」に切り替えてください。",
          },
          {
            question: "削除された AI コーディング履歴を CodeSesh で復元できますか？",
            answer:
              "できません。CodeSesh は読み取り専用のビューアーと検索インデックスです。スキャン前に元の保存先から削除されたファイルは復元できません。",
          },
        ],
      },
    },
  },
  {
    slug: "claude-code-session-history",
    category: "start",
    published: "2026-11-22",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --agent claudecode --days 0",
    quickAnswer: {
      storagePath: "~/.claude/projects/",
      nativeCommand: "claude --resume",
      searchCommand: "npx codesesh --agent claudecode --days 0",
    },
    previewAgent: "claude-code",
    copy: {
      en: {
        title: "Claude Code Session History: Find, Store & Resume",
        description:
          "Find where Claude Code stores conversations (~/.claude/projects/), list or resume past sessions with claude --resume, and search across projects.",
        faq: [
          {
            question: "Where is Claude Code history stored on disk?",
            answer:
              "Claude Code stores full session transcripts as JSONL files under ~/.claude/projects/<encoded-project-path>/<session-id>.jsonl, with subagent runs in nested subagents/ directories. Prompt input history is stored separately in ~/.claude/history.jsonl. If CLAUDE_CONFIG_DIR is set, Claude Code uses that directory instead of ~/.claude.",
          },
          {
            question: "How do I open a previous session in Claude Code?",
            answer:
              "Run claude --continue (or claude -c) in the same project directory to reopen the latest conversation, or run claude --resume to pick from past sessions interactively. If you know the session ID, run claude --resume <session-id>, or use /resume inside an active Claude Code session.",
          },
          {
            question: "What is the difference between history.jsonl and projects/*.jsonl?",
            answer:
              "~/.claude/history.jsonl only records your prompt inputs and metadata for terminal history recall. The full conversation—assistant replies, tool calls, tool output, reasoning, and token usage—lives in ~/.claude/projects/<project>/<session-id>.jsonl.",
          },
          {
            question: "Why are my old or archived Claude Code sessions missing?",
            answer:
              "Claude Code automatically deletes local session transcripts after its configured cleanupPeriodDays retention window (30 days by default in ~/.claude/settings.json). Sessions can also appear missing if you ran Claude Code from a different directory or with a different CLAUDE_CONFIG_DIR.",
          },
        ],
      },
      zh: {
        title: "Claude Code 历史会话查看与搜索：目录、恢复命令与成本",
        description:
          "查找 ~/.claude/projects/ 与 history.jsonl，按项目搜索和回放 Claude Code 历史会话、统计 Token 与估算成本，并一键复制 claude --resume 命令。",
        faq: [
          {
            question: "Claude Code 的历史对话保存在本地哪里？",
            answer:
              "完整会话以 JSONL 文件保存在 ~/.claude/projects/<项目路径编码>/<session-id>.jsonl，子 Agent 记录在对应会话的 subagents/ 子目录下；终端输入历史则单独记录在 ~/.claude/history.jsonl。如果设置了 CLAUDE_CONFIG_DIR，根目录会替换为该路径。",
          },
          {
            question: "如何在 Claude Code 中打开之前的会话？",
            answer:
              "在原项目目录运行 claude --continue（或 claude -c）可直接继续最近一次对话；运行 claude --resume 会打开交互式列表选择历史会话；已知会话 ID 时可运行 claude --resume <session-id>，也可以在对话内输入 /resume 切换。",
          },
          {
            question: "history.jsonl 和 projects/*.jsonl 有什么区别？",
            answer:
              "~/.claude/history.jsonl 只保存用户输入过的提示词和基础索引，方便命令行回溯；完整的助手回复、工具调用、命令输出、思考过程和 Token 用量都保存在 ~/.claude/projects/ 下的会话 JSONL 文件中。",
          },
          {
            question: "为什么较早的 Claude Code 会话不见了？",
            answer:
              "Claude Code 会按 ~/.claude/settings.json 中的 cleanupPeriodDays 自动清理旧的本地会话文件（默认 30 天）。此外，切换了工作目录或使用了不同的 CLAUDE_CONFIG_DIR 也会导致原生 --resume 列表看不到旧记录。",
          },
        ],
      },
      ja: {
        title: "Claude Code 会話履歴の保存場所・再開・横断検索ガイド",
        description:
          "~/.claude/projects/ の JSONL ログをプロジェクト別に横断検索・再生し、トークン使用量と推定コストの確認、claude --resume での再開手順を解説します。",
        faq: [
          {
            question: "Claude Code の会話履歴はどこに保存されていますか？",
            answer:
              "完全なセッション記録は ~/.claude/projects/<プロジェクトパス>/<session-id>.jsonl に保存され、サブエージェントの記録はその配下の subagents/ に置かれます。プロンプト入力履歴は ~/.claude/history.jsonl に分かれています。CLAUDE_CONFIG_DIR が設定されている場合はそのディレクトリが使われます。",
          },
          {
            question: "Claude Code で以前のセッションを開くにはどうすればよいですか？",
            answer:
              "同じプロジェクトディレクトリで claude --continue（または claude -c）を実行すると直近の会話を再開できます。一覧から選ぶ場合は claude --resume、セッション ID がわかっている場合は claude --resume <session-id>、セッション中なら /resume を使います。",
          },
          {
            question: "history.jsonl と projects/*.jsonl の違いは何ですか？",
            answer:
              "~/.claude/history.jsonl は入力プロンプトの履歴のみを記録します。応答本文、ツール呼び出し、実行結果、推論ステップ、トークン使用量を含む完全な記録は ~/.claude/projects/ 配下の JSONL ファイルに保存されます。",
          },
          {
            question: "古い Claude Code セッションが見つからないのはなぜですか？",
            answer:
              "Claude Code は ~/.claude/settings.json の cleanupPeriodDays（既定では 30 日）を過ぎたローカル履歴を自動削除します。また、別の作業ディレクトリや異なる CLAUDE_CONFIG_DIR で起動していた場合も一覧に表示されません。",
          },
        ],
      },
    },
  },
  {
    slug: "claude-code-session-replay",
    category: "start",
    published: "2026-12-26",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --agent claudecode --days 0",
    quickAnswer: {
      storagePath: "~/.claude/projects/",
      nativeCommand: "claude --resume",
      searchCommand: "npx codesesh --agent claudecode --days 0",
    },
    previewAgent: "claude-code",
    copy: {
      en: {
        title: "Claude Code Session Replay: Tools & Subagents",
        description:
          "Replay local Claude Code JSONL transcripts step by step: inspect thinking, tool calls, edited files, nested subagents, and export to Markdown.",
        faq: [
          {
            question: "Does replaying a Claude Code session re-run shell commands or edit files?",
            answer:
              "No. CodeSesh replays recorded JSONL transcripts in strictly read-only mode. It never executes Bash commands, invokes tools, or modifies your working tree or ~/.claude/projects/ files.",
          },
          {
            question: "Can CodeSesh replay very long Claude Code sessions without lagging?",
            answer:
              "Yes. Long timelines load in 200-message pages and virtualize rendering, while Find in session still searches across unloaded pages and jumps straight to distant matches.",
          },
          {
            question: "How do I inspect what Claude Code subagents executed during a task?",
            answer:
              "CodeSesh reads <session>/subagents/*.jsonl and workflow runs under subagents/workflows/, matches .meta.json and toolUseId links, and nests child runs directly under the parent session so you can replay them in place.",
          },
          {
            question: "Can I export a replayed Claude Code conversation as Markdown?",
            answer:
              "Yes. From any session detail page you can click Copy as Markdown or Download .md, or open the Session Receipt for a quick summary of messages, tool calls, and estimated cost.",
          },
        ],
      },
      zh: {
        title: "Claude Code 会话回放指南：工具调用、文件改动与子 Agent 复盘",
        description:
          "在本地按时间线完整回放 Claude Code 历史会话：筛选消息、思考过程与工具输出，按文件路径反查改过哪次对话，展开嵌套子 Agent，并支持会内查找与 Markdown 导出。",
        faq: [
          {
            question: "回放 Claude Code 会话会重新执行里面的 Bash 命令或修改代码吗？",
            answer:
              "不会。CodeSesh 全程只读解析本地 JSONL 历史记录，不会重新执行任何命令或工具，也不会改动你的代码仓库和 ~/.claude/projects/ 原始文件。",
          },
          {
            question: "几百条消息的超长 Claude Code 会话回放会卡顿吗？",
            answer:
              "不会。长会话按每页 200 条分页加载并做视口虚拟化，同时「在会话中查找」支持跨未加载页面检索并直接跳转到远处的命中消息。",
          },
          {
            question: "如何在回放里查看 Claude Code 启动的子 Agent 执行了什么？",
            answer:
              "CodeSesh 会自动读取 <session>/subagents/*.jsonl 及工作流子目录里的 .meta.json 与 toolUseId，把子 Agent 挂在父会话下方，展开即可按时间线回放子任务的提示词与工具输出。",
          },
          {
            question: "能把回放好的 Claude Code 对话导出成 Markdown 吗？",
            answer:
              "可以。在会话详情页的操作菜单中支持直接「复制为 Markdown」或「下载 .md」，也可以打开「会话小票」查看消息数、工具调用和估算成本摘要。",
          },
        ],
      },
      ja: {
        title: "Claude Code セッション再生：ツール・変更ファイル・サブ確認",
        description:
          "ローカルの Claude Code 会話を時系列で再生。推論、ツール出力、変更ファイル逆引き、サブエージェント階層、セッション内検索と Markdown 出力を解説します。",
        faq: [
          {
            question: "Claude Code のセッション再生でコマンド再実行やファイル変更は起きますか？",
            answer:
              "起きません。CodeSesh はローカルの JSONL ログを読み取り専用で表示するだけで、Bash コマンドの再実行やソースコード・~/.claude/projects/ の書き換えは一切行いません。",
          },
          {
            question: "数百メッセージある長い Claude Code 会話でも快適に再生できますか？",
            answer:
              "はい。長い会話は 200 件単位のページ読み込みと仮想化表示で軽快に動作し、セッション内検索は未読み込みページの一致も含めて直接ジャンプできます。",
          },
          {
            question: "タスク中に起動した Claude Code サブエージェントの実行内容も見られますか？",
            answer:
              "はい。<session>/subagents/*.jsonl や subagents/workflows/ の記録を .meta.json と toolUseId で紐づけ、親セッション配下にネスト表示してそのまま再生できます。",
          },
          {
            question: "再生した Claude Code の会話を Markdown で書き出せますか？",
            answer:
              "はい。詳細画面のメニューから「Markdown としてコピー」または「.md をダウンロード」を実行でき、セッションのレシートで要約も確認できます。",
          },
        ],
      },
    },
  },
  {
    slug: "codex-session-history",
    category: "start",
    published: "2026-11-22",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --agent codex --days 0",
    quickAnswer: {
      storagePath: "~/.codex/sessions/",
      nativeCommand: "codex resume",
      searchCommand: "npx codesesh --agent codex --days 0",
    },
    previewAgent: "codex",
    copy: {
      en: {
        title: "Codex CLI History: List, Find & Resume Sessions",
        description:
          "Find ~/.codex/sessions/ and archived_sessions, list or resume past threads with codex resume, and search Codex CLI transcripts across all repos.",
        faq: [
          {
            question: "Where does Codex store session history files?",
            answer:
              "Codex saves active session transcripts as rollout-*.jsonl inside date-nested directories under ~/.codex/sessions/YYYY/MM/DD/, keeps thread titles in ~/.codex/session_index.jsonl, and moves archived threads to ~/.codex/archived_sessions/. Setting CODEX_HOME changes ~/.codex to that root.",
          },
          {
            question: "How do I list or resume a previous Codex session from the CLI?",
            answer:
              "Run codex resume to open the interactive session picker, codex resume --last to jump back into your most recent session, or codex resume <session-id> when you already have the thread ID. Codex does not use a --continue flag; codex resume --last is the equivalent.",
          },
          {
            question: "Does CodeSesh read ~/.codex/archived_sessions/?",
            answer:
              "Yes. CodeSesh scans both ~/.codex/sessions/ and ~/.codex/archived_sessions/ (or under $CODEX_HOME if set) by default, including compressed rollout-*.jsonl.zst archives, while preserving session identity across archiving and compression.",
          },
          {
            question: "How do I search Codex history across multiple repositories?",
            answer:
              "Run npx codesesh --agent codex --days 0. CodeSesh indexes every local Codex rollout-*.jsonl file into SQLite so you can search prompts, assistant replies, shell output, and touched file paths across all repositories and copy worktree-aware codex resume commands.",
          },
          {
            question: "Why does codex resume not show a session from another directory?",
            answer:
              "Codex scopes interactive resume lists to the current repository or working directory by default. Check ~/.codex/sessions/ and ~/.codex/archived_sessions/ directly or open CodeSesh with npx codesesh --agent codex --days 0 to browse all repositories and copy the exact worktree-aware resume command.",
          },
        ],
      },
      zh: {
        title: "Codex CLI 历史对话查看：目录、归档与 codex resume",
        description:
          "定位 ~/.codex/sessions/ 与 archived_sessions 归档对话，掌握 codex resume 与 --last 恢复命令，并用 CodeSesh 跨仓库全文搜索历史。",
        faq: [
          {
            question: "Codex 的会话历史文件保存在哪个目录？",
            answer:
              "活跃会话以 rollout-*.jsonl 格式按日期存放在 ~/.codex/sessions/YYYY/MM/DD/，会话标题索引位于 ~/.codex/session_index.jsonl，归档会话位于 ~/.codex/archived_sessions/。如果设置了 CODEX_HOME，则以该目录替代 ~/.codex。",
          },
          {
            question: "如何在命令行列出或恢复之前的 Codex 会话？",
            answer:
              "运行 codex resume 可打开交互式列表选择历史会话，运行 codex resume --last 直接回到最近一次会话（Codex 没有 --continue 参数，对应命令就是 --last），已知 ID 时可运行 codex resume <session-id>。",
          },
          {
            question: "CodeSesh 会扫描 ~/.codex/archived_sessions/ 吗？",
            answer:
              "会。CodeSesh 默认同时扫描 ~/.codex/sessions/ 与 ~/.codex/archived_sessions/（设置了 CODEX_HOME 时为对应根目录），也支持读取压缩后的 rollout-*.jsonl.zst 归档，并在归档与压缩前后保持会话身份一致。",
          },
          {
            question: "怎么跨项目全文搜索 Codex 历史对话？",
            answer:
              "运行 npx codesesh --agent codex --days 0。CodeSesh 会把本地所有 rollout-*.jsonl 建立 SQLite 索引，支持按关键词、命令输出和文件路径跨仓库检索，并可一键复制带目录上下文的 codex resume 命令。",
          },
          {
            question: "为什么 codex resume 看不到其他目录或已归档的会话？",
            answer:
              "Codex 原生交互列表默认只关注当前仓库或活跃会话，换了目录、切了 git worktree 或已移入 archived_sessions/ 的对话往往不会直接出现。用 npx codesesh --agent codex --days 0 可以统一检索全部目录与归档，并复制带正确路径的恢复命令。",
          },
        ],
      },
      ja: {
        title: "Codex CLI 過去のセッション一覧・保存場所・再開コマンド",
        description:
          "~/.codex/sessions/ と archived_sessions の場所、codex resume や --last での一覧・再開手順、CodeSesh によるリポジトリ横断検索を解説。",
        faq: [
          {
            question: "Codex のセッション履歴はどこに保存されますか？",
            answer:
              "アクティブな履歴は ~/.codex/sessions/YYYY/MM/DD/ 配下に rollout-*.jsonl として保存され、タイトル索引は ~/.codex/session_index.jsonl、アーカイブ済みは ~/.codex/archived_sessions/ に置かれます。CODEX_HOME を設定している場合はそのルートが使われます。",
          },
          {
            question: "CLI から過去の Codex セッションを一覧表示・再開するには？",
            answer:
              "codex resume で対話式ピッカーを開き、codex resume --last で直前のセッションに戻れます（--continue ではなく --last を使います）。セッション ID がある場合は codex resume <session-id> を直接実行します。",
          },
          {
            question: "CodeSesh は ~/.codex/archived_sessions/ もスキャンしますか？",
            answer:
              "はい。CodeSesh は既定で ~/.codex/sessions/ と ~/.codex/archived_sessions/（CODEX_HOME 設定時はその配下）の両方をスキャンします。圧縮された rollout-*.jsonl.zst にも対応し、アーカイブや圧縮をまたいでもセッション識別を保持します。",
          },
          {
            question: "複数リポジトリをまたいで Codex の履歴を検索するには？",
            answer:
              "npx codesesh --agent codex --days 0 を実行してください。ローカルの rollout-*.jsonl を SQLite に索引化し、プロンプト本文、コマンド出力、ファイルパスを横断検索でき、codex resume コマンドもそのままコピーできます。",
          },
          {
            question: "別ディレクトリやアーカイブ済みの Codex セッションが一覧に出ないのは？",
            answer:
              "codex resume のピッカーは既定で現在の作業ディレクトリ中心に表示され、archived_sessions/ に移ったスレッドも隠れます。npx codesesh --agent codex --days 0 なら全リポジトリとアーカイブをまとめて検索し、ディレクトリ付きの再開コマンドをコピーできます。",
          },
        ],
      },
    },
  },
  {
    slug: "cursor-session-history",
    category: "start",
    published: "2026-11-27",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --agent cursor --days 0",
    quickAnswer: {
      storagePath: "globalStorage/state.vscdb",
      nativeNote: {
        en: "Agents sidebar → Archived filter",
        zh: "Agents 侧边栏 → Archived 筛选",
        ja: "Agents サイドバー → Archived フィルター",
      },
      searchCommand: "npx codesesh --agent cursor --days 0",
    },
    previewAgent: "cursor",
    copy: {
      en: {
        title: "Cursor Chat History: Archived & state.vscdb",
        description:
          "Find archived Cursor Composer chats and globalStorage/state.vscdb on macOS, Linux, and Windows, and search past Cursor sessions locally.",
        faq: [
          {
            question: "Where does Cursor store chat and Composer history?",
            answer:
              "Cursor stores local chat and Composer sessions inside globalStorage/state.vscdb under ~/Library/Application Support/Cursor/User on macOS, ~/.config/Cursor/User on Linux, and %APPDATA%\\Cursor\\User on Windows. Export CURSOR_DATA_PATH if you use a custom data directory.",
          },
          {
            question: "Where can I find archived chats in Cursor?",
            answer:
              "Archived chats are hidden from the default active sidebar list in Cursor, so enable the Archived filter in the Agents sidebar (or open the archive icon in versions that show it) to view them inside the editor. CodeSesh indexes and searches records stored in globalStorage/state.vscdb across workspaces via npx codesesh --agent cursor --days 0; if Cursor writes JSONL agent transcripts under ~/.cursor/projects/<project>/agent-transcripts/, you can also inspect those files directly on disk.",
          },
          {
            question: "How do I search Cursor chat history across projects?",
            answer:
              "Run npx codesesh --agent cursor --days 0. CodeSesh reads Cursor's state.vscdb in read-only mode, parses Composer conversations and tool calls, and lets you search prompts, replies, tool outputs, and file paths across all workspaces in a local Web UI.",
          },
          {
            question: "Does CodeSesh modify Cursor's state.vscdb database?",
            answer:
              "No. CodeSesh opens globalStorage/state.vscdb strictly in read-only mode and writes its search index to a separate local SQLite database. Your Cursor editor data is never altered.",
          },
          {
            question: "Can I view Cursor history together with Claude Code and Codex?",
            answer:
              "Yes. Run npx codesesh --days 0 without the --agent flag to index Cursor alongside Claude Code, Codex, OpenCode, Gemini CLI, and all other supported local agents in one project-aware timeline.",
          },
        ],
      },
      zh: {
        title: "Cursor 历史与归档对话搜索：state.vscdb 位置与查看指南",
        description:
          "查找 Cursor 在 macOS、Linux 与 Windows 上的历史和归档对话（state.vscdb），并用 CodeSesh 只读解析和跨项目搜索回放 Composer 会话。",
        faq: [
          {
            question: "Cursor 的聊天和 Composer 历史保存在本地哪里？",
            answer:
              "Cursor 将对话记录保存在用户数据目录下的 globalStorage/state.vscdb 中：macOS 为 ~/Library/Application Support/Cursor/User，Linux 为 ~/.config/Cursor/User，Windows 为 %APPDATA%\\Cursor\\User。自定义目录可通过 CURSOR_DATA_PATH 指定。",
          },
          {
            question: "Cursor 归档（Archived）的历史对话在哪里找？",
            answer:
              "归档后的对话会从 Cursor 默认活跃侧边栏隐藏；在编辑器的 Agents 侧边栏开启 Archived 筛选（部分版本通过归档图标进入）即可查看。CodeSesh 通过 npx codesesh --agent cursor --days 0 跨工作区检索 globalStorage/state.vscdb 中可读的会话记录；若 Cursor 将部分 Agent 对话以 JSONL 保存在 ~/.cursor/projects/<project>/agent-transcripts/ 下，也可以直接查阅该目录。",
          },
          {
            question: "如何跨项目全文搜索 Cursor 的历史对话？",
            answer:
              "运行 npx codesesh --agent cursor --days 0。CodeSesh 会以只读模式解析 state.vscdb 中的 Composer 会话和工具调用，支持在本地 Web 界面跨仓库检索提示词、回复、工具输出和文件路径。",
          },
          {
            question: "CodeSesh 会修改 Cursor 的 SQLite 数据库吗？",
            answer:
              "不会。CodeSesh 始终以只读模式打开 state.vscdb，并把搜索索引保存在独立的本地 SQLite 数据库中，绝不会改动 Cursor 原始文件。",
          },
          {
            question: "可以把 Cursor 历史和 Claude Code、Codex 放一起查看吗？",
            answer:
              "可以。直接运行 npx codesesh --days 0，CodeSesh 会把 Cursor 与 Claude Code、Codex、OpenCode、Gemini CLI 等工具的记录按项目聚合到同一个界面中。",
          },
        ],
      },
      ja: {
        title: "Cursor チャット履歴・アーカイブはどこ？state.vscdb の保存場所と検索",
        description:
          "Cursor でアーカイブしたチャットや Composer 履歴（state.vscdb）の保存場所と探し方を解説。CodeSesh でワークスペース横断検索・再生する手順も紹介します。",
        faq: [
          {
            question: "Cursor のチャットや Composer の履歴はどこに保存されますか？",
            answer:
              "macOS では ~/Library/Application Support/Cursor/User、Linux では ~/.config/Cursor/User、Windows では %APPDATA%\\Cursor\\User 配下の globalStorage/state.vscdb に保存されます。独自パスを使う場合は CURSOR_DATA_PATH を設定します。",
          },
          {
            question: "Cursor のアーカイブしたチャットはどこにありますか？",
            answer:
              "アーカイブした会話は通常のアクティブ一覧から非表示になります。Cursor 内では Agents サイドバーで Archived フィルターを有効にする（一部バージョンではアーカイブアイコンから開く）と表示できます。CodeSesh（npx codesesh --agent cursor --days 0）は globalStorage/state.vscdb から読み取れる履歴をワークスペース横断で検索でき、~/.cursor/projects/<project>/agent-transcripts/ に保存される JSONL 記録はディスク上で直接確認できます。",
          },
          {
            question: "複数プロジェクトをまたいで Cursor の履歴を検索するには？",
            answer:
              "npx codesesh --agent cursor --days 0 を実行してください。state.vscdb を読み取り専用で解析し、すべてのワークスペースの会話本文、ツール出力、ファイルパスをローカル Web UI で横断検索できます。",
          },
          {
            question: "CodeSesh は Cursor の state.vscdb を書き換えますか？",
            answer:
              "いいえ。CodeSesh は常に読み取り専用で state.vscdb を開き、検索インデックスは別のローカル SQLite ファイルに保存するため、Cursor の元データには一切変更を加えません。",
          },
          {
            question: "Claude Code や Codex の履歴と一緒に閲覧できますか？",
            answer:
              "はい。--agent を指定せず npx codesesh --days 0 を実行すると、Cursor、Claude Code、Codex、OpenCode、Gemini CLI などの履歴を同じプロジェクトツリーに統合できます。",
          },
        ],
      },
    },
  },
  {
    slug: "opencode-session-history",
    category: "start",
    published: "2026-11-27",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --agent opencode --days 0",
    quickAnswer: {
      storagePath: "~/.local/share/opencode/opencode.db",
      nativeCommand: "opencode session list",
      searchCommand: "npx codesesh --agent opencode --days 0",
    },
    previewAgent: "opencode",
    copy: {
      en: {
        title: "OpenCode Session History: List, Store & Resume",
        description:
          "Locate opencode.db, list and reopen chats with opencode session list and opencode -s, or run full-text search across every repo with CodeSesh.",
        faq: [
          {
            question: "Where does OpenCode store local session history?",
            answer:
              "OpenCode stores sessions, messages, tool calls, reasoning, and recorded costs in an SQLite database at ~/.local/share/opencode/opencode.db (or $XDG_DATA_HOME/opencode/opencode.db). Set OPENCODE_DB to point to a custom database file.",
          },
          {
            question: "How do I list all OpenCode sessions and resume one from the CLI?",
            answer:
              "Run opencode session list to view local session IDs, then run opencode -s <session-id> to resume that conversation. Because native listing only shows IDs and titles, run npx codesesh --agent opencode --days 0 when you need full-text search across messages, tool output, and file paths.",
          },
          {
            question: "How can I inspect opencode.db safely with sqlite3?",
            answer:
              "Open the file in read-only URI mode—for example sqlite3 'file:~/.local/share/opencode/opencode.db?mode=ro' '.tables'—so you do not acquire write locks while OpenCode is running. V1 databases store threads in session, while V2 databases use session_v2 and session_message.",
          },
          {
            question: "Does CodeSesh support both OpenCode V1 and V2 databases?",
            answer:
              "Yes. CodeSesh reads OpenCode V1 (session), V2 (session_v2 and session_message), and databases mid-way through V1-to-V2 migration in read-only mode.",
          },
          {
            question: "Can CodeSesh show OpenCode token usage and recorded costs?",
            answer:
              "Yes. OpenCode records token totals and cost metadata in opencode.db, which CodeSesh surfaces by project, model, and date alongside full conversation replay.",
          },
        ],
      },
      zh: {
        title: "OpenCode 查看历史对话：会话列表、opencode.db 与恢复",
        description:
          "定位 opencode.db 并用 sqlite3 只读查看，掌握 opencode session list 与 opencode -s 恢复命令，或用 CodeSesh 跨仓库全文搜索与核对成本。",
        faq: [
          {
            question: "OpenCode 的本地会话历史保存在哪里？",
            answer:
              "OpenCode 将会话、消息、工具调用、推理步骤与记录成本保存在 ~/.local/share/opencode/opencode.db（设置 XDG_DATA_HOME 时位于 $XDG_DATA_HOME/opencode/opencode.db），也可以通过 OPENCODE_DB 指定自定义路径。",
          },
          {
            question: "如何在终端列出全部 OpenCode 会话并恢复某次对话？",
            answer:
              "先运行 opencode session list 查看本地会话 ID，再运行 opencode -s <session-id> 恢复。原生命令只列出标题和 ID；如需按报错、命令输出或文件路径跨仓库搜索，可运行 npx codesesh --agent opencode --days 0 并直接复制带目录上下文的恢复命令。",
          },
          {
            question: "怎么用 sqlite3 安全只读查看 opencode.db？",
            answer:
              "使用只读 URI 打开数据库（例如 sqlite3 \"file:$HOME/.local/share/opencode/opencode.db?mode=ro\" \".tables\"），避免与运行中的 OpenCode 冲突。V1 库把会话存在 session 表，V2 库使用 session_v2 与 session_message 表。",
          },
          {
            question: "CodeSesh 支持 OpenCode V1 和 V2 数据库吗？",
            answer:
              "支持。CodeSesh 以只读模式兼容 OpenCode V1（session）、V2（session_v2 / session_message）以及正在从 V1 迁移到 V2 的数据库。",
          },
          {
            question: "CodeSesh 能查看 OpenCode 的 Token 用量和费用吗？",
            answer:
              "可以。OpenCode 会在 opencode.db 中记录 Token 和成本信息，CodeSesh 会按项目、模型和日期汇总展示，并关联到完整会话回放。",
          },
        ],
      },
      ja: {
        title: "OpenCode セッション一覧・履歴の場所と再開コマンド",
        description:
          "opencode.db の場所と sqlite3 読み取り確認、opencode session list・opencode -s の再開手順、CodeSesh での横断検索を解説。",
        faq: [
          {
            question: "OpenCode のセッション履歴はどこに保存されますか？",
            answer:
              "~/.local/share/opencode/opencode.db（XDG_DATA_HOME 設定時は $XDG_DATA_HOME/opencode/opencode.db）に SQLite 形式で保存されます。OPENCODE_DB で任意のデータベースパスを指定することもできます。",
          },
          {
            question: "過去の OpenCode セッションを一覧表示して CLI から再開するには？",
            answer:
              "opencode session list でセッション ID を確認し、opencode -s <session-id> で再開します。本文やツール出力から横断検索したい場合は npx codesesh --agent opencode --days 0 を起動し、詳細画面から再開コマンドをコピーできます。",
          },
          {
            question: "sqlite3 で opencode.db を安全に読み取り確認できますか？",
            answer:
              "実行中の OpenCode と競合しないよう、sqlite3 \"file:$HOME/.local/share/opencode/opencode.db?mode=ro\" \".tables\" のように読み取り専用 URI で開いてください。V1 は session テーブル、V2 は session_v2 と session_message テーブルを使います。",
          },
          {
            question: "OpenCode の V1 と V2 の両方のデータベースに対応していますか？",
            answer:
              "はい。V1（session）、V2（session_v2 / session_message）、および V1 から V2 へ移行途中のデータベースを読み取り専用でサポートしています。",
          },
          {
            question: "OpenCode のトークン消費量や費用も確認できますか？",
            answer:
              "はい。opencode.db に記録されたトークン数とコストをプロジェクト・モデル・期間別に集計し、会話の再生画面とあわせて確認できます。",
          },
        ],
      },
    },
  },
  {
    slug: "gemini-cli-session-history",
    category: "start",
    published: "2026-11-27",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --agent gemini-cli --days 0",
    quickAnswer: {
      storagePath: "~/.gemini/tmp/",
      nativeCommand: "gemini --resume",
      searchCommand: "npx codesesh --agent gemini-cli --days 0",
    },
    previewAgent: "gemini-cli",
    copy: {
      en: {
        title: "Gemini CLI Session History: Storage & Resume",
        description:
          "Find where Gemini CLI stores chats under ~/.gemini/tmp/, reopen past sessions with gemini --resume, and search transcripts across projects.",
        faq: [
          {
            question: "Where does Gemini CLI store local chat history?",
            answer:
              "Gemini CLI stores local chat transcripts as JSON and JSONL files under ~/.gemini/tmp/<project-hash>/chats/. If GEMINI_CLI_HOME is set, both Gemini CLI and CodeSesh read from $GEMINI_CLI_HOME/.gemini/tmp/ instead.",
          },
          {
            question: "How do I reopen a previous Gemini CLI session?",
            answer:
              "Run gemini --resume inside the project directory, or pass a specific ID with gemini --resume <session-id>. CodeSesh lets you copy the exact resume command from any indexed Gemini CLI session.",
          },
          {
            question: "Why are folders under ~/.gemini/tmp/ named with hashes?",
            answer:
              "Gemini CLI groups chat files by a project hash instead of the repository name. CodeSesh parses each transcript's project metadata so you can browse and search by readable repository names.",
          },
          {
            question: "How do I search Gemini CLI history across all repositories?",
            answer:
              "Run npx codesesh --agent gemini-cli --days 0. CodeSesh indexes every transcript under ~/.gemini/tmp/*/chats/ into a local SQLite database so you can search prompts, tool calls, reasoning, and touched file paths.",
          },
        ],
      },
      zh: {
        title: "Gemini CLI 历史会话指南：存储路径、恢复命令与本地搜索",
        description:
          "定位 ~/.gemini/tmp/ 下的 Gemini CLI 对话记录，掌握 gemini --resume 恢复方法，并用 CodeSesh 跨项目搜索回放对话、工具调用和 Token 用量。",
        faq: [
          {
            question: "Gemini CLI 的本地历史对话保存在哪里？",
            answer:
              "Gemini CLI 将对话记录以 JSON 和 JSONL 文件保存在 ~/.gemini/tmp/<project-hash>/chats/。如果设置了 GEMINI_CLI_HOME，则读取 $GEMINI_CLI_HOME/.gemini/tmp/。",
          },
          {
            question: "如何在命令行恢复之前的 Gemini CLI 会话？",
            answer:
              "在原项目目录中运行 gemini --resume，或运行 gemini --resume <session-id> 直接恢复指定会话。在 CodeSesh 的会话详情页也可以直接复制恢复命令。",
          },
          {
            question: "为什么 ~/.gemini/tmp/ 里的文件夹名是哈希值？",
            answer:
              "Gemini CLI 使用项目哈希而非可读的仓库名来区分目录。CodeSesh 会解析记录中的项目元数据，让你按真实项目名浏览和检索。",
          },
          {
            question: "如何跨仓库全文搜索 Gemini CLI 历史会话？",
            answer:
              "运行 npx codesesh --agent gemini-cli --days 0。CodeSesh 会将 ~/.gemini/tmp/*/chats/ 下的记录建立本地 SQLite 索引，支持搜索提示词、工具输出、推理过程和文件路径。",
          },
        ],
      },
      ja: {
        title: "Gemini CLI の会話履歴：保存場所・再開コマンド・検索ビューアー",
        description:
          "~/.gemini/tmp/ 配下の Gemini CLI ログの保存先、gemini --resume での再開手順、CodeSesh によるプロジェクト横断検索と再生方法を解説します。",
        faq: [
          {
            question: "Gemini CLI の会話履歴はどこに保存されますか？",
            answer:
              "~/.gemini/tmp/<project-hash>/chats/ 配下に JSON / JSONL ファイルとして保存されます。GEMINI_CLI_HOME を設定している場合は $GEMINI_CLI_HOME/.gemini/tmp/ が参照されます。",
          },
          {
            question: "過去の Gemini CLI セッションを再開するには？",
            answer:
              "プロジェクトディレクトリで gemini --resume を実行するか、セッション ID を指定して gemini --resume <session-id> を実行します。CodeSesh の詳細画面からも再開コマンドをコピーできます。",
          },
          {
            question: "~/.gemini/tmp/ 配下のフォルダ名がハッシュ値なのはなぜですか？",
            answer:
              "Gemini CLI はリポジトリ名ではなくプロジェクトハッシュごとにチャットを分類するためです。CodeSesh がメタデータを解析し、わかりやすいプロジェクト単位に整理して表示します。",
          },
          {
            question: "複数プロジェクトをまたいで Gemini CLI の履歴を検索するには？",
            answer:
              "npx codesesh --agent gemini-cli --days 0 を実行してください。~/.gemini/tmp/*/chats/ の記録をローカル SQLite に索引化し、本文、ツール出力、推論、ファイルパスを横断検索できます。",
          },
        ],
      },
    },
  },
  {
    slug: "lan-access",
    category: "connect",
    published: "2026-10-03",
    updated: "2026-12-01",
    copy: {
      en: {
        title: "Access CodeSesh from another device on your LAN",
        description:
          "Open the CodeSesh Hub from localhost and another computer on your LAN. Configure the listening address, access token, fixed port, and firewall checks.",
      },
      zh: {
        title: "让 CodeSesh 同时支持本机和局域网访问",
        description:
          "配置 CodeSesh Hub 的监听地址、访问令牌和固定端口，让本机与局域网内的其他电脑都能打开 Web 界面，并排查连接失败。",
      },
      ja: {
        title: "CodeSesh を同じ LAN の別端末から開く",
        description:
          "CodeSesh Hub の待受アドレス、アクセストークン、固定ポートを設定し、同じ LAN の端末から Web 画面を開く手順と接続の確認方法を説明します。",
      },
    },
  },
  {
    slug: "tailscale-access",
    category: "connect",
    published: "2026-12-01",
    updated: "2026-12-01",
    copy: {
      en: {
        title: "Access CodeSesh Hub over Tailscale and MagicDNS",
        description:
          "Open a CodeSesh Hub from other devices on your tailnet. Choose between explicit multi-host MagicDNS binding or a tailscale serve HTTPS reverse proxy.",
        faq: [
          {
            question: "Should I bind multiple --host addresses or use tailscale serve?",
            answer:
              "Use comma-separated --host values if you want existing local (127.0.0.1) and LAN Workers to keep working unchanged alongside MagicDNS access. Use tailscale serve with --trust-proxy if you want automatic HTTPS, no port in the URL, and zero LAN exposure.",
          },
          {
            question: "Can a remote Worker connect to a Hub over Tailscale HTTP?",
            answer:
              "Yes. Workers accept HTTP for Tailscale IPv4 addresses in 100.64.0.0/10 and Tailscale IPv6 ULA addresses, as well as loopback and RFC 1918 LAN addresses. If your Hub uses --trust-proxy with tailscale serve, point both local and remote Workers to the HTTPS MagicDNS URL instead.",
          },
          {
            question: "Why does Tailscale access still require an access_token?",
            answer:
              "CodeSesh enables token authentication by default whenever --remote-access is set, regardless of network transport, and each Hub restart generates a new token (copy the current Console link from codesesh hub status). If your Hub is only reachable inside your private tailnet, you can pass --no-auth with --remote-access to disable browser token checks.",
          },
        ],
      },
      zh: {
        title: "通过 Tailscale 和 MagicDNS 远程访问 CodeSesh Hub",
        description:
          "在 Tailscale 网络内的其他设备上访问 CodeSesh Hub。按需求选择显式多 --host 直连 MagicDNS，或用 tailscale serve 自动反代 HTTPS。",
        faq: [
          {
            question: "多 --host 直连和 tailscale serve 反代应该怎么选？",
            answer:
              "希望保留现有本机（127.0.0.1）和局域网 Worker 不动，同时只开放指定地址，选逗号分隔的多 --host 直连。希望自动 HTTPS、免端口号且不暴露到局域网，选 tailscale serve 配合 --trust-proxy。",
          },
          {
            question: "其他 Tailscale 机器上的 Worker 可以用 HTTP 连 Hub 吗？",
            answer:
              "可以。Worker 的 HTTP 地址检查允许回环、局域网私网以及 Tailscale 使用的 100.64.0.0/10 与 IPv6 ULA。如果 Hub 启用了 --trust-proxy 配合 tailscale serve，则本机和远端 Worker 都需要使用 https://<节点>.<tailnet>.ts.net。",
          },
          {
            question: "已经在 Tailscale 内网里，为什么打开 Web 还需要 access_token？",
            answer:
              "CodeSesh 开启 --remote-access 时默认启用浏览器访问令牌，与底层网络无关，每次重启 Hub 都会生成新令牌（从 codesesh hub status 获取最新链接）。如果 Hub 仅在私有 tailnet 内可访问，可以同时传入 --no-auth 关闭浏览器令牌检查。",
          },
        ],
      },
      ja: {
        title: "Tailscale と MagicDNS で CodeSesh Hub にリモートアクセスする",
        description:
          "Tailscale の別端末から CodeSesh Hub を開く 2 つの方法を解説します。複数の --host による直接待受と、tailscale serve を使った HTTPS リバースプロキシを用途別に選べます。",
        faq: [
          {
            question: "複数の --host 指定と tailscale serve のどちらを選ぶべきですか？",
            answer:
              "本機の 127.0.0.1 や LAN 上の既存 Worker 設定を変えずに MagicDNS から開きたい場合は、カンマ区切りの --host を使います。自動 HTTPS、ポート番号なし、LAN への非公開を重視する場合は tailscale serve と --trust-proxy を使います。",
          },
          {
            question: "別の Tailscale 端末の Worker は HTTP で Hub に接続できますか？",
            answer:
              "はい。Worker はループバックと LAN プライベート範囲に加え、Tailscale の 100.64.0.0/10 と IPv6 ULA での HTTP 接続を許可します。Hub が --trust-proxy と tailscale serve を使っている場合は、本機とリモート両方の Worker を https://<ノード>.<tailnet>.ts.net に向けます。",
          },
          {
            question: "Tailscale 内でも access_token が必要なのはなぜですか？",
            answer:
              "CodeSesh は --remote-access を有効にすると既定で通信経路にかかわらずブラウザー用トークン認証を有効にし、Hub の再起動ごとに新しいトークンを発行します（最新リンクは codesesh hub status で確認）。プライベートな tailnet 内からのみ到達できる場合は、--remote-access に --no-auth を併用してブラウザー用トークンチェックを無効にできます。",
          },
        ],
      },
    },
  },
  {
    slug: "multi-machine-sync",
    category: "connect",
    published: "2026-10-03",
    updated: "2026-10-03",
    copy: {
      en: {
        title: "Collect AI coding history from multiple computers",
        description:
          "Use a CodeSesh Hub and paired Workers to browse AI coding sessions from multiple computers, pair remote nodes, and verify sync status.",
      },
      zh: {
        title: "用 Hub 和 Worker 汇总多台电脑的 AI 编码历史",
        description:
          "用 CodeSesh Hub 统一浏览多台电脑的会话。了解 Hub 与 Worker 的分工，配对本机和远程节点，并检查同步状态与积压。",
      },
      ja: {
        title: "複数のパソコンの AI コーディング履歴をまとめる",
        description:
          "CodeSesh Hub と Worker で複数端末の会話を一か所に集約します。役割の違い、ローカルとリモートのペアリング、同期状況の確認を説明します。",
      },
    },
  },
  {
    slug: "background-services",
    category: "connect",
    published: "2026-10-03",
    updated: "2026-10-03",
    copy: {
      en: {
        title: "Run CodeSesh Hub and Worker in the background",
        description:
          "Keep CodeSesh running after closing the terminal. Start, stop, inspect, and upgrade Hub and Worker background services and find their logs.",
      },
      zh: {
        title: "让 CodeSesh Hub 和 Worker 在后台运行",
        description:
          "关闭终端后继续运行 CodeSesh。学习 Hub 和 Worker 后台服务的启动、停止、状态检查、配置更新、版本升级与日志排查。",
      },
      ja: {
        title: "CodeSesh Hub と Worker をバックグラウンドで動かす",
        description:
          "ターミナルを閉じても CodeSesh を実行する方法。Hub と Worker の起動、停止、状態確認、設定変更、アップグレード、ログの場所を説明します。",
      },
    },
  },
  {
    slug: "usage-and-costs",
    category: "understand",
    published: "2026-10-03",
    updated: "2026-12-29",
    quickCommand: "npx codesesh usage daily --breakdown",
    copy: {
      en: {
        title: "AI Coding Token Usage & Cost Tracking Dashboard",
        description:
          "Track AI coding token usage and costs across Claude Code, Codex, OpenCode, and 18 other agents via CLI reports or a local Web UI dashboard.",
        faq: [
          {
            question: "How can I check daily or monthly AI coding token spend from the terminal?",
            answer:
              "Run codesesh usage daily --breakdown (or weekly, monthly, or session) to print token and cost tables directly in your terminal without starting the Web UI. Add --cwd ., --agent <name>, --days <n>, --timezone <IANA>, or --json for scripts and budget audits.",
          },
          {
            question: "Which AI coding agents record actual cost vs. token-only usage?",
            answer:
              "OpenCode, Pi, Pi Roam, oh-my-pi, Grok, MiniMax Code, ZCode, and Cherry Studio write cost figures into local history, which CodeSesh shows as recorded cost. Claude Code, Codex, Cursor, Gemini CLI, Droid, Kimi, and Antigravity record token counts without billed USD totals, so CodeSesh calculates estimated cost from model unit prices.",
          },
          {
            question: "How do I estimate monthly spend or compare costs across projects and machines?",
            answer:
              "Run npx codesesh --days 0 to inspect project, agent, and model breakdowns in the local Web UI, or run codesesh usage monthly --breakdown in the terminal. Across multiple computers, pair Workers with a self-hosted CodeSesh Hub to roll up usage by machine and repository.",
          },
          {
            question: "Why do local cost estimates differ from provider invoices or flat-rate plans?",
            answer:
              "Flat-rate plans such as Claude Pro/Max or ChatGPT/Codex subscriptions do not bill per token, so CodeSesh displays API-equivalent estimates for comparing relative workload. Even on API billing, credits, discounts, missing local logs, or unrecognized custom model aliases can create differences from the final invoice.",
          },
        ],
      },
      zh: {
        title: "AI 编码 Token 用量与成本看板：终端报表与多工具核算",
        description:
          "用终端 codesesh usage 报表或本地 Web 看板按项目、模型和日期统计 21 种 AI 编码工具的 Token 与成本，清晰区分记录成本与估算成本。",
        faq: [
          {
            question: "怎么在终端直接查看每日或每月的 AI 编码 Token 与费用？",
            answer:
              "运行 codesesh usage daily --breakdown（也支持 weekly、monthly、session），无需启动 Web 服务即可在终端输出 Token 和成本表；可配合 --cwd .、--agent、--days、--timezone 与 --json 做按项目或自动化核算。",
          },
          {
            question: "哪些 AI 编码工具会原生记录费用，哪些只能按 Token 估算？",
            answer:
              "OpenCode、Pi、Pi Roam、oh-my-pi、Grok、MiniMax Code、ZCode 与 Cherry Studio 会在本地记录原生费用，CodeSesh 标注为记录成本；Claude Code、Codex、Cursor、Gemini CLI、Droid、Kimi 与 Antigravity 只记录 Token 用量，CodeSesh 会按模型单价展示估算成本。",
          },
          {
            question: "如何按项目或跨多台电脑核算月度 AI 编码消耗？",
            answer:
              "单机运行 npx codesesh --days 0 可在 Web Dashboard 按仓库、模型和 Agent 对比消耗，或用 codesesh usage monthly --breakdown 输出月度汇总；多机协作可部署自托管 Hub 与 Worker，按来源机器和项目统一统计。",
          },
          {
            question: "为什么本地统计的费用和官方账单或定额订阅不一致？",
            answer:
              "Claude Pro/Max、ChatGPT 等定额订阅不是按 Token 扣费，CodeSesh 展示的是等价 API 估算成本，用来对比不同项目与模型的相对消耗；即使走 API 计费，账单中的赠金、折扣、本地已清理日志或未匹配模型别名也会造成口径差异。",
          },
        ],
      },
      ja: {
        title: "AI コーディングのトークン使用量・コスト集計ガイド",
        description:
          "codesesh usage のターミナル集計やローカル Web ダッシュボードで、21 種の AI コーディングツールのトークン数・記録費用・推定コストを可視化します。",
        faq: [
          {
            question: "ターミナルから日次・月次の AI トークン消費量と費用を確認できますか？",
            answer:
              "はい。codesesh usage daily --breakdown（weekly / monthly / session も指定可）を実行すると、Web サーバーを起動せずに集計表を出力できます。--cwd .、--agent、--days、--timezone、--json も併用可能です。",
          },
          {
            question: "費用をそのまま記録するツールとトークンから推定するツールの違いは？",
            answer:
              "OpenCode、Pi、Pi Roam、oh-my-pi、Grok、MiniMax Code、ZCode、Cherry Studio はローカル履歴に費用を記録するため「記録済みコスト」として表示されます。Claude Code、Codex、Cursor、Gemini CLI、Droid、Kimi、Antigravity はトークン数のみ記録するため、モデル単価から推定コストを計算します。",
          },
          {
            question: "プロジェクト別や複数端末の月次コストをまとめて比較するには？",
            answer:
              "ローカルでは npx codesesh --days 0 で Web ダッシュボードを開くか codesesh usage monthly --breakdown を使います。複数マシンをまとめる場合は自己ホストの Hub と Worker をペアリングして端末・リポジトリ別に集計できます。",
          },
          {
            question: "ローカルの推定コストが請求書や定額プランと一致しない理由は？",
            answer:
              "Claude Pro / Max などの定額プランでは実際の請求額ではなく API 換算の相対比較値が表示されます。API 課金でも、クレジット・割引・自動削除されたローカル履歴・未一致のカスタムモデル名などにより請求書と差が出る場合があります。",
          },
        ],
      },
    },
  },
  {
    slug: "claude-code-token-cost",
    category: "understand",
    published: "2026-12-26",
    updated: "2026-12-29",
    quickCommand: "npx codesesh --agent claudecode --days 0",
    quickAnswer: {
      storagePath: "~/.claude/projects/*/*.jsonl",
      nativeNote: {
        en: "/cost inside session (current session only)",
        zh: "会话内 /cost（仅当前会话）",
        ja: "セッション内の /cost（現在の会話のみ）",
      },
      searchCommand: "npx codesesh --agent claudecode --days 0",
    },
    previewAgent: "claude-code",
    copy: {
      en: {
        title: "Claude Code Token Usage & Cost Tracking Guide",
        description:
          "Track Claude Code input, output, and prompt-cache tokens by project and model, roll up subagent spend, and set custom pricing overrides locally.",
        faq: [
          {
            question: "How do I track Claude Code token usage and costs by project and date?",
            answer:
              "Run npx codesesh --agent claudecode --days 0 (or add --cwd . for a single repo). CodeSesh parses local ~/.claude/projects/ JSONL transcripts and nested subagents into SQLite, deduplicates streaming usage by requestId, and rolls up tokens and estimated spend by project, model, and date range.",
          },
          {
            question: "Why do cache_read tokens account for most of my Claude Code token total?",
            answer:
              "Each turn in a long Claude Code session resends the conversation prefix through Anthropic's prompt cache. Cache-read tokens therefore dominate raw token counts, while being priced much lower per million tokens than uncached input tokens.",
          },
          {
            question: "Why look at local cost estimates if I use Claude Pro or Max?",
            answer:
              "Claude Pro and Max are flat-rate subscriptions rather than pay-per-token bills. CodeSesh displays API-equivalent estimated spend so you can see which projects, models, or subagents consume the largest share of your usage.",
          },
          {
            question: "What if custom proxy, Bedrock, or Vertex model names are unmatched?",
            answer:
              "Open Model Pricing / custom pricing rules in the CodeSesh Web UI to remap an aliased or prefixed model ID to an official model, or enter manual per-million rates for input, output, cache read, and cache write without modifying your JSONL files.",
          },
        ],
      },
      zh: {
        title: "Claude Code Token 用量与成本核算：缓存与自定义定价",
        description:
          "本地统计 Claude Code 历史会话的输入、输出与 Prompt Cache 读写 Token，按项目和模型估算成本，归并子 Agent 消耗并支持自定义定价。",
        faq: [
          {
            question: "Claude Code 怎么按项目和日期统计历史 Token 与费用？",
            answer:
              "运行 npx codesesh --agent claudecode --days 0（只看当前仓库可加 --cwd .）。CodeSesh 会只读解析 ~/.claude/projects/ 及子 Agent JSONL，按 requestId 去重流式记录，并按项目、模型和日期窗口汇总 Token 与估算成本。",
          },
          {
            question: "为什么 Claude Code 的缓存读取（cache_read）Token 占比那么高？",
            answer:
              "长会话每一轮都会重复携带前缀上下文并命中 Prompt Cache，因此 cache_read_input_tokens 在总 Token 里往往占绝大多数，但其每百万 Token 单价远低于未缓存输入，核算费用时不会按普通输入全价计算。",
          },
          {
            question: "Claude Pro 或 Max 订阅用户看本地成本估算有什么用？",
            answer:
              "Pro 和 Max 是定额订阅而不是按 Token 计费。CodeSesh 展示的是等价 API 估算成本，帮助你衡量哪些仓库、模型或子 Agent 吃掉了最多的额度，并定位高消耗会话。",
          },
          {
            question: "使用第三方中转、Bedrock 或 Vertex 模型名导致无法估算成本怎么办？",
            answer:
              "无需修改原始 JSONL，直接在 CodeSesh 界面的自定义定价规则里把该模型名映射到对应官方模型（自动继承阶梯价和倍率），或手动填写每百万输入/输出/缓存读写单价即可立即重算。",
          },
        ],
      },
      ja: {
        title: "Claude Code トークン使用量・コスト集計：キャッシュと単価上書き",
        description:
          "ローカルの Claude Code JSONL ログから入力・出力・キャッシュトークンを集計。サブエージェント合算やカスタム料金ルール、請求額との差を解説。",
        faq: [
          {
            question: "Claude Code の過去のトークン数と費用をプロジェクト・日付別に集計するには？",
            answer:
              "npx codesesh --agent claudecode --days 0（現在のリポジトリのみなら --cwd . を追加）を実行してください。~/.claude/projects/ とサブエージェントの JSONL を requestId で重複排除しながら集計し、プロジェクト・モデル・期間別に表示します。",
          },
          {
            question: "なぜ cache_read トークンが全体の大部分を占めるのですか？",
            answer:
              "長い会話では毎ターン共通コンテキストが Prompt Cache 経由で再送されるため、cache_read_input_tokens が件数上は大半になります。ただし 100 万トークンあたりの単価は通常入力より低く計算されます。",
          },
          {
            question: "Claude Pro / Max の定額ユーザーでも推定コストを見る意味はありますか？",
            answer:
              "はい。定額プランでは実際の請求額は変わりませんが、API 換算の推定コストを見ることで、どのプロジェクト・モデル・サブエージェントが多くの利用枠を消費しているかを比較できます。",
          },
          {
            question: "プロキシや Bedrock / Vertex の独自モデル名で料金が未一致になる場合は？",
            answer:
              "元ファイルを変更せず、CodeSesh のカスタム料金ルールで該当モデル名を公式モデルへマップするか、入力・出力・キャッシュ読み書きの 100 万トークン単価を手動登録すれば即座に再計算されます。",
          },
        ],
      },
    },
  },
];

export const agentGuideSlugs: Partial<Record<string, string>> = {
  "Claude Code": "claude-code-session-history",
  Codex: "codex-session-history",
  Cursor: "cursor-session-history",
  OpenCode: "opencode-session-history",
  "Gemini CLI": "gemini-cli-session-history",
};

export const guideCopy = {
  en: {
    title: "CodeSesh usage guides",
    label: "Guides",
    description:
      "Practical guides to browsing local AI coding history, connecting your computers, and understanding usage with CodeSesh.",
    home: "Home",
    updated: "Updated",
    contents: "On this page",
    faq: "Frequently asked questions",
    related: "Related guides",
    all: "Browse all guides",
    start: "Start locally",
    connect: "Connect your devices",
    understand: "Understand usage",
    by: "By CodeSesh",
    terminal: "Terminal",
    copyFailed: "Copy failed",
    count: "{count} guides",
    countOne: "{count} guide",
    startHere: "Start here",
    startBody: "One command starts CodeSesh and finds supported agent history on this computer.",
    startComment: "Opens the web UI at http://localhost:4521",
    readStart: "Read the getting started guide",
    categories: "Guide categories",
    breadcrumb: "Breadcrumb",
    read: "Read",
    ctaTitle: "Browse your local history in one Web UI",
    ctaBody:
      "MIT open source and read-only on your machine. Search conversations, tool calls, file changes, and token costs with one command.",
    ctaPreview: "Explore live preview",
    quickLabel: "Quick reference",
    quickPath: "Storage",
    quickNative: "Native",
    quickSearch: "Search all repos",
    quickOtherInstalls: "No Node? brew / curl / Scoop",
    copyShort: "Copy",
  },
  zh: {
    title: "CodeSesh 使用指南",
    label: "使用指南",
    description:
      "从浏览本地 AI 编码历史，到连接多台电脑、理解用量，按实际使用场景了解 CodeSesh 的配置与操作。",
    home: "首页",
    updated: "更新于",
    contents: "本文目录",
    faq: "常见问题",
    related: "相关指南",
    all: "查看全部指南",
    start: "开始在本机使用",
    connect: "连接你的设备",
    understand: "理解用量",
    by: "作者：CodeSesh",
    terminal: "终端",
    copyFailed: "复制失败",
    count: "{count} 篇指南",
    countOne: "{count} 篇指南",
    startHere: "从这里开始",
    startBody: "一条命令启动，自动发现本机受支持的 Agent 历史。",
    startComment: "在 http://localhost:4521 打开 Web UI",
    readStart: "阅读入门指南",
    categories: "指南分类",
    breadcrumb: "面包屑",
    read: "阅读",
    ctaTitle: "在一个本地 Web 界面里搜索和回放历史会话",
    ctaBody:
      "MIT 开源、纯本地只读运行。一条命令按项目检索对话正文、工具调用、文件改动与 Token 成本。",
    ctaPreview: "查看交互预览",
    quickLabel: "速查",
    quickPath: "存储路径",
    quickNative: "原生查看",
    quickSearch: "跨仓库搜索",
    quickOtherInstalls: "无需 Node：brew / curl / Scoop",
    copyShort: "复制",
  },
  ja: {
    title: "CodeSesh の使い方",
    label: "使い方",
    description:
      "ローカルの AI コーディング履歴の閲覧、複数端末の接続、使用量の確認まで。目的に合わせた CodeSesh の設定と操作を紹介します。",
    home: "ホーム",
    updated: "更新日",
    contents: "目次",
    faq: "よくある質問",
    related: "関連ガイド",
    all: "すべてのガイド",
    start: "ローカルで使う",
    connect: "端末を接続する",
    understand: "使用量を知る",
    by: "著者：CodeSesh",
    terminal: "ターミナル",
    copyFailed: "コピー失敗",
    count: "{count} 件のガイド",
    countOne: "{count} 件のガイド",
    startHere: "ここから始める",
    startBody: "コマンド一つで起動し、この端末にある対応エージェントの履歴を自動で見つけます。",
    startComment: "http://localhost:4521 で Web UI を開きます",
    readStart: "入門ガイドを読む",
    categories: "ガイドの分類",
    breadcrumb: "パンくずリスト",
    read: "読む",
    ctaTitle: "ローカルの会話履歴をひとつの Web UI で検索・再生",
    ctaBody:
      "MIT オープンソース・読み取り専用。コマンドひとつで会話本文、ツール出力、ファイル変更、トークン消費量を横断検索できます。",
    ctaPreview: "デモ画面を見る",
    quickLabel: "クイック参照",
    quickPath: "保存先",
    quickNative: "標準機能",
    quickSearch: "横断検索",
    quickOtherInstalls: "Node.js 不要：brew / curl / Scoop",
    copyShort: "コピー",
  },
} satisfies Record<Locale, Record<string, string>>;

export const guideCategories = [
  { key: "start", icon: "terminal" },
  { key: "connect", icon: "network" },
  { key: "understand", icon: "bar-chart-3" },
] as const;

export function guideCount(locale: Locale, count: number) {
  const t = guideCopy[locale];
  return (count === 1 ? t.countOne : t.count).replace("{count}", String(count));
}

export function guideRoutes(slug = ""): Record<Locale, string> {
  return {
    en: `/guides/${slug ? `${slug}/` : ""}`,
    zh: `/zh/guides/${slug ? `${slug}/` : ""}`,
    ja: `/ja/guides/${slug ? `${slug}/` : ""}`,
  };
}

export function guidePageConfig(locale: Locale, guide?: Guide) {
  const t = guideCopy[locale];
  const content = guide?.copy[locale];
  const title = content?.title ?? t.title;
  const description = content?.description ?? t.description;
  const faqItems = content?.faq ?? [];
  const routes = guideRoutes(guide?.slug);
  const url = new URL(routes[locale], siteUrl).toString();
  const indexUrl = new URL(guideRoutes()[locale], siteUrl).toString();
  const breadcrumbs = [
    { name: t.home, item: new URL(localeConfig[locale].route, siteUrl).toString() },
    { name: t.label, item: indexUrl },
    ...(guide ? [{ name: title, item: url }] : []),
  ];
  const mainEntity = guide
    ? faqItems.length > 0
      ? [{ "@id": `${url}#article` }, { "@id": `${url}#faq` }]
      : { "@id": `${url}#article` }
    : { "@id": `${url}#guides` };

  return {
    title: guide ? `${title} | CodeSesh` : t.title,
    description,
    route: routes[locale],
    alternateRoutes: routes,
    ogType: guide ? "article" : "website",
    schema: [
      {
        "@type": guide ? "WebPage" : "CollectionPage",
        "@id": `${url}#webpage`,
        url,
        name: title,
        description,
        inLanguage: localeConfig[locale].language,
        isPartOf: { "@id": `${siteUrl}/#website` },
        breadcrumb: { "@id": `${url}#breadcrumb` },
        primaryImageOfPage: { "@id": `${siteUrl}/#primaryimage` },
        mainEntity,
      },
      {
        "@type": "BreadcrumbList",
        "@id": `${url}#breadcrumb`,
        itemListElement: breadcrumbs.map((entry, i) => ({
          "@type": "ListItem",
          position: i + 1,
          ...entry,
        })),
      },
      ...(guide
        ? [
            {
              "@type": "Article",
              "@id": `${url}#article`,
              headline: title,
              description,
              image: { "@id": `${siteUrl}/#primaryimage` },
              inLanguage: localeConfig[locale].language,
              datePublished: guide.published,
              dateModified: guide.updated,
              author: { "@id": `${siteUrl}/#author` },
              publisher: { "@id": `${siteUrl}/#organization` },
              mainEntityOfPage: { "@id": `${url}#webpage` },
              url,
            },
            ...(faqItems.length > 0
              ? [
                  {
                    "@type": "FAQPage",
                    "@id": `${url}#faq`,
                    isPartOf: { "@id": `${url}#webpage` },
                    mainEntity: faqItems.map((item) => ({
                      "@type": "Question",
                      name: item.question,
                      acceptedAnswer: {
                        "@type": "Answer",
                        text: item.answer,
                      },
                    })),
                  },
                ]
              : []),
          ]
        : [
            {
              "@type": "ItemList",
              "@id": `${url}#guides`,
              itemListElement: guides.map((entry, i) => ({
                "@type": "ListItem",
                position: i + 1,
                name: entry.copy[locale].title,
                url: new URL(guideRoutes(entry.slug)[locale], siteUrl).toString(),
              })),
            },
          ]),
    ],
  };
}

const latestGuideUpdated = guides.reduce(
  (latest, guide) => (guide.updated > latest ? guide.updated : latest),
  "2026-10-03",
);

export const guideSitemapEntries = [undefined, ...guides].flatMap((guide) =>
  locales.map((locale) => ({
    route: guideRoutes(guide?.slug)[locale],
    alternates: Object.fromEntries(
      locales.map((key) => [localeConfig[key].language, guideRoutes(guide?.slug)[key]]),
    ),
    priority: "0.8",
    lastmod: guide?.updated ?? latestGuideUpdated,
  })),
);
