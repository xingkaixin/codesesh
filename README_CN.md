
# CodeSesh

<p align="center">
  <img src="assets/codesesh-logo-kinetic.svg" alt="CodeSesh Logo" width="128" height="128">
</p>

> **一个地方，看遍你所有的 AI 编程会话。**

[官网](https://codesesh.xingkaixin.me/zh/) · [历史会话路径总表](https://codesesh.xingkaixin.me/zh/guides/session-history/) · [Token 用量与成本](https://codesesh.xingkaixin.me/zh/guides/usage-and-costs/) · [安装指南](https://codesesh.xingkaixin.me/zh/guides/getting-started/)

你在用多个 AI 编程 Agent，会话散落在文件系统各处。**CodeSesh** 找到它们，并放进同一个 Web UI。

---

## 为什么选择 CodeSesh？

每个 AI 编程 Agent 都用自己的格式、在自己的隐藏目录里保存历史。你无法跨工具搜索、比较成本，也很难找回三周前的那段对话。

CodeSesh 做三件事：

### 找回

- **瞬时命令面板与结构化搜索** —— 按 `⌘K` / `Ctrl+K` 在当前页面之上浮层打开瞬时搜索，输入即搜（宽屏附带预览栏），可快速打开已收藏会话或跳转页面；也可一键或按 `Shift+Enter` 展开完整结构化搜索，按 Agent、项目、智能标签、工具、文件活动和成本筛选标题、消息、工具输出与文件路径。支持中文子串和代码标识符片段匹配，消息结果直接定位到首条命中，在完整搜索页进入会话后浏览器返回即可回到结果列表
- **项目** —— 按仓库身份跨 Agent 归组，子 Agent 会话挂在父会话下
- **文件活动** —— 跳转到被读取、编辑、创建、删除或移动的文件，并找到涉及它们的会话
- **收藏与别名** —— 在侧边栏固定重要会话，从侧边栏或命令面板快速打开已收藏会话，并为其设置在搜索和活动视图中通用的名称
- **时间范围** —— 无需重启即可切换滚动预设、全部历史或自定义范围

### 看清

- **Dashboard** —— 所选范围内的核心指标、最近会话、每日 Token 活跃、模型与 Agent 分布、工作类型（智能标签）分布及活跃时段
- **Token 与成本** —— Token 总量、缓存 Token、记录成本和按模型价格的估算，并标明记录值或估算值
- **模型定价规则** —— 将模型别名映射到目录价格，或按每百万 Token 设置美元单价，支持免费模型。单机与 Hub 模式均可直接重算缓存中的估算，无需重新扫描来源历史
- **智能标签** —— 将会话标注为修复、重构、功能开发、测试、文档、规划、Git、构建发布或探索
- **会话收据** —— 按模型和 Token 类别核对用量，可导出 PNG

### 复用

- **完整回放** —— 分页或完整阅读消息、工具调用和推理，并保留阅读位置；支持会话内查找和父子会话跳转
- **Markdown 导出** —— 复制整段对话或单条消息，或下载为 `.md` 文件，带进新的提示、Issue 或笔记
- **恢复命令** —— 为受支持的 Agent 复制兼容 worktree 的恢复命令，并显示来源机器
- **本地 CLI 查询与只读 MCP 服务** —— 在终端检索、读取会话与查看用量报表（`codesesh search`、`codesesh show`、`codesesh usage`），或通过只读 stdio MCP 服务（`codesesh mcp`）向兼容 MCP 的编程 Agent 暴露本地历史与文件轨迹

**底层能力：** 零配置、默认本地运行（无账号、无遥测）、实时刷新、带可恢复历史索引的 SQLite 缓存、键盘导航、浅色与深色主题，以及英文、简体中文、日文界面。

---

## 使用 Hub 与 Worker 汇总多台机器

运行 `codesesh hub` 提供只负责查询的 Web UI，在需要采集的机器上配对独立的 `codesesh worker`。来源节点面板提供配对引导、采集健康状态、重采集和 Worker 替换管理。macOS、Linux 与 Windows 均提供用户级后台服务命令。部署、迁移和恢复步骤见 [Hub/Worker 指南](docs/guides/hub-worker.md)。

## 支持的 Agent

<!-- repo-fact:agents:start -->

| Agent           | 状态     | 用量 | 记录费用 | 工具结果 | 推理 | 会话树 | 恢复命令 |
| --------------- | -------- | ---- | -------- | -------- | ---- | ------ | -------- |
| Claude Code     | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | ✓        |
| Qoder           | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | ✓        |
| Qoder CN        | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | ✓        |
| Cursor          | 已支持   | ◐    | —        | ✓        | —    | —      | —        |
| Droid           | 已支持   | ◐    | —        | ✓        | ✓    | ✓      | ✓        |
| Kimi-Cli        | 已支持   | ◐    | —        | ✓        | ✓    | —      | ✓        |
| Kimi-Code       | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | ✓        |
| Codex           | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | ✓        |
| Grok            | 已支持   | ✓    | ✓        | ✓        | ✓    | ✓      | ✓        |
| Pi              | 已支持   | ✓    | ✓        | ✓        | ✓    | ✓      | ✓        |
| Pi Roam         | 已支持   | ✓    | ✓        | ✓        | ✓    | ✓      | —        |
| oh-my-pi        | 已支持   | ✓    | ✓        | ✓        | ✓    | ✓      | ✓        |
| OpenCode        | 已支持   | ✓    | ✓        | ✓        | ✓    | ✓      | ✓        |
| ZCode           | 已支持   | ◐    | ✓        | ✓        | ✓    | ✓      | —        |
| MiniMax Code    | 已支持   | ✓    | ✓        | ✓        | ✓    | ✓      | ✓        |
| DSH             | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | —        |
| Dim             | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | —        |
| DeepChat        | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | —        |
| Cherry Studio   | 已支持   | ✓    | ✓        | ✓        | ✓    | —      | —        |
| Antigravity Desktop | 部分支持 | ✓    | —        | ✓        | ✓    | ✓      | —        |
| Antigravity CLI | 部分支持 | ✓    | —        | ✓        | ✓    | ✓      | —        |
| Gemini CLI      | 已支持   | ✓    | —        | ✓        | ✓    | ✓      | ✓        |

<!-- repo-fact:agents:end -->

✓ 可用 · ◐ 部分可用（例如只有输入和输出 Token）· — 不可用。没有记录费用或记录为 0 时，CodeSesh 按模型价格估算。

各工具专题指南：[Claude Code 历史会话](https://codesesh.xingkaixin.me/zh/guides/claude-code-session-history/) · [Codex CLI 历史对话](https://codesesh.xingkaixin.me/zh/guides/codex-session-history/) · [OpenCode 历史会话](https://codesesh.xingkaixin.me/zh/guides/opencode-session-history/) · [Cursor 历史对话](https://codesesh.xingkaixin.me/zh/guides/cursor-session-history/) · [Gemini CLI](https://codesesh.xingkaixin.me/zh/guides/gemini-cli-session-history/) · [Antigravity](https://codesesh.xingkaixin.me/zh/guides/antigravity-session-history/) · [Pi](https://codesesh.xingkaixin.me/zh/guides/pi-session-history/) · [Droid](https://codesesh.xingkaixin.me/zh/guides/droid-session-history/) · [Kimi CLI](https://codesesh.xingkaixin.me/zh/guides/kimi-session-history/) · [Token 用量与成本](https://codesesh.xingkaixin.me/zh/guides/usage-and-costs/)。

oh-my-pi 读取默认 profile 的 `~/.omp/agent/sessions`；在 macOS 和 Linux 上，若 `$XDG_DATA_HOME/omp` 存在，则读取 `$XDG_DATA_HOME/omp/sessions`。子 Agent 和 advisor 会话显示为子会话。暂不包含命名 profile 和 `model_usage` 记录（标题生成等对话之外的模型调用）。

Pi Roam 读取多实例的 `server/store.sqlite` 与按会话隔离的 `workers/<id>/store.sqlite`（WAL 模式），默认目录为 macOS 的 `~/Library/Application Support/Pi/pis`、Linux 的 `${XDG_DATA_HOME:-~/.local/share}/pi/pis`、Windows 的 `%LOCALAPPDATA%\Pi\pis`；可通过 `PI_ROAM_DATA_DIR` 指向自定义 `pis` 目录或单个 `--dir` 实例目录。子代理对话作为独立子会话展示且不重复计算 fork 前缀用量，暂不支持恢复命令。详情见[兼容说明](docs/agents/pi-roam.md)。

Antigravity Desktop 自动读取 `~/.gemini/antigravity/conversations/*.db`，可用 `ANTIGRAVITY_CONVERSATIONS_DIR` 指定其他对话目录。Desktop 与 CLI 独立展示，复用相同的 SQLite 解析能力。仅支持本地 SQLite 历史，旧 `.pb` 历史和未落盘到本地的云端会话不会导入。

Antigravity CLI 支持本地 SQLite 对话、标题、工作区信息、工具调用、步骤时间，以及按请求记录的用量与模型名称；费用按模型价格估算。同时发现 `~/.t3/userdata/providers/antigravity` 下的 Antigravity ACP profile（可用 `T3CODE_HOME` 指定其他 T3 目录），统一归入 Antigravity Agent。设置 `AGY_CONVERSATIONS_DIR` 则只读取指定的单个对话目录。保留已确认的文本结果和明确错误，数值工具状态仍为未知。暂不支持 IDE `.pb` 历史。详情见[兼容说明](docs/agents/antigravity-cli.md)。

OpenCode 支持 V1 SQLite 历史与 V2 `2.0.15` 数据结构。可通过 `OPENCODE_DB` 指定自定义数据库，相对路径基于 `XDG_DATA_HOME/opencode`，默认目录为 `~/.local/share/opencode`。V1 向 V2 迁移期间，尚未复制的会话从 V1 表读取；费用采用会话累计值，避免重复计算 fork 复制的历史。支持内容及验证边界见 [兼容设计](docs/agents/opencode-v2.md)。

Droid 读取 `~/.factory/sessions` 与 `~/.factory/projects` 中的 Factory 会话，可通过 `FACTORY_HOME_OVERRIDE` 指定其他主目录。Droid 只保存会话级用量，Dashboard 把会话及其子 Agent 的 Token 与估算费用计入根会话的最后活跃日。未记录模型或工作目录的旧会话不显示费用或项目。

MiniMax Code 支持 CLI 0.4.12 的 `v2/sqlite/runtime-state.sqlite`，包含会话树、思考、工具调用和用量。默认依次查找 `~/.minimax`、`~/.minimax-code`，选择首个存在数据库的目录；`MINIMAX_DATA_DIR` 优先于 `MAVIS_DATA_DIR`。同步会识别已有消息的修改和删除，不限于追加消息。媒体仅展示可用引用；旧 ledger 布局和 Desktop 兼容性未验证。详情见 [接入设计](docs/agents/minimax-code.md)。

Dim 读取 Rust 版本的 SQLite 存储（`rust/dimcode.sqlite`），默认同时发现 `~/.dimcode`、`~/.dimcode-alpha` 与 `~/.dimcode-nightly`，包含时间线消息、推理、工具结果、Token 用量与子代理会话树；可通过 `DIMCODE_HOME` 指定单个数据目录。暂不支持恢复命令。详情见[兼容说明](docs/agents/dim.md)。

DeepChat 支持新版未加密的 `app_db/agent.db`，包含原生及 ACP 会话。
可通过 `DEEPCHAT_USER_DATA_DIR` 指定用户数据目录。
旧版 `chat.db`、SQLCipher 加密库和恢复会话命令暂不支持。
ACP 会话按 DeepChat 来源统计，不与外部 Agent 的原始记录自动去重。

Cherry Studio 支持 2.x 的 `Data/cherrystudio.sqlite`，包含 Agent 会话（Claude Code、Pi、DSH）
和普通助手聊天的当前分支。聊天消息及用量按当前分支统计，不包含其他候选回复。
普通聊天按用户数据目录分组，Agent 会话保留工作目录。自定义或便携版数据目录可通过
`CHERRYSTUDIO_USER_DATA_DIR` 指定。用量读取 Cherry 已汇总的消息统计，避免重复累计。
非零美元费用保留原值；零美元费用和其他币种在有模型定价时估算美元费用。旧版 1.x 的
`agents.db`、独立子 Agent 会话树及恢复会话命令暂不支持。会话统一归属 Cherry Studio，
不跨 Agent 去重。

接入新 Agent 见[扩展清单](#扩展新-agent)。

---

## 快速开始

### 环境要求

<!-- repo-fact:node-version:start -->

- npm launcher 需要 Node.js 22+；独立原生可执行文件不需要 Node。
  源码构建使用 `mise.toml` 固定的 Node 24 和 `rust-toolchain.toml` 固定的 Rust 工具链。

<!-- repo-fact:node-version:end -->

<!-- repo-fact:pnpm-version:start -->

- 源码构建需要 pnpm 12.29.0

<!-- repo-fact:pnpm-version:end -->

原生目标为 macOS arm64/x64、Linux x64 GNU 和 Windows x64。Linux 最低要求 **glibc 2.35**，
CI 与 release 验收固定使用 Ubuntu 22.04；首版不支持更旧 glibc、musl 或 Linux arm64。

### 安装与运行

```bash
# 运行已发布的 CLI
npx codesesh
```

浏览器会自动打开 `http://localhost:4521`。如果默认端口被占用，CodeSesh 会自动尝试下一个可用端口。

### 原生安装（无需 Node.js）

macOS / Linux x64（glibc 2.35+）：

```sh
curl -sSfL https://codesesh.xingkaixin.me/install.sh | sh
codesesh
```

默认安装到 `~/.local/bin`。再次运行安装命令即可更新。指定版本或安装目录：

```sh
curl -sSfL https://codesesh.xingkaixin.me/install.sh | CODESESH_VERSION=1.1.1 CODESESH_INSTALL_DIR="$HOME/.local/bin" sh
```

macOS（Homebrew）：

```sh
brew install xingkaixin/tap/codesesh
codesesh
# 更新
brew upgrade codesesh
```

Windows x64（先安装 Scoop）：

```powershell
scoop bucket add xingkaixin https://github.com/xingkaixin/scoop-bucket
scoop install xingkaixin/codesesh
codesesh
# 更新
scoop update codesesh
```

更新前停止正在运行的 CodeSesh，更新后重新启动。各渠道独立管理；如果安装过多个渠道，
请检查 PATH 中实际使用的命令。安装脚本不修改 shell 配置，也不覆盖符号链接。
卸载使用 `brew uninstall codesesh`、`scoop uninstall codesesh`，或删除 curl 安装目录中的
`codesesh` 文件；用户配置和索引保留。

### 从源码构建

```bash
git clone https://github.com/xingkaixin/codesesh.git
cd codesesh

pnpm install
pnpm build
pnpm serve
```

本地服务运行 Rust 可执行文件和内嵌 Web UI。release 编译前需要先构建 Web；
`pnpm build` 按这个顺序执行两步。

---

## 使用方式

### 基础用法

```bash
# 启动 Web UI（默认端口 4521）
npx codesesh

# 自定义起始端口
npx codesesh --port 8080
npx codesesh -p 8080

# 启动但不自动打开浏览器
npx codesesh --no-open
```

### 按时间筛选

```bash
# 只显示最近 3 个本地自然日内有活动的会话
npx codesesh --days 3

# 显示全部会话（不限时间）
npx codesesh --days 0

# 显示指定日期之后有活动的会话（覆盖 --days）
npx codesesh --from 2025-01-01

# 显示某个日期范围内的会话
npx codesesh --from 2025-01-01 --to 2025-03-31
```

### 按目录筛选

```bash
# 只显示当前项目的会话
npx codesesh --cwd .

# 只显示指定路径的会话
npx codesesh --cwd /Users/you/projects/my-app
```

### 按 Agent 筛选

```bash
# 只显示 Claude Code 的会话
npx codesesh --agent claudecode

# 只显示 Cursor 的会话
npx codesesh --agent cursor

# 多个 Agent，用逗号分隔
npx codesesh --agent claudecode,cursor
```

### 直接打开指定会话

```bash
# 通过 Agent 和 ID 直接跳转到某个会话
npx codesesh --session claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8
```

### JSON 输出（用于脚本）

```bash
# 以 JSON 格式输出会话索引，不启动服务器
npx codesesh --json
npx codesesh -j
```

输出是索引，包含 `agents` 摘要与 `sessions` 数组。每个会话条目只有元数据（reference、标题、
目录、项目身份、时间戳、token/成本统计与智能标签），**不包含**消息、工具调用、推理过程与文件
活动，因此不能作为历史记录的备份。会话内容仍保存在各 Agent 自己的数据目录中。

### 本地 CLI 查询与只读 MCP 服务

无需启动 Web 服务，即可在终端检索和读取本地会话（始终只读，不修改 Agent 原始历史）：

```bash
# 搜索缓存中的本地会话（省略 --days 默认搜索全部历史）
codesesh search "auth middleware" --agent claudecode --cwd . --limit 10
codesesh search --tag bugfix --file-kind edit --json

# 查看单个会话的元数据与消息内容（请替换为 `codesesh search` 返回的会话引用）
codesesh show claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8 --limit 20 --no-tools
# 传入 --json 可同时输出结构化元数据、消息与 fileActivity 文件活动
codesesh show claudecode://3b0e4ead-eba9-43e7-9fac-b30647e189f8 --role assistant --json

# 查看按日、按周、按月或按会话聚合的 token 与费用报表
codesesh usage daily --days 7 --breakdown
codesesh usage session --limit 20 --json

# 启动本地只读 stdio MCP 服务（基于 stdin/stdout 的 JSON-RPC 2.0）
codesesh mcp
```

`codesesh mcp` 提供四个只读工具：

- `list_recent_sessions` —— 按 Agent、项目或天数列出最近会话
- `search_sessions` —— 支持全文、CJK 子串与结构化筛选的跨会话搜索
- `get_session` —— 读取单个会话的元数据、文件活动与分页消息
- `get_file_history` —— 查询读取、编辑、写入或删除过指定路径文件的会话

MCP 客户端配置示例：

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

传入 `--no-cache` 会扫描本机来源到临时缓存执行查询，不写入持久缓存，也不创建或迁移 `state.db`（若已有 `state.db`，仍会以只读方式加载其中的价格覆盖规则）。当已有 CodeSesh 实例持有缓存锁，或处于 Hub/Worker 数据目录时，存在现存缓存则直接只读打开；若尚无缓存，则扫描可用的本机来源到临时缓存（无本机来源时查询空临时缓存：列表/搜索返回空列表，`show` 与 `get_session` 返回 `Session not found`），不会修改 Hub 或 Worker 状态。

### CLI 参数一览（无子命令默认启动）

下表参数与默认值适用于直接运行 `codesesh`（不带子命令）的场景；`search`、`show` 与 `usage` 的默认值和 `--json` 输出格式见上文示例（`mcp` 始终通过 stdio JSON-RPC 通信）：

| 参数 | 简写 | 默认值 | 说明 |
|------|------|--------|------|
| `--port` | `-p` | `4521` | HTTP 服务器起始端口；被占用时自动尝试下一个可用端口 |
| `--host` | — | `127.0.0.1` | HTTP 服务器绑定地址，支持逗号分隔多个地址或主机名（如 `127.0.0.1,192.168.1.20,mac.tailnet.ts.net` 或 `0.0.0.0`）；非回环地址需配合 `--remote-access` |
| `--auth` | — | `false` | 本机访问也要求 API 访问 token |
| `--no-auth` | — | `false` | 禁用 API 访问 token 认证，包括配合 `--remote-access` 使用时（与 `--auth` 互斥） |
| `--remote-access` | — | `false` | 允许网络或反向代理访问；默认要求 API 访问 token（除非显式传入 `--no-auth`） |
| `--tls-cert` | — | — | TLS 证书路径；远程访问改用 HTTPS |
| `--tls-key` | — | — | 与 `--tls-cert` 对应的私钥路径 |
| `--trust-proxy` | — | `false` | 由 CodeSesh 前面的反向代理终止 TLS |
| `--public-url` | — | — | 与 `--trust-proxy` 配合使用的公开 HTTPS origin，用于启动链接和同源检查 |
| `--days` | `-d` | `7` | 只包含最近 N 个本地自然日内有活动的会话（`0` = 全部） |
| `--cwd` | — | — | 筛选指定项目目录（`.` = 当前目录） |
| `--agent` | `-a` | 全部 | 筛选指定 Agent，逗号分隔 |
| `--from` | — | — | 指定日期之后有活动的会话 `YYYY-MM-DD`（覆盖 `--days`） |
| `--to` | — | — | 指定日期之前有活动的会话 `YYYY-MM-DD` |
| `--session` | `-s` | — | 直接打开某个会话（`agent://session-id`） |
| `--json` | `-j` | `false` | 输出会话索引 JSON 后退出（仅元数据，不含消息） |
| `--no-open` | — | `false` | 不自动打开浏览器 |
| `--trace` | — | `false` | 打印性能追踪日志 |
| `--cache` | — | `true` | 优先使用缓存扫描结果（`--no-cache` 禁用持久缓存） |
| `--clear-cache` | — | `false` | 启动前清空扫描缓存 |
| `-v` | — | — | 打印版本号 |
| `-h` / `--help` | — | — | 显示帮助信息 |

本机访问默认不要求 API token。用 `--auth` 为回环监听启用 token 认证。不启用时，同一台机器上的
其他用户和进程可以访问已索引的会话和写入 API。Host 与跨域请求检查始终开启。

`--remote-access` 默认启用 token 认证，包括后端在反向代理后监听回环地址的情况。在 Tailscale
等可信私网或已配置前置鉴权的反向代理后，可同时传入 `--no-auth` 关闭浏览器和普通 API 的 token
检查；跨域检查以及 Worker 配对和上传凭证仍保持启用。绑定非回环
地址必须使用 `--remote-access`。信任代理时还要求回环 `--host` 和 HTTPS `--public-url`。启用
认证后，每个服务进程都会生成新的 token，并放进启动 URL。请把这个 URL 当作密码，不要分享或
保存。Worker 配对和上传凭证不受影响。

token 只认证请求方，不加密传输。没有 TLS 时，token 和完整会话内容以明文经过网络，URL 中的
token 还可能出现在反向代理的访问日志里。二选一：

```bash
# 由 CodeSesh 终止 TLS
npx codesesh --host 0.0.0.0 --remote-access --tls-cert ./cert.pem --tls-key ./key.pem

# 由反向代理终止 TLS；CodeSesh 保持绑定回环地址
npx codesesh --host 127.0.0.1 --remote-access --trust-proxy \
  --public-url https://codesesh.example.com
```

`--trust-proxy` 要求每个 API 请求都带 `X-Forwarded-Proto: https`，否则拒绝请求。这个请求头
只能校验代理的转发配置，无法证明是哪个客户端发出的。因此 CodeSesh 强制后端绑定回环地址，
网络客户端无法直接访问 HTTP 监听。打印和自动打开的启动 URL 使用 `--public-url`。

只用 `--remote-access`、不配置任一 TLS 方式时，CodeSesh 仍会在非回环地址启动，并提示传输
未加密。

模型估算价格来自 [models.dev](https://models.dev/api.json)，缓存在 `~/.codesesh/models-dev-pricing.json`，有效期为 24 小时。启动时不等待网络，使用本地缓存（过期也可用），没有可用缓存时使用内置价格。服务启动后，后台任务在缓存缺失或过期时下载新价格，最多等待 10 秒，并每 6 小时检查一次。`--json` 使用本地价格，不刷新。网络失败时保留当前价格。

在**模型定价**面板点击**更新模型和价格**，可立即下载官方目录。新目录发布后即可搜索新增模型。历史费用重算包含此前缺少价格的会话。面板显示重算状态，完成后刷新未匹配模型列表。已有定价规则继续生效。

---

## Web UI 说明

CodeSesh 启动后，你将看到：

1. **Dashboard** —— 展示所选日期范围内的核心指标、紧凑的最近会话列表、每日 Token 活跃、模型与 Agent 分布、按智能标签统计的工作类型分布以及活跃时段
2. **瞬时命令面板与结构化搜索** —— 按 `⌘K` / `Ctrl+K`（或点击侧边栏搜索）在当前页面之上浮层打开命令面板，支持输入即搜、宽屏实时预览、打开已收藏会话和快捷导航；按 `Shift+Enter` 或点击展开可进入完整结构化搜索页，按 Agent、项目、标签、工具、文件活动或成本筛选
3. **项目视图** —— 查看项目总量、最近活动、Agent 构成、项目级 Dashboard 和单个仓库或项目身份下的会话
4. **侧边栏导航与会话树** —— 切换总览、项目和已收藏会话；在 Agent 页面按项目分组展示会话树，在项目页面展示该项目的会话树。底部将来源状态卡片与偏好设置、独立的**定价**按钮分离
5. **时间范围控制** —— 通过滚动时间预设、全部历史或自定义日期范围筛选整个 Web UI
6. **会话列表** —— 按最新时间排序浏览会话，每张卡片显示标题、工作目录、消息数和总成本
7. **会话别名、智能标签与收藏** —— 在本地重命名会话、通过智能标签识别会话意图，在侧边栏固定重要会话，并从侧边栏或命令面板快速打开已收藏会话
8. **会话详情** —— 点击任意会话查看完整回放，顶部提供紧凑指标条（窄屏自动换行，展示消息数、工具调用数、Token 总量及可用时的缓存命中率提示、以及估算时带标注的费用）与行内 Markdown 复制/导出操作，并包含会话收据 PNG、用户消息、带模型标签的 Assistant 回复、工具调用、推理步骤、文件活动和 Agent 恢复命令复制
9. **快捷键** —— 通过快捷键面板（`?`）查看在会话或结果间移动、跳到首项或末项，以及打开命令面板等操作
10. **实时同步** —— 服务运行期间，本地新增或更新的会话会自动反映到界面

---

## 开发

```bash
# 构建所有包
pnpm build

# 清理构建产物
pnpm clean

# Lint
pnpm lint
pnpm lint:fix

# 格式化
pnpm format
pnpm format:check

# 测试
pnpm test
pnpm test:watch

# 性能 benchmark
pnpm bench:perf

# 部署落地页到 Cloudflare Workers
pnpm deploy:www
```

Rust 后端通过 Cargo 测试。Playwright 使用原生服务器验证浏览器流程；后端进程契约提供独立的
兼容性检查。

落地页部署到 `codesesh` Worker，正式域名为 `codesesh.xingkaixin.me`。
使用 mise 全局安装且已登录的 `cf`，不要将 `cf` 或 Wrangler 加入项目依赖。
`pnpm deploy:www` 构建契约和 Astro 站点，生成 `.cloudflare/output/v0/`，
然后运行 `cf deploy --prebuilt`，避免自动配置安装构建工具。
输出采用 cf 当前的 v0 beta 格式，已使用 cf 1.0.0-beta.12 验证。
只验证、不上传时，先运行 `pnpm --filter @codesesh/contract build` 和
`pnpm --filter @codesesh/www build:cf`，再运行
`(cd apps/www && cf deploy --prebuilt --dry-run)`。

准备脚本生成 `_headers`，仅为构建中实际存在的 `/_astro/` 资源设置一年缓存。
Workers 会将通配符响应头应用到 404，因此使用精确路径避免缓存缺失资源。
HTML 和未版本化文件使用 Workers 默认策略。部署产物排除 Finder 元数据。
部署显式启用尾斜杠 URL 和 `404-page`，使用 `apps/www/public/404.html`，
让缺失资源返回 404，而不是首页。统计仅使用 Umami，保持 Cloudflare Web Analytics
自动注入关闭。

Pages 迁移已完成，旧 Pages 项目可以删除。站点仅通过正式自定义域名提供访问；
生成的部署配置显式关闭 `workers.dev` 和版本预览地址。

### 复现 CI 必需检查

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) 是事实源，包含 Rust、前端、浏览器和
原生制品检查。下列命令列出工作流门禁，按对应 job 顺序运行。
含 `${{ matrix.* }}` 的行是 CI 模板，本地使用 `pnpm package:artifact` 和 `pnpm test:e2e`：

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

本地运行只覆盖当前主机。原生目标为 macOS arm64/x64、Linux x64 GNU（glibc 2.35+）和 Windows x64；
各目标仍需要对应 runner 和安装验收。详见[制品指南](docs/engineering/rust-packaging.md)。

### 性能 Benchmark

```bash
# 使用 warm cache，对自动选择的代表性会话跑 benchmark
pnpm bench:perf -- --days 0 --iterations 3

# 启用 cold start 和 React 渲染 profile
pnpm bench:perf -- --cold --react-profile --target heaviest --navigation direct
```

### CI 与发布边界

前端、契约、文档和完整 Rust 测试在 Linux / Node 24 执行一次。CI 阶段由 Linux 与 Windows
执行原生打包、进程生命周期与 Node 22.0.0 / Node 24 安装验收；macOS arm64 与 Windows x64 在改动
Rust 或构建配置时运行 Clippy 和 `pnpm test:rust:platform`。四个原生目标的完整构建、安装验收与
`scripts/rust/verify-set.mjs` 统一在 Release 工作流执行。平台选择依据见[测试策略](docs/engineering/testing.md)。旧 Node 差分套件已移除，
锁定参考包仅保留给手动性能对照。

更新版本号与发布记录不会发布包。
Release workflow 仅由 `v*` tag 触发；正式发布需单独授权并完成[发布清单](docs/engineering/release-guide.md)。

### 开发流程

构建并启动原生应用：

```bash
pnpm dev
```

修改后端或内嵌 Web 后，需要重新构建并重启进程。`pnpm serve` 启动已有构建。
也可以直接传入 CLI 参数：

```bash
./target/release/codesesh --cwd . --days 3
```

独立 Astro 产品站使用 `pnpm dev:www` 开发。

### 项目结构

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

`docs/architecture.md` 说明一次扫描如何经过这些模块；`docs/design/sqlite-storage.md` 说明缓存和
搜索索引；`docs/engineering/performance.md` 说明性能由哪些检查保证，以及新增检查放在哪里。

### 扩展新 Agent

Agent 来源解析和浏览器展示分别声明：

1. 在 `crates/codesesh-core/src/agents/` 添加 Rust 适配器并注册扫描入口。
2. 在 `crates/codesesh-core/src/discovery/paths.rs` 添加默认路径和环境变量覆盖。
3. 在 `crates/codesesh-core/src/agents/catalog.json` 修改公开元数据和展示能力，再运行
   `pnpm generate:rust-contract`；浏览器端目录由此生成，不维护第二份值。
4. 在 `apps/web/public/icon/agent/` 和 `apps/www/public/icon/agent/` 添加 SVG。
5. 在 `apps/web/src/components/session-detail/tool-strategy/` 注册自定义工具展示。

使用来源格式 fixture 和进程契约检查消息、用量、工具及增量行为。注册检查覆盖图标、
resume 声明和工具展示策略。


本地数据库、模型价格缓存和日志默认统一放在 `~/.codesesh/`（Windows 为
`%USERPROFILE%\.codesesh\`）。首次迁移前请退出旧版本，并确认终端提示；非交互运行需在
退出旧版本后传入 `--migrate-data`。迁移校验通过后清理旧文件，所有保留路径都会逐项列出。
已有 `CODESESH_STATE_DIR`、`CODESESH_LOG_DIR` 配置继续有效。
详见[数据目录迁移](docs/design/sqlite-storage.md#数据目录迁移)。
