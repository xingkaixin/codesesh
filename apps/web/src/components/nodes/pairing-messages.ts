import { t as translate } from "../../i18n/translate";

const messages = {
  "Replace Worker for {0}?": ["替换 {0} 的 Worker？", "{0} の Worker を置き換えますか？"],
  "Keep this source identity, history, bookmarks, and titles. The old Worker's credentials stop working when the replacement pairs successfully.":
    [
      "保留此来源身份、历史、收藏和标题。替代 Worker 配对成功后，旧 Worker 的凭据将失效。",
      "ソース ID、履歴、ブックマーク、タイトルを保持します。置き換え先のペアリング成功後、旧 Worker の認証情報は無効になります。",
    ],
  "The local source can only be replaced from this Hub's data directory. Other machines must be added as new Workers.":
    [
      "本机来源只能在此 Hub 的数据目录中替换。其他机器应添加为新 Worker。",
      "ローカルソースの置き換えには、この Hub のデータディレクトリが必要です。他のマシンは新しい Worker として追加してください。",
    ],
  "Run the pairing command only on the machine that should continue this source. A new token replaces any earlier replacement token for this node.":
    [
      "请只在应接续此来源的机器上执行配对命令。新令牌会替代该节点之前生成的替换令牌。",
      "このソースを引き継ぐマシンでのみペアリングコマンドを実行してください。新しいトークンは、このノードの以前の置き換えトークンを無効にします。",
    ],
  "Create replacement token": ["生成替换令牌", "置き換えトークンを発行"],
  "Remove {0}?": ["移除 {0}？", "{0} を削除しますか？"],
  "Remove this revoked node from Source nodes. It has no saved history on this Hub.": [
    "从来源节点中移除此已撤销节点。该节点在当前 Hub 上没有已保存的历史。",
    "取り消し済みのこのノードを接続ノードから削除します。この Hub に保存された履歴はありません。",
  ],
  "Confirm remove": ["确认移除", "削除を確定"],

  Connection: ["连接方式", "接続方法"],
  "Only changes Hub address and network setup": [
    "仅影响 Hub 地址与网络要求",
    "Hub アドレスとネットワーク要件のみ異なります",
  ],
  "This machine": ["本机", "このマシン"],
  "LAN / Private": ["局域网 / 私网", "LAN / 私網"],
  "Public HTTPS": ["公网 HTTPS", "公網 HTTPS"],
  "Same machine": ["同一台机器", "同じマシン"],
  "Same LAN / Tailscale network": [
    "同一局域网 / Tailscale 私网",
    "同じ LAN / Tailscale ネットワーク",
  ],
  "Worker host": ["Worker 机器", "Worker マシン"],
  "Hub host": ["Hub 机器", "Hub マシン"],
  "HTTP · Private IP": ["HTTP · 私网 IP", "HTTP · 私網 IP"],
  Internet: ["公网", "インターネット"],
  "Proxy / TLS": ["反代 / TLS", "プロキシ / TLS"],
  "Trusted cert": ["受信任证书", "信頼済み証明書"],
  "Same machine diagram: Worker connects to Hub via 127.0.0.1": [
    "本机连接示意：Worker 与 Hub 在同一台机器，通过 127.0.0.1 直连",
    "ローカル接続図: 同じマシン上で Worker が 127.0.0.1 経由で Hub に接続",
  ],
  "Private network diagram: Worker machine connects to Hub over LAN or Tailscale": [
    "局域网或 Tailscale 连接示意：Worker 机器经私网连接启用 --remote-access 的 Hub",
    "LAN / Tailscale 接続図: Worker マシンがプライベートネットワーク経由で Hub に接続",
  ],
  "Public HTTPS diagram: Worker connects to Hub through an HTTPS reverse proxy": [
    "公网 HTTPS 连接示意：Worker 经受信任证书的 HTTPS 反向代理连接 Hub",
    "パブリック HTTPS 接続図: Worker が信頼できる証明書の HTTPS プロキシ経由で Hub に接続",
  ],
  "Connects over loopback on this machine. No --remote-access or firewall rule needed.": [
    "回环直连本机，无需开启 --remote-access 或放行防火墙。",
    "ループバックで直接接続します。--remote-access やファイアウォール設定は不要です。",
  ],
  "Cross-machine sync over LAN or Tailscale. Hub needs --remote-access and an open port; HTTP stays on private or 100.64.0.0/10 addresses.":
    [
      "跨机同步（含 Tailscale）。Hub 需启用 --remote-access 并放行端口；HTTP 仅限私网或 100.64.0.0/10。",
      "LAN や Tailscale 経由の同期です。Hub に --remote-access とポート開放が必要で、HTTP はプライベートまたは 100.64.0.0/10 に限られます。",
    ],
  "Public connections require HTTPS with a trusted certificate (typically via a reverse proxy).": [
    "跨公网接入必须使用受信任证书的 HTTPS（通常经反向代理暴露 Hub）。",
    "パブリック接続には信頼できる証明書の HTTPS（通常はリバースプロキシ経由）が必要です。",
  ],
  "Hub address reachable from the Worker": [
    "Worker 可访问的 Hub 地址",
    "Worker から接続できる Hub アドレス",
  ],
  "Use local default": ["填入本机默认", "ローカル既定値を入力"],
  "Enter only scheme, host, and port (no path, query, or credentials).": [
    "仅填写协议、主机和端口，不要包含路径、查询参数或凭据。",
    "スキーム・ホスト・ポートのみを入力してください（パス・クエリ・認証情報は不可）。",
  ],
  "Public addresses require HTTPS. Worker rejects plain HTTP on public IPs.": [
    "公网地址仅支持 HTTPS，明文 HTTP 会被 Worker 拒绝。",
    "パブリックアドレスには HTTPS が必要です。Worker はパブリック IP への HTTP を拒否します。",
  ],
  "Run mode": ["运行方式", "実行方法"],
  "Background service": ["后台服务", "バックグラウンド"],
  "Keep collecting": ["持续采集", "収集を継続"],
  Foreground: ["前台运行", "フォアグラウンド"],
  "Try connection": ["验证连接", "接続を確認"],
  "Continues after closing the terminal. Manage it with codesesh worker status, stop, or restart. Autostart is not enabled.":
    [
      "关闭终端后继续运行。通过 codesesh worker status、stop 或 restart 管理，不启用自启动。",
      "ターミナルを閉じても実行を続けます。codesesh worker status、stop、restart で管理します。自動起動は有効になりません。",
    ],
  "Runs in this terminal. Press Ctrl+C to stop.": [
    "在当前终端前台运行，按 Ctrl+C 停止。",
    "このターミナルで実行します。Ctrl+C で停止します。",
  ],
  "Contains placeholder address. Fill in above or replace before running.": [
    "含占位地址，填写上方地址或执行前替换",
    "プレースホルダを含みます。上で入力するか実行前に置換してください",
  ],
  "Expires at {0}": ["{0} 过期", "{0} まで有効"],
  Expired: ["已过期", "期限切れ"],
  "Show full token": ["查看完整令牌", "トークンを表示"],
  "Hide token": ["隐藏令牌明文", "トークンを隠す"],
  "Refresh pairing token": ["刷新配对令牌", "トークンを更新"],
  Copy: ["复制", "コピー"],
  "Paste into the Worker prompt. Copy always uses the full token; refresh invalidates the previous one.":
    [
      "粘贴到 Worker 的输入提示中。复制始终为完整明文，刷新会作废当前令牌。",
      "Worker の入力プロンプトに貼り付けてください。コピーは常に全文で、更新すると以前のトークンは無効になります。",
    ],
  "Worker paired successfully": ["Worker 配对成功", "Worker のペアリングに成功しました"],
  "Source node: {0}": ["来源节点：{0}", "ソースノード: {0}"],
  "Check collection and upload progress in Source nodes.": [
    "可在来源节点中查看采集和上传进度。",
    "ソースノードで収集とアップロードの進捗を確認できます。",
  ],
  "Pairing token expired. Generate a new token to continue.": [
    "配对码已过期，重新生成后获得新的 10 分钟有效期。",
    "トークンの期限が切れました。再発行すると新たに 10 分間有効になります。",
  ],
  "Generate new token": ["重新生成", "再発行"],
  "Pairing status unavailable. Check the Worker terminal or retry.": [
    "配对状态暂不可用，请查看 Worker 终端或重试。",
    "ペアリング状態を確認できません。Worker のターミナルを確認するか再試行してください。",
  ],
  "Unable to create a new token. Try again.": [
    "无法生成新的配对码，请重试。",
    "新しいトークンを発行できません。再試行してください。",
  ],
} as const;

export function t(message: string, values: readonly (string | number)[] = []) {
  return translate(message, values, undefined, messages);
}
