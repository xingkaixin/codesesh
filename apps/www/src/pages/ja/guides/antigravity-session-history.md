---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: antigravity-session-history
---

Antigravity はローカルの会話を個別の SQLite データベースとして `~/.gemini/antigravity/conversations/*.db`（Desktop）、`~/.gemini/antigravity-cli/conversations/*.db`（CLI）、および `~/.t3/userdata/providers/antigravity/` 配下（T3 Code ACP）に保存します。`npx codesesh --agent antigravity,antigravity-cli --days 0` を実行すると、本文・推論・ツール出力・サブエージェント・推定トークンコストをローカルで横断検索できます。

## Antigravity 会話データベースの保存場所

CodeSesh は共通の読み取り専用 SQLite パーサーを使いつつ、Desktop と CLI を別のエージェントとして整理します。

- **Antigravity Desktop（`antigravity`）：** `~/.gemini/antigravity/conversations/*.db`（`ANTIGRAVITY_CONVERSATIONS_DIR` で上書き可）
- **Antigravity CLI（`antigravity-cli`）：** `~/.gemini/antigravity-cli/conversations/*.db`（`AGY_CONVERSATIONS_DIR` で上書き可）
- **T3 Code ACP プロファイル（`antigravity-cli`）：** `<T3 home>/userdata/providers/antigravity/<instance>/antigravity-acp/conversations/*.db`（`T3CODE_HOME` の既定は `~/.t3`）

対応しているのはローカルの SQLite 形式のみです。旧 `.pb` 履歴ファイルは取り込まれず、Antigravity Desktop のクラウド実行セッションもローカルの `.db` に保存されないため対象外です。

## CodeSesh で Antigravity の履歴を検索・再生する

SQLite 内に Protobuf 形式で保存されているため、`grep` では過去のプロンプトやエラー出力を検索できません。CodeSesh は各 `.db` を読み取り専用トランザクションで開き、ローカル SQLite に索引化します。

Desktop と CLI / T3 ACP の全履歴をスキャンする：

```sh
npx codesesh --agent antigravity,antigravity-cli --days 0
```

現在のリポジトリだけに絞る：

```sh
npx codesesh --agent antigravity,antigravity-cli --days 0 --cwd .
```

`http://localhost:4521` では次の操作が可能です。

- **本文・ツール出力・変更ファイルの検索：** ワークスペース横断でエラーや編集対象ファイルを逆引きできます。
- **サブエージェントとツール結果の再生：** `invoke_subagent` や swarm の子セッション、確定した出力や明示的エラーを時系列で確認できます。
- **トークン数と推定コストの確認：** リクエスト単位の入力・出力・推論・キャッシュトークンとモデル単価による推定額を確認できます。

Antigravity は一部対応であり、CLI の再開コマンド生成には対応していません。

## 会話が見つからない場合の確認手順

- **`AGY_CONVERSATIONS_DIR` を確認する。** この環境変数を設定すると指定ディレクトリのみが対象になり、T3 Code ACP プロファイルの自動検出が無効になります。
- **`--days 0` を付ける。** 既定では直近 7 日間のみ表示されます。
- **ファイル形式を確認する。** `.db` ファイルのみ対応しており、旧 `.pb` ファイルは読み込まれません。
- **クラウド実行のセッションでないか確認する。** Antigravity Desktop でクラウド上に作成したセッションはリモートから取得してメモリ上で表示され、`~/.gemini/antigravity/conversations/*.db` に書き出されないため、ローカルスキャンでは取り込めません。

他ツールの保存先は[保存先比較表](/ja/guides/session-history/)、コスト集計は[使用量とコストガイド](/ja/guides/usage-and-costs/)を参照してください。
