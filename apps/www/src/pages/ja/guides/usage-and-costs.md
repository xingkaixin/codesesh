---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: usage-and-costs
---

CodeSesh は対応する 21 種のローカル AI コーディングエージェントからトークン数と費用を集計します。ターミナルの `codesesh usage` コマンドで即座に表を出力することも、ローカル Web ダッシュボードで傾向を確認することもできます。すべて読み取り専用で、エージェントが記録した実費とモデル単価による推定額を明確に分けて表示します。

## ターミナルからトークン使用量・コスト表を出力する

ブラウザーを開かずに日次・週次・月次またはセッション別の集計を見たい場合は、`codesesh usage` を実行します。

```sh
npx codesesh usage daily --breakdown
```

よく使う集計コマンド：

```sh
# 週次・月次の集計とモデル別内訳
codesesh usage weekly --breakdown
codesesh usage monthly --breakdown --timezone Asia/Tokyo

# 現在のリポジトリで消費が大きい直近セッションを表示
codesesh usage session --cwd . --limit 20

# スプレッドシートや予算集計スクリプト向けに JSON 出力
codesesh usage monthly --agent claudecode,codex --json
```

`codesesh usage` は Web UI と同じローカル SQLite インデックス・カスタム料金ルールを共有し、`--days`、`--from`、`--to`、`--agent`、`--cwd` の各フィルターが使えます。

## ローカル Web ダッシュボードで傾向を確認する

日別グラフ、アクティブ時間帯、プロジェクト別ランキング、高コスト会話への即時ドリルダウンを行うには Web UI を起動します。

```sh
npx codesesh --days 0
```

現在のリポジトリだけに絞る場合：

```sh
npx codesesh --cwd . --days 0
```

既定の起動範囲は直近 7 日間です。画面上で 7 日・14 日・30 日・90 日・全期間・任意期間を切り替えて即座に再集計でき、Hub 構成ではソース選択で個別マシンと全体アーカイブを比較できます。

## エージェント別のトークン・記録費用対応一覧

ローカル履歴に残る統計フィールドはツールごとに異なります。CodeSesh は元データをそのまま表示し、記録費用がない（または 0 の）場合だけモデル単価で推定します。

| Agent                                                                | トークン統計 | コスト区分 | 補足                                                               |
| -------------------------------------------------------------------- | ------------ | ---------- | ------------------------------------------------------------------ |
| [Claude Code](/ja/guides/claude-code-session-history/)               | 完全         | 推定       | 入力・出力・5m/1h キャッシュ書込・読取、サブエージェント合算に対応 |
| [Codex](/ja/guides/codex-session-history/)                           | 完全         | 推定       | rollout JSONL のトークン・推論を集計（フォーク履歴の重複計上なし） |
| [OpenCode](/ja/guides/opencode-session-history/)                     | 完全         | 記録済み ✓ | `opencode.db`（V1/V2）の記録済み費用とトークン合計を読み取り       |
| [Cursor](/ja/guides/cursor-session-history/)                         | 一部         | 推定       | モデル名とトークン数が記録されたセッションで推定可能               |
| [Gemini CLI](/ja/guides/gemini-cli-session-history/)                 | 完全         | 推定       | `~/.gemini/tmp/` 配下の入力・出力・推論・キャッシュトークンを集計  |
| [Pi](/ja/guides/pi-session-history/) / Pi Roam / oh-my-pi            | 完全         | 記録済み ✓ | ネイティブの記録費用とメッセージ単位のトークン数を保持             |
| Grok / MiniMax Code / Cherry Studio                                  | 完全         | 記録済み ✓ | 非ゼロの USD 費用を保持し、欠損・0 の場合はモデル単価で推定        |
| [Droid](/ja/guides/droid-session-history/)                           | 一部         | 推定       | セッション単位の合計をルートセッション最終活動日に計上             |
| [Kimi-Cli / Kimi-Code](/ja/guides/kimi-session-history/)             | 一部 / 完全  | 推定       | サブエージェント使用量を含み、一致したモデル単価で推定             |
| [Antigravity Desktop / CLI](/ja/guides/antigravity-session-history/) | 完全         | 推定       | SQLite のリクエスト別トークンとキャッシュを集計（記録費用なし）    |

## トークン区分と「記録費用 vs 推定額」の見方

入力・出力に加え、推論、キャッシュ読み取り、キャッシュ作成トークンが含まれる場合があります。提供元の集計ではキャッシュや推論が合計に内包されることもあるため、単純加算で請求画面と比べないようにしてください。

CodeSesh は**記録された費用**（ソース記録値）と**推定額**（トークン数×モデル単価）を分けて表示します。プロキシ・Bedrock・Vertex などの独自モデル名で未一致になった場合は、Web UI のカスタム料金ルールから公式モデルへマップするか手動単価を登録すれば元ファイルを変更せず再計算できます。

## 予想と違う数値を調べる手順

1. 期間、タイムゾーン（`--timezone`）、プロジェクト、Agent、ソースの条件が揃っているか確認します。
2. 初回のバックグラウンド索引やリモート Worker の送信が完了しているか確認します。
3. 消費が大きいセッションを開き、モデル名、サブエージェント比率、キャッシュ読取比率を確認します。
4. 記録費用と推定額を分けて確認し、料金未一致のモデルがないか点検します。
5. 実際の課金額はサービス提供元の請求書を正としてください。Claude Pro / Max などの定額プランでは API 換算の相対比較値となり、クレジット・割引・自動削除されたログとは一致しません。

## 集計から会話の振り返りへ進む

消費の大きい日・プロジェクト・モデルから該当会話を開いてツール実行を確認できます。Claude Code のキャッシュ計算や単価上書きの詳細は [Claude Code トークン使用量・コストガイド](/ja/guides/claude-code-token-cost/)を参照してください。複数端末の合算は [Hub と Worker によるマルチマシン同期](/ja/guides/multi-machine-sync/)、ログの確認は[バックグラウンド実行ガイド](/ja/guides/background-services/)を確認してください。
