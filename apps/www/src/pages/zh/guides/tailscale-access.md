---
layout: ../../../layouts/GuideLayout.astro
locale: zh
slug: tailscale-access
---

在 Tailscale 网络中，可以通过 MagicDNS 从其他设备访问 CodeSesh Hub。按需求选择显式多 `--host` 直连，或通过 `tailscale serve` 自动反代 HTTPS。

| 方案                   | 适用场景                                         | 已有本机 `127.0.0.1` / 局域网 Worker | 浏览器地址                                              |
| ---------------------- | ------------------------------------------------ | ------------------------------------ | ------------------------------------------------------- |
| 多 `--host` 直连       | 保留现有本机和局域网 Worker 不动，只开放指定地址 | 完全不受影响                         | `http://<节点>.<tailnet>.ts.net:4521/?access_token=...` |
| `tailscale serve` 反代 | 自动 HTTPS、无端口号、零局域网暴露               | 需统一改为 `https://` 地址           | `https://<节点>.<tailnet>.ts.net/?access_token=...`     |

## 方案一：多 `--host` 直连 MagicDNS

用逗号分隔显式列出希望 Hub 监听的 IP 或主机名。修改配置前先停止正在运行的 Hub：

```sh title="Hub 所在电脑"
codesesh hub stop
codesesh hub start \
  --host 127.0.0.1,192.168.1.20,my-mac.tailnet.ts.net \
  --remote-access \
  --port 4521
codesesh hub status
```

不需要局域网访问时，去掉局域网 IP（`192.168.1.20`），只保留 `127.0.0.1` 和 Tailscale IP 或 MagicDNS 即可。CodeSesh 会在启动时解析主机名，将本机可绑定的 IPv4/IPv6 解析结果绑定到同一端口，并在 `codesesh hub status` 中显示实际绑定的地址。

如果本机运行的是用户态 Tailscale（系统网卡上没有可绑定的 `100.x` IP），例如 **Surge 内置的 Tailscale 并开启了 `allow-peer-access = true`**（会将入站连接直接转发到 `127.0.0.1`），则不要把 Tailscale IP 或 MagicDNS 写进 `--host`（也避免命中代理的 Fake-IP），直接只绑回环并开启 `--remote-access` 即可：

```sh title="Hub 所在电脑（用户态 Tailscale 转发到 127.0.0.1）"
codesesh hub stop
codesesh hub start --host 127.0.0.1 --remote-access --port 4521
codesesh hub status
```

`--remote-access` 会放开回环 `Host` 头限制，使经由 `my-mac.tailnet.ts.net:4521` 转发到 `127.0.0.1` 的请求正常通过，同时不会把 Hub 暴露到局域网。如果所用用户态模式不向 `127.0.0.1` 转发入站端口，则改用方案二（`tailscale serve`）。

在其他 Tailscale 设备上打开 Web 时，复制 `codesesh hub status` 输出的 `Console` 链接，只把主机名换成 Hub 的 MagicDNS（短名或完整 `.ts.net` 域名）：

```text
http://my-mac.tailnet.ts.net:4521/?access_token=<token>
```

保持端口和 `access_token` 不变。地址虽为 `http://`，节点间流量仍经由 Tailscale WireGuard 隧道加密。

### 方案一下的 Worker

- Hub 本机的 Worker 继续使用 `http://127.0.0.1:4521`，无需改动。
- 局域网内的 Worker 继续使用 `http://<Hub 局域网 IP>:4521`，无需改动。
- 异地 Tailscale 机器上的 Worker 可以直接连 `http://my-mac.tailnet.ts.net:4521`（Worker 允许回环、局域网私网、Tailscale `100.64.0.0/10` 及 IPv6 ULA 使用 HTTP）。

如果在 `--host` 中填写了 MagicDNS 域名，启动 Hub 前需确保 Tailscale 已运行，否则启动时域名解析会失败。

## 方案二：使用 `tailscale serve` 自动反代 HTTPS

在 Tailscale 管理后台开启 **MagicDNS** 和 **HTTPS Certificates**，让 Hub 仅监听回环地址，由 `tailscale serve` 负责 TLS 终止：

```sh title="Hub 所在电脑"
codesesh hub stop
codesesh hub start \
  --port 4521 \
  --remote-access \
  --trust-proxy \
  --public-url https://my-mac.tailnet.ts.net
tailscale serve --bg http://127.0.0.1:4521
codesesh hub status
```

复制 `codesesh hub status` 输出的完整 `Console` 链接即可在其他 Tailscale 设备上访问。因为 Hub 只监听 `127.0.0.1`，不会暴露到当前局域网或公共 Wi-Fi。

### 方案二下的 Worker

`--trust-proxy` 要求所有 `/api/*` 请求（包含 Worker 同步接口）都必须经由 HTTPS 反代并携带 `X-Forwarded-Proto: https`。本机和远端 Worker 均需指向 `https://my-mac.tailnet.ts.net`。由于 `worker start` 会覆盖保存的后台配置，请保留原来的启动参数（如 `--agent`、`--name`）和来源环境变量，只替换 `--hub`：

```sh title="Hub 本机或远端 Worker 电脑"
codesesh worker stop
codesesh worker start --hub https://my-mac.tailnet.ts.net
# 如果原 Worker 限制了采集范围，重启时保留原参数：
# codesesh worker start --hub https://my-mac.tailnet.ts.net --agent claudecode,codex
```

已完成配对的 Worker 会用原凭据核验同一 Hub 并更新保存的地址，无需重新配对。

## 访问令牌与排查

- 开启 `--remote-access` 后默认启用浏览器访问令牌，每次重启 Hub 都会生成新令牌（通过 `codesesh hub status` 获取最新链接）。如果 Hub 只在私有 tailnet 内可访问，可同时传入 `--no-auth` 关闭令牌认证，保持无 token 的固定访问链接。
- 浏览器的 `access_token` 与 Worker 的配对令牌相互独立。
- 方案一无法连接时，检查 `codesesh hub status` 是否已列出 Tailscale IP，并确认防火墙允许 Tailscale 网卡的 TCP `4521` 入站。
- 不使用 Tailscale 的纯局域网场景见[局域网访问指南](/zh/guides/lan-access/)；多机采集配置见[多机同步指南](/zh/guides/multi-machine-sync/)。
