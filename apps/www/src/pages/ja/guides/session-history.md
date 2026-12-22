---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: session-history
---

多くのローカル AI コーディングエージェントは、ホームディレクトリ配下の隠し JSONL フォルダや SQLite データベースに会話履歴を分散保存します。保存形式や保持期間がツールごとに異なるため、複数ツールを併用すると過去の経緯をたどりにくくなります。CodeSesh はこれらのローカル記録を 1 つの Web UI に集約し、データを外部へ送信せずに検索・再生できます。

個別ツールの保存構成、アーカイブ先、保持期間、標準の再開コマンドを調べたい場合は、各専用ガイドを参照してください。

- [Claude Code 会話履歴・再開ガイド](/ja/guides/claude-code-session-history/)
- [Codex CLI セッション履歴・再開ガイド](/ja/guides/codex-session-history/)
- [Cursor チャット履歴・アーカイブ検索ガイド](/ja/guides/cursor-session-history/)
- [OpenCode セッション一覧・履歴ガイド](/ja/guides/opencode-session-history/)
- [Gemini CLI 会話履歴ガイド](/ja/guides/gemini-cli-session-history/)

## 主なエージェントの標準保存場所

`~` は現在のユーザーのホームディレクトリです。CodeSesh は標準で次の場所を読み込みます。

| Agent                                                  | 標準の保存先                                                                                                               | 環境変数による上書き            | 標準の再開コマンド |
| ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------- | ------------------------------- | ------------------ |
| [Claude Code](/ja/guides/claude-code-session-history/) | `~/.claude/projects/`                                                                                                      | `CLAUDE_CONFIG_DIR`             | `claude --resume`  |
| [Codex](/ja/guides/codex-session-history/)             | `~/.codex/sessions/`                                                                                                       | `CODEX_HOME`                    | `codex resume`     |
| [Cursor](/ja/guides/cursor-session-history/)           | `~/Library/Application Support/Cursor/User`（macOS）、`~/.config/Cursor/User`（Linux）、`%APPDATA%\Cursor\User`（Windows） | `CURSOR_DATA_PATH`              | —                  |
| [OpenCode](/ja/guides/opencode-session-history/)       | `~/.local/share/opencode/opencode.db`                                                                                      | `OPENCODE_DB` / `XDG_DATA_HOME` | `opencode -s`      |
| [Gemini CLI](/ja/guides/gemini-cli-session-history/)   | `~/.gemini/tmp/`                                                                                                           | `GEMINI_CLI_HOME`               | `gemini --resume`  |
| Droid                                                  | `~/.factory/sessions/`                                                                                                     | `FACTORY_HOME_OVERRIDE`         | `droid --resume`   |
| Pi                                                     | `~/.pi/agent/sessions/`                                                                                                    | `PI_CODING_AGENT_DIR`           | `pi --session`     |
| Pi Roam                                                | `~/Library/Application Support/Pi/pis/`（macOS）、`~/.local/share/pi/pis/`（Linux）、`%LOCALAPPDATA%\Pi\pis\`（Windows）   | `PI_ROAM_DATA_DIR`              | —                  |
| Antigravity                                            | `~/.gemini/antigravity/conversations/`                                                                                     | `ANTIGRAVITY_CONVERSATIONS_DIR` | —                  |

コーディングツールと同じ環境変数が有効なターミナルから CodeSesh を起動してください。`CLAUDE_CONFIG_DIR` や `CODEX_HOME` はツールのルートディレクトリを指し、`projects/` や `sessions/` を直接指すものではありません。アーカイブ先や保持期間などツール固有の詳細は、上表の各専用ガイドを参照してください。

## 標準の再開コマンドだけでは足りない場面

同じリポジトリ内で直近のスレッドを続けるだけなら、各ツール標準の履歴ピッカーが手軽です。一方、エラー文言や編集したファイルパスしか覚えていない場合や、数週間前に別ツール・別 worktree で行った作業を探す場合は、ツール横断で検索できる環境が必要になります。

ツール固有の再開手順やファイル構成は、[Claude Code](/ja/guides/claude-code-session-history/)、[Codex CLI](/ja/guides/codex-session-history/)、[Cursor](/ja/guides/cursor-session-history/)、[OpenCode](/ja/guides/opencode-session-history/)、[Gemini CLI](/ja/guides/gemini-cli-session-history/) の各専用ガイドを確認してください。元ファイルを直接開く際は変更しないでください。

## CodeSesh で会話履歴を検索・再生する

CodeSesh は対応エージェントのローカル記録を SQLite に索引化し、プロジェクトやエージェントをまたいで本文、ツール出力、ファイルパスを検索できます。単体モードではアカウント不要で、履歴はすべて端末内に残ります。単体バイナリなどの導入方法は[インストールガイド](/ja/guides/getting-started/)を参照してください。

Node.js 22 以降を用意し、全期間を対象にして起動します。

```sh
npx codesesh --days 0
```

CodeSesh が `http://localhost:4521`（使用中の場合はターミナルに表示された空きポート）を開きます。閲覧中はターミナルプロセスを起動したままにしてください。

