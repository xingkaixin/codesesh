---
layout: ../../../layouts/GuideLayout.astro
locale: ja
slug: tailscale-access
---

Tailscale の MagicDNS を使って、別端末から CodeSesh Hub にアクセスできます。Hub に複数のアドレスを直接指定する方法と、`tailscale serve` で HTTPS リバースプロキシを構成する方法の 2 つから選べます。

| 方式                     | 向いている用途                                       | 既存の `127.0.0.1` / LAN Worker | ブラウザー URL                                          |
| ------------------------ | ---------------------------------------------------- | ------------------------------- | ------------------------------------------------------- |
| 複数 `--host` の直接待受 | 本機や LAN の既存 Worker を変えずに Tailscale を追加 | 変更不要                        | `http://<node>.<tailnet>.ts.net:4521/?access_token=...` |
| `tailscale serve`        | 自動 HTTPS、443 ポート、LAN へ非公開                 | `https://` URL へ変更           | `https://<node>.<tailnet>.ts.net/?access_token=...`     |

## 方式 1: 複数の `--host` で MagicDNS を直接待ち受ける

待受する IP やホスト名をカンマ区切りで明示します。設定を変更する前に、起動中の Hub を停止します。

```sh title="Hub のパソコン"
codesesh hub stop
codesesh hub start \
  --host 127.0.0.1,192.168.1.20,my-mac.tailnet.ts.net \
  --remote-access \
  --port 4521
codesesh hub status
```

LAN からの接続が不要なら LAN IP（`192.168.1.20`）を省き、`127.0.0.1` と Tailscale IP または MagicDNS だけを指定します。CodeSesh は起動時にホスト名を解決し、Hub 本機でバインド可能な IPv4/IPv6 アドレスを同じポートで待ち受け、実際にバインドされたアドレスを `codesesh hub status` に表示します。

OS のネットワークインターフェイスに `100.x` IP が付かないユーザー空間の Tailscale（たとえば `allow-peer-access = true` を有効にして着信を `127.0.0.1` に転送する Surge 内蔵の Tailscale など）を使う場合は、`--host` に Tailscale IP や MagicDNS 名を入れず（プロキシの Fake-IP 解決も避けられます）、ループバックだけで `--remote-access` を有効にして起動します。

```sh title="Hub のパソコン（127.0.0.1 へ転送するユーザー空間 Tailscale）"
codesesh hub stop
codesesh hub start --host 127.0.0.1 --remote-access --port 4521
codesesh hub status
```

`--remote-access` によりループバックの `Host` ヘッダー制限が解除されるため、LAN へ公開せずに `my-mac.tailnet.ts.net:4521` 経由の接続を受け付けられます。着信を `127.0.0.1` へ転送しないユーザー空間環境では方式 2（`tailscale serve`）を使ってください。

別の Tailscale 端末では、`codesesh hub status` の `Console` URL をコピーし、ホスト部分だけを MagicDNS 名（短縮名または `.ts.net` の完全名）に置き換えて開きます。

```text
http://my-mac.tailnet.ts.net:4521/?access_token=<token>
```

ポートと `access_token` は変更しないでください。URL は `http://` ですが、Tailscale 端末間の通信は WireGuard で暗号化されます。

### 方式 1 での Worker

- Hub 本機の Worker はそのまま `http://127.0.0.1:4521` を使えます。
- LAN 上の Worker はそのまま `http://<Hub の LAN IP>:4521` を使えます。
- 別の Tailscale 端末の Worker も `http://my-mac.tailnet.ts.net:4521` へ直接接続できます（Worker はループバック、RFC 1918 の LAN 範囲、Tailscale の `100.64.0.0/10`、IPv6 ULA での HTTP を許可します）。

`--host` に MagicDNS 名を指定する場合、名前解決ができるよう Hub より先に Tailscale を起動しておく必要があります。

## 方式 2: `tailscale serve` で自動 HTTPS を使う

Tailscale の管理画面で **MagicDNS** と **HTTPS Certificates** を有効にし、Hub はループバックのみで待ち受けて `tailscale serve` に TLS 終端を任せます。

```sh title="Hub のパソコン"
codesesh hub stop
codesesh hub start \
  --port 4521 \
  --remote-access \
  --trust-proxy \
  --public-url https://my-mac.tailnet.ts.net
tailscale serve --bg http://127.0.0.1:4521
codesesh hub status
```

`codesesh hub status` に表示された `Console` URL を別端末で開きます。Hub 本体は `127.0.0.1` でのみ待ち受けるため、LAN や公共 Wi-Fi には一切公開されません。

### 方式 2 での Worker

`--trust-proxy` は Worker の同期 API を含むすべての `/api/*` リクエストに `X-Forwarded-Proto: https` を要求します。本機とリモート両方の Worker を `https://my-mac.tailnet.ts.net` に向けます。`worker start` は保存済みのバックグラウンド設定を置き換えるため、`--agent` や `--name` などの元の起動オプションとソース用環境変数はそのまま残し、`--hub` だけ差し替えてください。

```sh title="Hub 本機またはリモート Worker のパソコン"
codesesh worker stop
codesesh worker start --hub https://my-mac.tailnet.ts.net
# 収集対象を絞っていた Worker は元のオプションも付けて起動します:
# codesesh worker start --hub https://my-mac.tailnet.ts.net --agent claudecode,codex
```

ペアリング済みの Worker は保存済みの認証情報で同じ Hub を検証し、再ペアリングなしで接続先を更新します。

## トークンと確認ポイント

- `--remote-access` を有効にすると既定でブラウザー用トークン認証が有効になり、Hub を再起動するたびにトークンが変わります（最新のリンクは `codesesh hub status` で確認）。Hub がプライベートな tailnet 内からのみ到達できる場合は、`--remote-access` と併用して `--no-auth` を指定するとトークンなしの固定 URL で開けます。
- ブラウザー用の `access_token` と Worker のペアリングトークンは別物です。
- 方式 1 で接続できない場合は、`codesesh hub status` に Tailscale IP が含まれているかと、Tailscale インターフェイスで TCP `4521` が許可されているかを確認します。
- Tailscale を使わない LAN 環境は[LAN アクセスガイド](/ja/guides/lan-access/)、複数端末の収集設定は[複数端末の同期ガイド](/ja/guides/multi-machine-sync/)を参照してください。
