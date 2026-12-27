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
  "This machine": ["本机", "このマシン"],
  "Local / private network (LAN, Tailscale)": [
    "局域网 / 私网（含 Tailscale）",
    "LAN / プライベートネットワーク（Tailscale 含む）",
  ],
  "Public network": ["公网", "パブリックネットワーク"],
  "Hub address reachable from the Worker": [
    "Worker 可访问的 Hub 地址",
    "Worker から接続できる Hub アドレス",
  ],
  "Loopback addresses work only on the Hub machine.": [
    "回环地址仅适用于 Hub 所在机器。",
    "ループバックアドレスは Hub と同じマシンでのみ利用できます。",
  ],
  "Use a LAN or Tailscale IP or hostname (with port). Worker verifies that resolved addresses stay on a private or Tailscale network.":
    [
      "使用局域网或 Tailscale 的 IP / 域名（含端口）。Worker 会校验解析结果仅落在私网或 Tailscale 地址段。",
      "LAN または Tailscale の IP・ホスト名（ポート含む）を入力してください。Worker は名前解決後のアドレスがプライベート範囲または Tailscale 範囲であることを検証します。",
    ],
  "Public connections require HTTPS with a trusted certificate.": [
    "公网连接需要 HTTPS 和受信任的证书。",
    "パブリック接続には信頼できる証明書を使った HTTPS が必要です。",
  ],
  "Hub must run with --remote-access and listen on a reachable address. Allow its port through the firewall.":
    [
      "Hub 需启用 --remote-access 并监听对应地址，同时允许该端口通过防火墙。",
      "Hub は --remote-access を指定して到達可能なアドレスで待受し、ファイアウォールでポートを許可してください。",
    ],
  "Run mode": ["运行方式", "実行方法"],
  "Foreground \u2014 try the connection": ["前台运行：验证连接", "フォアグラウンド：接続を確認"],
  "Background service \u2014 keep collecting": [
    "后台服务：持续采集",
    "バックグラウンド：収集を継続",
  ],
  "Continues after closing the terminal. Manage it with codesesh worker status, stop, or restart. Autostart is not enabled.":
    [
      "关闭终端后继续运行。通过 codesesh worker status、stop 或 restart 管理，不启用自启动。",
      "ターミナルを閉じても実行を続けます。codesesh worker status、stop、restart で管理します。自動起動は有効になりません。",
    ],
  "Runs in this terminal. Press Ctrl+C to stop.": [
    "在当前终端运行，按 Ctrl+C 停止。",
    "このターミナルで実行します。Ctrl+C で停止します。",
  ],
  "Enter a valid Hub origin for the selected connection type.": [
    "请输入符合所选连接方式的 Hub 地址，不包含路径或凭据。",
    "選択した接続方法に合う Hub アドレスを入力してください。パスや認証情報は含めないでください。",
  ],
  "Worker paired successfully": ["Worker 配对成功", "Worker のペアリングに成功しました"],
  "Source node: {0}": ["来源节点：{0}", "ソースノード: {0}"],
  "Check collection and upload progress in Source nodes.": [
    "可在来源节点中查看采集和上传进度。",
    "ソースノードで収集とアップロードの進捗を確認できます。",
  ],
  "Pairing token expired. Generate a new token below.": [
    "配对码已过期，可在下方重新生成。",
    "トークンの期限が切れました。下から再発行してください。",
  ],
  "Generate new token": ["重新生成配对码", "トークンを再発行"],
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
