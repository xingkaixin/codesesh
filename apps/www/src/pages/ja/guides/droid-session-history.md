---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: droid-session-history
---

Factory Droid はローカルのセッション履歴を `~/.factory/sessions/` 配下に JSONL 形式で保存します（`FACTORY_HOME_OVERRIDE` でホームディレクトリ `~` を上書き可能）。ターミナルから再開するには `droid --resume <session-id>`、複数リポジトリを横断検索・再生するには `npx codesesh --agent droid --days 0` を実行します。

## Factory Droid のセッション保存場所

- **セッション記録：** `~/.factory/sessions/`（最大 2 階層までの `*.jsonl` をスキャン）
- **カスタムモデル定義：** `~/.factory/settings.json`（`customModels` の対応を自動解決）
- **環境変数による上書き：** `FACTORY_HOME_OVERRIDE` を設定すると `$FACTORY_HOME_OVERRIDE/.factory/sessions/` を参照

## ターミナルから Droid セッションを再開する

セッション ID がある場合は CLI から直接再開できます：

```sh
droid --resume <session-id>
```

ID が分からないときは、まず CodeSesh でリポジトリ横断検索を行い、詳細画面から `droid --resume <session-id>` をコピーできます。

## CodeSesh で Droid の履歴を検索・再生する

ローカルの Droid 履歴をすべてスキャンする：

```sh
npx codesesh --agent droid --days 0
```

現在のリポジトリだけに絞る：

```sh
npx codesesh --agent droid --days 0 --cwd .
```

`http://localhost:4521` では次の操作が可能です。

- **本文・ツール出力の横断検索：** プロンプト、応答、実行コマンド、変更ファイルパスをまとめて検索できます。
- **サブエージェント階層表示：** 子セッションを親スレッド配下に整理して時系列で再生できます。
- **セッション単位のトークン集計：** Droid はセッション単位で使用量を記録するため、子エージェント分も含めてルートセッションの最終活動日に集計し、モデル名から推定コストを算出します。

## Droid のセッションが見つからない場合

- **`FACTORY_HOME_OVERRIDE` を確認する。** `sessions/` 直接ではなく `.factory/` を含む親ホームディレクトリを指す必要があります。
- **`--days 0` を付ける。** 既定では直近 7 日間のみ表示されます。
- **古い履歴の項目欠損に注意する。** モデル名や作業ディレクトリが記録されていない旧セッションは閲覧できますが、推定コストやプロジェクト分類は表示されません。

他ツールの保存先は[保存先比較表](/ja/guides/session-history/)、コスト集計は[使用量とコストガイド](/ja/guides/usage-and-costs/)を参照してください。
