import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const wwwDir = join(repoRoot, "apps/www");
const publicDir = join(wwwDir, "public");
const fontsDir = join(wwwDir, "src/fonts");
const catalog = JSON.parse(
  readFileSync(join(repoRoot, "crates/codesesh-core/src/agents/catalog.json"), "utf8"),
);
const agentCount = catalog.length;
const extraAgents = agentCount - 3;

function toDataUrl(filePath, mime) {
  return `data:${mime};base64,${readFileSync(filePath).toString("base64")}`;
}

const assets = {
  logo: toDataUrl(join(publicDir, "logo.svg"), "image/svg+xml"),
  montCore: toDataUrl(join(fontsDir, "montserrat-core.woff2"), "font/woff2"),
  montExt: toDataUrl(join(fontsDir, "montserrat-ext.woff2"), "font/woff2"),
  mono400: toDataUrl(join(fontsDir, "codesesh-mono-400-core.woff2"), "font/woff2"),
  mono500: toDataUrl(join(fontsDir, "codesesh-mono-500-core.woff2"), "font/woff2"),
};

function agentIcon(name) {
  return toDataUrl(join(publicDir, `icon/agent/${name}.svg`), "image/svg+xml");
}

function renderCardHtml(card) {
  const fontFamily =
    card.locale === "zh"
      ? '"Montserrat Variable", "PingFang SC", "Noto Sans CJK SC", sans-serif'
      : card.locale === "ja"
        ? '"Montserrat Variable", "Hiragino Sans", "Noto Sans CJK JP", sans-serif'
        : '"Montserrat Variable", sans-serif';
  const lang = card.locale === "zh" ? "zh-CN" : card.locale;
  const titleWeight = card.locale === "en" ? 400 : 600;
  const titleLineHeight = card.locale === "en" ? 1.09 : 1.22;

  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<style>
@font-face {
  font-family: "Montserrat Variable";
  font-weight: 100 900;
  src: url("${assets.montCore}") format("woff2-variations");
}
@font-face {
  font-family: "Montserrat Variable";
  font-weight: 100 900;
  src: url("${assets.montExt}") format("woff2-variations");
  unicode-range: U+00A1-017F;
}
@font-face {
  font-family: "IBM Plex Mono";
  font-weight: 400;
  src: url("${assets.mono400}") format("woff2");
}
@font-face {
  font-family: "IBM Plex Mono";
  font-weight: 500;
  src: url("${assets.mono500}") format("woff2");
}
* { box-sizing: border-box; margin: 0; padding: 0; }
body {
  width: 1200px;
  height: 630px;
  overflow: hidden;
  font-family: ${fontFamily};
  background-color: #faf9f6;
  background-image:
    radial-gradient(circle at 86% 12%, rgba(232, 98, 46, 0.13) 0%, rgba(232, 98, 46, 0.04) 32%, rgba(250, 249, 246, 0) 60%),
    radial-gradient(#dcd9d1 1.15px, transparent 1.15px);
  background-size: 100% 100%, 24px 24px;
  color: #111216;
  padding: 58px 68px 54px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
}
.brand {
  display: flex;
  align-items: center;
  gap: 14px;
  font-size: 27px;
  font-weight: 700;
  letter-spacing: -0.025em;
}
.brand img {
  width: 42px;
  height: 42px;
  display: block;
}
.badge {
  font-family: "IBM Plex Mono", ${fontFamily};
  font-size: 16px;
  font-weight: 500;
  letter-spacing: 0.12em;
  color: #54565e;
  text-transform: uppercase;
}
.center {
  display: flex;
  flex-direction: column;
  gap: 20px;
  max-width: 1050px;
}
.eyebrow {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  align-self: flex-start;
  padding: 7px 14px;
  border: 1px solid #e5e2da;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.86);
  font-size: 16px;
  font-weight: 600;
  color: #2b2d34;
}
.eyebrow img {
  width: 20px;
  height: 20px;
  display: block;
  border-radius: 4px;
}
h1 {
  font-size: ${card.titleSize ?? 60}px;
  font-weight: ${titleWeight};
  line-height: ${titleLineHeight};
  letter-spacing: -0.03em;
  color: #111216;
}
.accent {
  position: relative;
  display: inline-block;
  background-image: repeating-linear-gradient(-60deg, #e8622e 0 3.5px, transparent 3.5px 9px);
  background-repeat: no-repeat;
  background-size: 100% 10px;
  background-position: 0 99%;
  padding-bottom: 6px;
}
.lead {
  font-size: ${card.leadSize ?? 25}px;
  font-weight: 500;
  line-height: 1.48;
  color: #54565e;
  max-width: 980px;
  text-wrap: pretty;
}
.sub {
  font-size: 21px;
  font-weight: 400;
  line-height: 1.5;
  color: #6c6e76;
  margin-top: -8px;
}
.foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
}
.cmd {
  display: inline-flex;
  align-items: center;
  gap: 14px;
  padding: 14px 24px;
  border: 1px solid #e5e2da;
  border-radius: 999px;
  background: #ffffff;
  box-shadow: 0 4px 16px rgba(17, 18, 22, 0.04);
  font-family: "IBM Plex Mono", monospace;
  font-size: 20px;
  font-weight: 500;
  color: #141519;
  white-space: nowrap;
}
.cmd .ps {
  color: #e8622e;
  font-weight: 600;
}
.tag {
  font-family: "IBM Plex Mono", ${fontFamily};
  font-size: 17px;
  color: #5c5e66;
  white-space: nowrap;
}
</style>
</head>
<body>
  <div class="top">
    <div class="brand"><img src="${assets.logo}" alt=""><span>CodeSesh</span></div>
    <div class="badge">${card.badge}</div>
  </div>
  <div class="center">
    ${card.eyebrow ? `<div class="eyebrow">${card.icon ? `<img src="${card.icon}" alt="">` : ""}<span>${card.eyebrow}</span></div>` : ""}
    <h1>${card.titleHtml}</h1>
    <p class="lead">${card.lead}</p>
    ${card.sub ? `<p class="sub">${card.sub}</p>` : ""}
  </div>
  <div class="foot">
    <div class="cmd"><span class="ps">$</span><span>${card.cmd}</span></div>
    <div class="tag">${card.tagline}</div>
  </div>
</body>
</html>`;
}

const cards = [
  {
    out: "og-image.png",
    locale: "en",
    badge: `LOCAL / ZERO CONFIG / ${agentCount} AGENTS`,
    titleHtml: 'Search and replay<br><span class="accent">your AI</span> coding history.',
    lead: `Claude Code, Codex, Cursor + ${extraAgents} more agents.`,
    sub: "Messages, tool calls, and file changes. All in one place.",
    cmd: "npx codesesh",
    tagline: "Local-first. Free. Open source.",
    titleSize: 80,
    leadSize: 30,
  },
  {
    out: "og/zh.png",
    locale: "zh",
    badge: `本地只读 / 零配置 / ${agentCount} 种 AGENT`,
    titleHtml: '搜索与回放<br><span class="accent">本地 AI</span> 编码历史。',
    lead: `支持 Claude Code、Codex、Cursor 等 ${agentCount} 种编码工具。`,
    sub: "消息、工具调用、文件改动与 Token 成本，一站查看。",
    cmd: "npx codesesh",
    tagline: "本地优先 · 免费开源",
    titleSize: 68,
    leadSize: 28,
  },
  {
    out: "og/ja.png",
    locale: "ja",
    badge: `ローカル完結 / 設定不要 / ${agentCount} ツール`,
    titleHtml: 'ローカルの <span class="accent">AI コーディング</span><br>履歴を検索・再生。',
    lead: `Claude Code・Codex・Cursor など ${agentCount} ツールに対応。`,
    sub: "メッセージ、ツール実行、ファイル変更をひとつの画面で。",
    cmd: "npx codesesh",
    tagline: "ローカル完結・無料・OSS",
    titleSize: 58,
    leadSize: 27,
  },
  {
    out: "og/session-history.png",
    locale: "en",
    badge: `GUIDE / ${agentCount} AGENTS`,
    eyebrow: "Cross-Agent Reference",
    titleHtml: 'Compare AI Coding Agent<br><span class="accent">Session History</span> Paths',
    lead: "Default local paths, environment overrides, and unified full-text search across every supported tool.",
    cmd: "npx codesesh --days 0",
    tagline: "Read-only local index.",
    titleSize: 58,
  },
  {
    out: "og/zh-session-history.png",
    locale: "zh",
    badge: `使用指南 / ${agentCount} 种 AGENT`,
    eyebrow: "跨工具路径总表",
    titleHtml: 'AI 编码 Agent <span class="accent">历史会话</span><br>默认路径对照与跨工具搜索',
    lead: "速查各工具存储目录、环境变量与恢复命令，在一个本地界面里跨仓库全文搜索。",
    cmd: "npx codesesh --days 0",
    tagline: "本地只读 · 免费开源",
    titleSize: 52,
    leadSize: 24,
  },
  {
    out: "og/ja-session-history.png",
    locale: "ja",
    badge: `ガイド / ${agentCount} ツール`,
    eyebrow: "横断パス一覧",
    titleHtml:
      'AI エージェントの<span class="accent">会話履歴</span><br>保存先一覧とツール横断検索',
    lead: "主要ツールの保存先・環境変数・再開コマンドを比較し、ローカル Web UI で一括検索。",
    cmd: "npx codesesh --days 0",
    tagline: "ローカル完結・読み取り専用",
    titleSize: 50,
    leadSize: 24,
  },
  {
    out: "og/claude-code-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "Claude Code",
    icon: agentIcon("claudecode"),
    titleHtml:
      'Claude Code <span class="accent">Session History</span>:<br>Find, Store &amp; Resume',
    lead: "Locate ~/.claude/projects/ JSONL transcripts, resume past threads, and search across repos.",
    cmd: "npx codesesh --agent claudecode --days 0",
    tagline: "Read-only JSONL index.",
    titleSize: 58,
  },
  {
    out: "og/zh-claude-code-session-history.png",
    locale: "zh",
    badge: "使用指南 / 历史会话",
    eyebrow: "Claude Code",
    icon: agentIcon("claudecode"),
    titleHtml: 'Claude Code <span class="accent">历史会话</span>查看：<br>存储路径、恢复与全文搜索',
    lead: "定位 ~/.claude/projects/ JSONL 记录，了解保留期与 --resume，跨仓库检索历史。",
    cmd: "npx codesesh --agent claudecode --days 0",
    tagline: "本地只读 · 免费开源",
    titleSize: 52,
    leadSize: 24,
  },
  {
    out: "og/ja-claude-code-session-history.png",
    locale: "ja",
    badge: "ガイド / 会話履歴",
    eyebrow: "Claude Code",
    icon: agentIcon("claudecode"),
    titleHtml:
      'Claude Code <span class="accent">会話履歴</span>の探し方：<br>保存場所・再開・横断検索',
    lead: "~/.claude/projects/ の JSONL 構造と --resume、ローカル全文検索の手順を解説。",
    cmd: "npx codesesh --agent claudecode --days 0",
    tagline: "ローカル完結・読み取り専用",
    titleSize: 50,
    leadSize: 24,
  },
  {
    out: "og/claude-code-session-replay.png",
    locale: "en",
    badge: "GUIDE / SESSION REPLAY",
    eyebrow: "Claude Code",
    icon: agentIcon("claudecode"),
    titleHtml: 'Claude Code <span class="accent">Session Replay</span>:<br>Tools &amp; Subagents',
    lead: "Inspect tool calls, bash outputs, thinking steps, and nested subagent trees read-only.",
    cmd: "npx codesesh --agent claudecode --days 0",
    tagline: "Read-only transcript replay.",
    titleSize: 58,
  },
  {
    out: "og/claude-code-token-cost.png",
    locale: "en",
    badge: "GUIDE / USAGE & COSTS",
    eyebrow: "Claude Code",
    icon: agentIcon("claudecode"),
    titleHtml: 'Claude Code <span class="accent">Token Usage</span><br>&amp; Cost Tracking Guide',
    lead: "Track input, output, and prompt-cache tokens by project and model with custom pricing rules.",
    cmd: "npx codesesh --agent claudecode --days 0",
    tagline: "Recorded tokens, clear estimates.",
    titleSize: 58,
  },
  {
    out: "og/codex-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "Codex CLI",
    icon: agentIcon("codex"),
    titleHtml: 'Codex CLI <span class="accent">History</span>:<br>List, Find &amp; Resume Sessions',
    lead: "Locate ~/.codex/sessions/ and archived_sessions, compare resume flags, and search across repos.",
    cmd: "npx codesesh --agent codex --days 0",
    tagline: "Read-only rollout index.",
    titleSize: 58,
  },
  {
    out: "og/zh-codex-session-history.png",
    locale: "zh",
    badge: "使用指南 / 历史会话",
    eyebrow: "Codex CLI",
    icon: agentIcon("codex"),
    titleHtml: 'Codex CLI <span class="accent">历史对话</span>查看：<br>存储目录、恢复与归档搜索',
    lead: "定位 ~/.codex/sessions/ 与归档对话，理清 codex resume 参数，并跨仓库全文搜索。",
    cmd: "npx codesesh --agent codex --days 0",
    tagline: "本地只读 · 免费开源",
    titleSize: 52,
    leadSize: 24,
  },
  {
    out: "og/ja-codex-session-history.png",
    locale: "ja",
    badge: "ガイド / 会話履歴",
    eyebrow: "Codex CLI",
    icon: agentIcon("codex"),
    titleHtml:
      'Codex CLI <span class="accent">セッション履歴</span>：<br>保存先・アーカイブ・再開方法',
    lead: "~/.codex/sessions/ とアーカイブ場所、codex resume の使い分け、横断検索を解説。",
    cmd: "npx codesesh --agent codex --days 0",
    tagline: "ローカル完結・読み取り専用",
    titleSize: 50,
    leadSize: 24,
  },
  {
    out: "og/cursor-session-history.png",
    locale: "en",
    badge: "GUIDE / CHAT HISTORY",
    eyebrow: "Cursor",
    icon: agentIcon("cursor"),
    titleHtml: 'Cursor <span class="accent">Chat History</span>:<br>Archived &amp; state.vscdb',
    lead: "Find Cursor Composer and agent chats in state.vscdb on macOS, Windows, and Linux.",
    cmd: "npx codesesh --agent cursor --days 0",
    tagline: "Read-only SQLite viewer.",
    titleSize: 58,
  },
  {
    out: "og/zh-cursor-session-history.png",
    locale: "zh",
    badge: "使用指南 / 历史会话",
    eyebrow: "Cursor",
    icon: agentIcon("cursor"),
    titleHtml: 'Cursor <span class="accent">历史对话</span>与归档：<br>state.vscdb 路径与搜索',
    lead: "在 macOS、Windows 和 Linux 上定位 Cursor 聊天记录，跨工作区检索并回放工具改动。",
    cmd: "npx codesesh --agent cursor --days 0",
    tagline: "本地只读 · 免费开源",
    titleSize: 52,
    leadSize: 24,
  },
  {
    out: "og/ja-cursor-session-history.png",
    locale: "ja",
    badge: "ガイド / チャット履歴",
    eyebrow: "Cursor",
    icon: agentIcon("cursor"),
    titleHtml: 'Cursor <span class="accent">チャット履歴</span>：<br>state.vscdb の場所と横断検索',
    lead: "macOS・Windows・Linux の保存先と Composer 会話の横断検索手順を解説。",
    cmd: "npx codesesh --agent cursor --days 0",
    tagline: "ローカル完結・読み取り専用",
    titleSize: 50,
    leadSize: 24,
  },
  {
    out: "og/opencode-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "OpenCode",
    icon: agentIcon("opencode"),
    titleHtml: 'OpenCode <span class="accent">Session History</span>:<br>List, Store &amp; Resume',
    lead: "Inspect opencode.db (V1 & V2), list and resume sessions, and search full text across repos.",
    cmd: "npx codesesh --agent opencode --days 0",
    tagline: "Read-only SQLite index.",
    titleSize: 58,
  },
  {
    out: "og/zh-opencode-session-history.png",
    locale: "zh",
    badge: "使用指南 / 历史会话",
    eyebrow: "OpenCode",
    icon: agentIcon("opencode"),
    titleHtml: 'OpenCode <span class="accent">历史会话</span>查看：<br>路径、恢复与跨仓库搜索',
    lead: "定位 opencode.db（V1/V2）与只读查询命令，跨项目检索对话正文与原生记录成本。",
    cmd: "npx codesesh --agent opencode --days 0",
    tagline: "本地只读 · 免费开源",
    titleSize: 52,
    leadSize: 24,
  },
  {
    out: "og/ja-opencode-session-history.png",
    locale: "ja",
    badge: "ガイド / 会話履歴",
    eyebrow: "OpenCode",
    icon: agentIcon("opencode"),
    titleHtml:
      'OpenCode <span class="accent">セッション履歴</span>：<br>opencode.db とローカル検索',
    lead: "opencode.db（V1/V2）の保存先と再開方法、リポジトリ横断の会話・費用検索を解説。",
    cmd: "npx codesesh --agent opencode --days 0",
    tagline: "ローカル完結・読み取り専用",
    titleSize: 50,
    leadSize: 24,
  },
  {
    out: "og/gemini-cli-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "Gemini CLI",
    icon: agentIcon("gemini-cli"),
    titleHtml: 'Gemini CLI <span class="accent">Session History</span>:<br>Storage &amp; Resume',
    lead: "Locate ~/.gemini/tmp/ transcripts, run gemini --resume, and search across repositories.",
    cmd: "npx codesesh --agent gemini-cli --days 0",
    tagline: "Read-only local viewer.",
    titleSize: 58,
  },
  {
    out: "og/antigravity-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "Antigravity",
    icon: agentIcon("antigravity"),
    titleHtml: 'Antigravity <span class="accent">Session History</span>:<br>SQLite &amp; Search',
    lead: "Browse Antigravity Desktop, CLI, and T3 Code ACP SQLite databases in one local Web UI.",
    cmd: "npx codesesh --agent antigravity,antigravity-cli --days 0",
    tagline: "Read-only SQLite parser.",
    titleSize: 56,
  },
  {
    out: "og/pi-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "Pi",
    icon: agentIcon("pi"),
    titleHtml: 'Pi <span class="accent">Session History</span>:<br>Paths, Resume &amp; Search',
    lead: "Find ~/.pi/agent/sessions/ JSONL logs, inspect subagents and forks, and review recorded costs.",
    cmd: "npx codesesh --agent pi --days 0",
    tagline: "Recorded costs & session trees.",
    titleSize: 58,
  },
  {
    out: "og/droid-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "Factory Droid",
    icon: agentIcon("droid"),
    titleHtml: 'Factory Droid <span class="accent">Session History</span>:<br>Paths &amp; Resume',
    lead: "Locate ~/.factory/sessions/ JSONL logs, copy droid --resume commands, and inspect subagents.",
    cmd: "npx codesesh --agent droid --days 0",
    tagline: "Read-only JSONL index.",
    titleSize: 56,
  },
  {
    out: "og/kimi-session-history.png",
    locale: "en",
    badge: "GUIDE / SESSION HISTORY",
    eyebrow: "Kimi CLI",
    icon: agentIcon("kimi"),
    titleHtml: 'Kimi CLI <span class="accent">Session History</span>:<br>Paths &amp; Resume',
    lead: "Search Kimi-Cli (~/.kimi/) and Kimi-Code (~/.kimi-code/) sessions and copy kimi -r commands.",
    cmd: "npx codesesh --agent kimi,kimi-code --days 0",
    tagline: "Kimi-Cli & Kimi-Code.",
    titleSize: 58,
  },
  {
    out: "og/usage-and-costs.png",
    locale: "en",
    badge: "GUIDE / USAGE & COSTS",
    eyebrow: "CLI & Dashboard",
    titleHtml: 'AI Coding <span class="accent">Token Usage</span><br>&amp; Cost Tracking Dashboard',
    lead: `Compare daily, weekly, and monthly spend across ${agentCount} agents in your terminal or Web UI.`,
    cmd: "npx codesesh usage daily --breakdown",
    tagline: "Recorded vs. estimated cost.",
    titleSize: 58,
  },
  {
    out: "og/zh-usage-and-costs.png",
    locale: "zh",
    badge: "使用指南 / 用量与成本",
    eyebrow: "终端报表 & Web 看板",
    titleHtml: 'AI 编码 <span class="accent">Token 用量</span>与成本：<br>终端报表与多工具核算',
    lead: `用 codesesh usage 或本地看板按项目与模型统计 ${agentCount} 种工具的 Token 与成本。`,
    cmd: "npx codesesh usage daily --breakdown",
    tagline: "本地只读 · 口径透明",
    titleSize: 52,
    leadSize: 24,
  },
  {
    out: "og/ja-usage-and-costs.png",
    locale: "ja",
    badge: "ガイド / 使用量とコスト",
    eyebrow: "CLI & ダッシュボード",
    titleHtml: 'AI コーディングの<br><span class="accent">トークン使用量</span>・コスト集計',
    lead: `codesesh usage やローカル Web UI で ${agentCount} ツールの消費量と記録・推定コストを比較。`,
    cmd: "npx codesesh usage daily --breakdown",
    tagline: "ローカル完結・内訳明示",
    titleSize: 50,
    leadSize: 24,
  },
];

mkdirSync(join(publicDir, "og"), { recursive: true });

const browser = await chromium.launch();
const page = await browser.newPage({
  viewport: { width: 1200, height: 630 },
  deviceScaleFactor: 1,
});

const outputPaths = [];
for (const card of cards) {
  const target = join(publicDir, card.out);
  await page.setContent(renderCardHtml(card), { waitUntil: "load" });
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: target, type: "png" });
  outputPaths.push(target);
}
await browser.close();

execFileSync(
  "python3",
  [
    "-c",
    `
import sys
from PIL import Image
for path in sys.argv[1:]:
    im = Image.open(path).convert("RGB")
    quantized = im.quantize(colors=256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.FLOYDSTEINBERG)
    quantized.save(path, format="PNG", optimize=True, compress_level=9)
`,
    ...outputPaths,
  ],
  { stdio: "inherit" },
);

let total = 0;
for (const target of outputPaths) {
  const bytes = statSync(target).size;
  total += bytes;
}
console.log(
  `Generated ${outputPaths.length} OG images (${(total / 1024).toFixed(1)} KB total, avg ${(total / outputPaths.length / 1024).toFixed(1)} KB)`,
);
