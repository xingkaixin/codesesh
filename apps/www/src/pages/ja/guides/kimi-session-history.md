---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: kimi-session-history
---

Kimi-Cli はローカルのセッション履歴を `~/.kimi/sessions/`（`KIMI_SHARE_DIR` でルート上書き）、Kimi-Code は `~/.kimi-code/sessions/`（`KIMI_CODE_HOME` でルート上書き）に保存します。ターミナルから再開するには `kimi -r <session-id>`、両方の履歴をリポジトリ横断で検索・再生するには `npx codesesh --agent kimi,kimi-code --days 0` を実行します。

## Kimi-Cli と Kimi-Code の保存場所

CodeSesh は両方のディレクトリを自動検出します。

- **Kimi-Cli（`kimi`）：** `~/.kimi/sessions/`（`KIMI_SHARE_DIR` で `~/.kimi` を置換）
- **Kimi-Code（`kimi-code`）：** `~/.kimi-code/sessions/`（`KIMI_CODE_HOME` で `~/.kimi-code` を置換）

いずれも読み取り専用でスキャンされ、元のログファイルは変更されません。

## ターミナルから Kimi セッションを再開する

セッション ID が分かっている場合は CLI から再開します：

```sh
kimi -r <session-id>
```

エラー内容や変更ファイル名から探したいときは、CodeSesh で横断検索してから詳細画面の `kimi -r <session-id>` コマンドをコピーできます。

## CodeSesh で Kimi の履歴を検索・再生する

Kimi-Cli と Kimi-Code の全履歴をスキャンする：

```sh
npx codesesh --agent kimi,kimi-code --days 0
```

現在のリポジトリだけに絞る：

```sh
npx codesesh --agent kimi,kimi-code --days 0 --cwd .
```

`http://localhost:4521` では次の操作が可能です。

- **リポジトリ横断検索：** 本文、応答、ツール出力、変更ファイルパスをまとめて検索できます。
- **ツール実行と推論の時系列再生：** コマンド結果、失敗記録、推論ステップを順番に確認できます。
- **トークン数と推定コストの確認：** Kimi-Cli（サブエージェント分を含む）および Kimi-Code のトークン内訳とモデル単価による推定額を集計します。

## Kimi のセッションが見つからない場合

- **`KIMI_SHARE_DIR` と `KIMI_CODE_HOME` を確認する。** Kimi を実行したシェルと同じ環境変数を設定して CodeSesh を起動してください。
- **`--days 0` を付ける。** 既定では直近 7 日間のみ表示されます。
- **両方のエージェント名を含める。** Kimi-Cli と Kimi-Code を併用している場合は `--agent kimi,kimi-code` を指定するか `--agent` を省略してください。

他ツールの保存先は[保存先比較表](/ja/guides/session-history/)、集計機能は[使用量とコストガイド](/ja/guides/usage-and-costs/)を参照してください。
