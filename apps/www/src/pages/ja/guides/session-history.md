---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: session-history
---

ローカル AI コーディングエージェントは、それぞれ異なる隠し JSONL フォルダや SQLite データベースに会話履歴を保存します。複数ツールや複数リポジトリを行き来していると、ツールごとに履歴をたどるのは難しくなります。このページでは各エージェントの既定保存先を比較表で整理し、CodeSesh によるツール横断検索の手順をまとめます。

個別ツールのディレクトリ構成、アーカイブ先、保持期間、標準の再開コマンドを確認したい場合は、各専用ガイドへ進んでください。

- [Claude Code 会話履歴ガイド](/ja/guides/claude-code-session-history/)
- [Codex CLI セッション履歴ガイド](/ja/guides/codex-session-history/)
- [Cursor チャット履歴ガイド](/ja/guides/cursor-session-history/)
- [OpenCode セッション履歴ガイド](/ja/guides/opencode-session-history/)
- [Gemini CLI 会話履歴ガイド](/ja/guides/gemini-cli-session-history/)
- [Antigravity 会話履歴ガイド](/ja/guides/antigravity-session-history/)
- [Pi セッション履歴ガイド](/ja/guides/pi-session-history/)
- [Factory Droid セッション履歴ガイド](/ja/guides/droid-session-history/)
- [Kimi CLI セッション履歴ガイド](/ja/guides/kimi-session-history/)

## エージェント別の標準保存場所一覧

`~` は現在のユーザーのホームディレクトリです。CodeSesh は以下の場所を読み取り専用でスキャンします。

| Agent                                                                | 標準の保存先                                                                                                               | 環境変数による上書き                                      | 標準の再開コマンド |
| -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | ------------------ |
| [Claude Code](/ja/guides/claude-code-session-history/)               | `~/.claude/projects/`                                                                                                      | `CLAUDE_CONFIG_DIR`                                       | `claude --resume`  |
| [Codex](/ja/guides/codex-session-history/)                           | `~/.codex/sessions/`                                                                                                       | `CODEX_HOME`                                              | `codex resume`     |
| [Cursor](/ja/guides/cursor-session-history/)                         | `~/Library/Application Support/Cursor/User`（macOS）、`~/.config/Cursor/User`（Linux）、`%APPDATA%\Cursor\User`（Windows） | `CURSOR_DATA_PATH`                                        | —                  |
| [OpenCode](/ja/guides/opencode-session-history/)                     | `~/.local/share/opencode/opencode.db`                                                                                      | `OPENCODE_DB` / `XDG_DATA_HOME`                           | `opencode -s`      |
| [Gemini CLI](/ja/guides/gemini-cli-session-history/)                 | `~/.gemini/tmp/`                                                                                                           | `GEMINI_CLI_HOME`                                         | `gemini --resume`  |
| [Droid](/ja/guides/droid-session-history/)                           | `~/.factory/sessions/`                                                                                                     | `FACTORY_HOME_OVERRIDE`                                   | `droid --resume`   |
| [Kimi-Cli / Kimi-Code](/ja/guides/kimi-session-history/)             | `~/.kimi/sessions/` · `~/.kimi-code/sessions/`                                                                             | `KIMI_SHARE_DIR` / `KIMI_CODE_HOME`                       | `kimi -r`          |
| [Pi](/ja/guides/pi-session-history/)                                 | `~/.pi/agent/sessions/`                                                                                                    | `PI_CODING_AGENT_DIR`                                     | `pi --session`     |
| Pi Roam                                                              | `~/Library/Application Support/Pi/pis/`（macOS）、`~/.local/share/pi/pis/`（Linux）、`%LOCALAPPDATA%\Pi\pis\`（Windows）   | `PI_ROAM_DATA_DIR`                                        | —                  |
| [Antigravity Desktop / CLI](/ja/guides/antigravity-session-history/) | `~/.gemini/antigravity/conversations/` · `~/.gemini/antigravity-cli/conversations/`                                        | `ANTIGRAVITY_CONVERSATIONS_DIR` / `AGY_CONVERSATIONS_DIR` | —                  |

コーディングツールと同じ環境変数が有効なシェルから CodeSesh を起動してください。`CLAUDE_CONFIG_DIR` や `CODEX_HOME` は各ツールのルートディレクトリを指定します。

## 複数エージェントを 1 つのローカル Web UI で横断検索

エラー文言や編集したファイルパスしか覚えておらず、どのツールや worktree で作業したか分からない場合は、CodeSesh でローカル履歴を 1 つの SQLite インデックスにまとめて検索できます。セッション内容は外部へ送信されません。

対応エージェントの全期間をスキャンして起動する：

```sh
npx codesesh --days 0
```

`http://localhost:4521`（使用中なら次の空きポート）が開きます。Node.js を使わない導入方法は[インストールガイド](/ja/guides/getting-started/)を参照してください。

現在のリポジトリだけに絞る場合：

```sh
npx codesesh --days 0 --cwd .
```

複数の指定エージェントだけを対象にする場合：

```sh
npx codesesh --days 0 --agent claudecode,codex,opencode
```

## プロジェクト・ファイル・タグで横断結果を絞る

1. `⌘K` / `Ctrl+K` またはグローバル検索を開き、本文キーワード・エラー文字列・識別子を入力します。
2. リポジトリ、エージェント、スマートタグ（修正、リファクタ、機能、テストなど）で絞り込みます。
3. 文言を思い出せない場合は `src/auth.ts` などのファイルパス検索や**ファイルアクティビティ**から、ツールをまたいで該当ファイルを触った会話を逆引きします。
4. 一致した会話を読み取り専用で再生し、作業を続けるときは対応ツールの再開コマンドをコピーします。

UI の雰囲気は[製品デモ](/ja/#tour)、エージェント横断のコスト確認は[使用量とコストガイド](/ja/guides/usage-and-costs/)で確認できます。

<span id="troubleshooting"></span>

## 会話が見つからない場合の確認手順

- **期間を確認する。** 通常の `npx codesesh` は直近 7 日間のみ表示します。`--days 0` で再起動するか画面で「全期間」を選び、制限の強い `--from`・`--to`・`--cwd`・`--agent` を外して確認してください。
- **環境変数を確認する。** カスタムディレクトリ変数が CodeSesh 起動シェルにも引き継がれているか確認します。
- **ツール固有の保持期間・アーカイブを確認する。** 自動削除条件やアーカイブ先は上表の各専用ガイドを参照してください。
- **バックグラウンド索引の完了を待つ。** 初回スキャン時は一覧表示のあとに本文インデックスが順次完了します。
- **解析不具合を報告する。** 読めるファイルが表示されない場合はバージョン・Agent 名・機密を除いたログを添えて [Issue](https://github.com/xingkaixin/codesesh/issues) を作成してください。

## 読み取り専用の境界とバックアップ

CodeSesh は読み取り専用の検索インデックスであり、バックアップツールではありません。取り込み前に削除された履歴は復元できません。長期保存には元ディレクトリを直接バックアップし、共有用の独立ファイル書き出しが必要な場合は [Agent Dump](https://agent-dump.xingkaixin.me/) と併用してください。対応する 21 種のツール一覧は [CodeSesh の製品紹介](/ja/)にあります。
