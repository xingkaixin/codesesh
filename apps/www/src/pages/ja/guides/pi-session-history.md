---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: pi-session-history
---

Pi はローカルのセッション履歴を `~/.pi/agent/sessions/` 配下に JSONL ファイルとして保存します（`PI_CODING_AGENT_DIR`、`PI_CODING_AGENT_SESSION_DIR`、または `~/.pi/agent/settings.json` の絶対パス `sessionDir` で変更可能）。ターミナルから再開するには `pi --session <session-id>`、リポジトリ横断で検索・再生・記録済みコスト確認を行うには `npx codesesh --agent pi --days 0` を実行します。

## Pi のセッション保存場所と優先順位

CodeSesh は次の優先順で Pi のセッションディレクトリを参照します。

1. **`PI_CODING_AGENT_SESSION_DIR`：** セッションディレクトリを直接指定。
2. **`~/.pi/agent/settings.json` の `sessionDir`：** 絶対パスで設定されている場合に使用。
3. **既定パス（`~/.pi/agent/sessions/`）：** `PI_CODING_AGENT_DIR` 設定時は `$PI_CODING_AGENT_DIR/sessions/`。

**Pi Roam**（macOS は `~/Library/Application Support/Pi/pis/`、Linux は `~/.local/share/pi/pis/`、Windows は `%LOCALAPPDATA%\Pi\pis\`、`PI_ROAM_DATA_DIR` で上書き可）や **oh-my-pi**（`~/.omp/agent/sessions/`）もあわせて自動検出できます。

## ターミナルから Pi セッションを再開する

セッション ID が分かっている場合は CLI から直接再開します：

```sh
pi --session <session-id>
```

エラー文言や編集ファイル名しか覚えていない場合は、先に CodeSesh で横断検索し、詳細画面から `pi --session <session-id>` コマンドをコピーできます。

## CodeSesh で Pi の履歴を検索・再生する

ローカルの Pi 履歴をすべてスキャンする：

```sh
npx codesesh --agent pi --days 0
```

Pi・Pi Roam・oh-my-pi をまとめて表示する：

```sh
npx codesesh --agent pi,pi-roam,omp --days 0
```

`http://localhost:4521` では次の操作が可能です。

- **リポジトリ横断検索：** 本文、ツール出力、推論、変更ファイルパスをまとめて検索できます。
- **サブエージェントとフォーク系譜の整理：** `pi-subagents` などの委譲セッションを親配下にネストしつつ、fork / clone 関係も区別して表示します。
- **記録済みコストの確認：** Pi が記録した費用とトークン内訳をそのまま集計できます。

## Pi のセッションが見つからない場合

- **相対パスの `sessionDir` を確認する。** 相対パスは起動ディレクトリ依存となるため、`settings.json` に絶対パスを書くか `PI_CODING_AGENT_SESSION_DIR` を設定してください。
- **`--days 0` を付ける。** 既定では直近 7 日間のみ表示されます。
- **環境変数をそろえる。** CodeSesh を起動するシェルにも同じ `PI_CODING_AGENT_DIR` / `PI_CODING_AGENT_SESSION_DIR` を設定してください。

他ツールの比較は[保存先比較表](/ja/guides/session-history/)、集計機能は[使用量とコストガイド](/ja/guides/usage-and-costs/)を参照してください。
