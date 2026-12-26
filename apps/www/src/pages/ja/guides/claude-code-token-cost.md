---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: claude-code-token-cost
---

Claude Code は `~/.claude/projects/<プロジェクトパス>/<session-id>.jsonl` の応答レコードごとにトークン数を記録しますが、実際の請求金額はローカルに保存しません。セッション内の `/cost` は現在の会話しか表示できないため、過去の履歴をプロジェクト・モデル・期間別に集計したい場合は `npx codesesh --agent claudecode --days 0` を実行します。CodeSesh がサブエージェントを含む JSONL を読み取り専用で解析し、モデル単価からローカルでコストを推定します。

## トークンの保存場所とリクエスト単位の重複排除

CodeSesh は `~/.claude/projects/`（`CLAUDE_CONFIG_DIR` 設定時はその配下）を読み取り専用でスキャンし、次の JSONL から `message.usage` を抽出します。

- **親セッション（`~/.claude/projects/<project>/<session-id>.jsonl`）：** 各アシスタント応答にモデル名とトークン内訳が記録されます。
- **サブエージェント・ワークフロー履歴（`<session>/subagents/*.jsonl`・`subagents/workflows/*/agent-*.jsonl`）：** 子タスクの消費量は別ファイルに記録されます。CodeSesh は親セッション配下に紐づけ、セッションツリーとプロジェクト合計へ合算します。

ストリーミング出力中は、同一 API リクエストに対して複数の JSONL 行が書き出されることがあります。CodeSesh は `requestId`（未設定時は `uuid`）単位で最新の使用量スナップショットだけを採用するため、途中のチャンクが二重計上されません。中断時の `<synthetic>` レコードやゼロトークン行も除外します。

## 4 つのトークン区分・キャッシュ単価・fast モードの扱い

Claude Code のログには主に次の 4 区分が記録されます。

- **入力（`input_tokens`）：** キャッシュ未ヒットの通常入力トークン。
- **出力（`output_tokens`）：** 応答本文、推論、ツール呼び出し引数の生成トークン。
- **キャッシュ読み取り（`cache_read_input_tokens`）：** Prompt Cache から再利用されたコンテキスト。長い会話では大半を占めますが、単価は通常入力より低く計算されます。
- **キャッシュ作成（`cache_creation_input_tokens`）：** Prompt Cache へ書き込まれたトークン。`ephemeral_5m_input_tokens` と `ephemeral_1h_input_tokens` が分かれている場合は、5 分キャッシュと 1 時間キャッシュそれぞれの単価で推定します。

さらに、ログに `usage.speed: "fast"` が記録されたリクエストでは、該当モデルの fast モード倍率を適用して推定額を計算します。

## プロジェクト・モデル・期間別にコストを集計する

ローカルの Claude Code 履歴を全期間スキャンしてダッシュボードを開きます。

```sh
npx codesesh --agent claudecode --days 0
```

現在のリポジトリだけに絞って集計する場合：

```sh
npx codesesh --agent claudecode --days 0 --cwd .
```

ローカル Web UI では次の確認ができます。

- **期間ごとの即時再集計：** 既定の直近 7 日間から 14 日、30 日、90 日、全期間、任意の日付範囲へ切り替え、SQLite インデックスから即座に再計算できます。
- **プロジェクトと親子階層での合算：** リポジトリごとのトークン数と推定額を比べ、親セッションを展開してメイン会話とサブエージェントのどちらが多く消費したかを確認できます。
- **モデル別の内訳確認：** Opus・Sonnet・Haiku などの比率を確認し、消費の大きいセッションからそのまま再生画面へ移動できます。

## プロキシや独自モデル名にカスタム料金ルールを設定する

Claude Code のローカルログには請求額が書かれないため、CodeSesh が表示する金額はすべて**推定コスト**です。トークン数とモデル料金データ（`~/.codesesh/models-dev-pricing.json` のキャッシュおよび同梱スナップショット）から計算します。

API プロキシ、AWS Bedrock、Google Vertex、独自エイリアスを経由していると、モデル名が公式一覧と一致せず料金未一致になることがあります。元ファイルは変更せず、CodeSesh Web UI の**カスタム料金ルール**で対応できます。

- **公式モデルへマップ（Remap）：** 独自 ID を既存の公式モデル（例：`claude-sonnet-4-5`）に紐づけ、基本単価・長文コンテキスト段階・倍率設定を引き継ぎます。
- **手動単価を設定（Manual）：** 100 万トークンあたりの入力・出力・キャッシュ読み取り・キャッシュ書き込み単価を直接入力すると、対象セッションが即座に再計算されます。

後日公式データに該当モデルが追加された場合は、画面の案内に従って公式料金へ戻せます。

## 請求書や Claude Pro / Max プランと差が出る理由

ローカル集計はプロジェクトやモデルごとの傾向把握に向いていますが、提供元の請求書の代わりにはなりません。

- **Claude Pro / Max サブスクリプション：** 定額料金と利用枠で管理されるため、CodeSesh の金額は API 換算の目安として相対比較に使います。
- **Anthropic API・クラウド請求：** クレジット、割引、Web 検索の追加課金、ローカル JSONL に残らない実行分は一致しません。
- **自動削除された履歴：** Claude Code は `~/.claude/settings.json` の `cleanupPeriodDays`（既定 30 日）を過ぎた JSONL を削除します。削除前に取り込まれていない会話は集計に含まれません。

コストの高い会話の具体的な操作履歴をたどるには [Claude Code セッション再生ガイド](/ja/guides/claude-code-session-replay/)、保存場所と `claude --resume` は [Claude Code 会話履歴ガイド](/ja/guides/claude-code-session-history/)、複数エージェント共通の考え方は[トークン使用量とコスト概要](/ja/guides/usage-and-costs/)を参照してください。