**なぜ `--days 0` を付けるのか？** 通常の `npx codesesh` は起動を速くするため、ローカル日付で直近 7 日間に活動があった会話だけを表示します。古い会話を探す場合は `--days 0` を指定します。

## プロジェクト・エージェント・ファイルから探す

数週間前に `my-app` リポジトリでログインのタイムアウトを修正したものの、Claude Code と Codex のどちらを使ったか覚えていない場合：

1. グローバル検索を開き、会話本文やエラー出力に出てきた特徴的な語句を入力します。
2. プロジェクトフィルター、Agent フィルター、スマートタグで結果を絞ります。
3. 表現を思い出せない場合は `src/auth.ts` のようなファイルパスを検索するか、ファイルアクティビティから該当ファイルを読み書きした会話を一覧表示します。
4. 一致した会話を開いてメッセージやツール呼び出しを時系列で確認し、作業を再開したければ再開コマンドをコピーします。

現在のプロジェクトだけに絞って起動する場合：

```sh
npx codesesh --days 0 --cwd .
```

Claude Code と Codex だけを対象にする場合：

```sh
npx codesesh --days 0 --agent claudecode,codex
```

再生は記録済みの会話とツール出力を読み返すだけで、コマンドの再実行やファイル変更は行いません。画面の概要は[製品デモ](/ja/#tour)、トークンや費用の確認方法は[使用量とコストガイド](/ja/guides/usage-and-costs/)で確認できます。

<span id="troubleshooting"></span>

## 会話が見つからない場合の確認手順

- **期間を確認する。** `--days 0` で再起動するか、画面の期間を「全期間」に切り替えます。`--from`、`--to`、`--cwd`、`--agent` の制限も外して確認してください。
- **ツール別の保持期間とアーカイブ仕様を確認する。** 自動削除の条件やアーカイブ先はツールごとに異なります。詳細は [Claude Code](/ja/guides/claude-code-session-history/)、[Codex CLI](/ja/guides/codex-session-history/)、[Cursor](/ja/guides/cursor-session-history/)、[OpenCode](/ja/guides/opencode-session-history/) の各専用ガイドを確認してください。
- **環境変数を確認する。** `CLAUDE_CONFIG_DIR` や `CODEX_HOME` などが CodeSesh を起動するシェルにも設定されているか確認してください。
- **インデックス完了を待つ。** 初回の取り込みと全文索引はバックグラウンドで進むため、一覧に出てすぐは古い本文がまだ検索対象にならないことがあります。
- **再現する解析問題を報告する。** 元ファイルが存在して読めるのに表示されない場合は、CodeSesh のバージョン、Agent 名、機密情報を除いたエラー内容を添えて [Issue を作成](https://github.com/xingkaixin/codesesh/issues)してください。

## ローカルインデックスの範囲

CodeSesh は読み取り専用のビューアーと検索インデックスであり、元ファイルのバックアップではありません。取り込み前に削除された履歴は復元できず、`--json` 出力もメッセージ全文ではなくセッションのメタデータです。

履歴を長期保存したい場合は、エージェントの元データディレクトリをバックアップしてください。Claude Code・Codex・Cursor の会話を共有用の独立ファイルとして書き出したい場合は [Agent Dump](https://agent-dump.xingkaixin.me/) と併用できます。対応ツール一覧は [CodeSesh の製品紹介](/ja/)で確認できます。
