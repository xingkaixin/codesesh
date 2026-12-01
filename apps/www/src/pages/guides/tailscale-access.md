---
layout: ../../layouts/GuideLayout.astro
locale: en
slug: tailscale-access
---

You can open a CodeSesh Hub from other machines on your Tailscale network using MagicDNS. Choose between binding explicit addresses directly on the Hub or terminating HTTPS with `tailscale serve`.

| Option                 | Best for                                                    | Existing `127.0.0.1` / LAN Workers  | Browser URL                                             |
| ---------------------- | ----------------------------------------------------------- | ----------------------------------- | ------------------------------------------------------- |
| Explicit `--host` list | Keep local and LAN Workers untouched while adding Tailscale | Unchanged                           | `http://<node>.<tailnet>.ts.net:4521/?access_token=...` |
| `tailscale serve`      | Automatic HTTPS, standard port 443, zero LAN exposure       | Point Workers to the `https://` URL | `https://<node>.<tailnet>.ts.net/?access_token=...`     |

## Option 1: Direct MagicDNS with explicit `--host`

Pass a comma-separated list of the exact addresses or hostnames you want the Hub to bind. Stop any running Hub before changing its settings:

```sh title="Hub computer"
codesesh hub stop
codesesh hub start \
  --host 127.0.0.1,192.168.1.20,my-mac.tailnet.ts.net \
  --remote-access \
  --port 4521
codesesh hub status
```

Omit the LAN IP (`192.168.1.20`) if you only want loopback plus Tailscale. CodeSesh resolves hostnames at startup, binds the resolved IPv4/IPv6 addresses available on the Hub machine on the same port, and prints the actual bound addresses in `codesesh hub status`.

If your machine runs Tailscale in userspace mode without a bindable OS interface IP—for example, Surge's built-in Tailscale with `allow-peer-access = true` forwarding inbound peer traffic to `127.0.0.1`—do not include the Tailscale IP or MagicDNS name in `--host` (nor a Fake-IP returned by a local proxy). Bind loopback with remote access enabled instead:

```sh title="Hub computer (userspace Tailscale forwarding to 127.0.0.1)"
codesesh hub stop
codesesh hub start --host 127.0.0.1 --remote-access --port 4521
codesesh hub status
```

`--remote-access` disables the loopback `Host` header restriction so requests arriving for `my-mac.tailnet.ts.net:4521` succeed without exposing the Hub to your LAN. If your userspace setup does not forward inbound ports to `127.0.0.1`, use Option 2 (`tailscale serve`) instead.

To open the web UI from another Tailscale device, copy the `Console` URL from `codesesh hub status` and replace only the host with your Hub's MagicDNS name (short name or full `.ts.net` name):

```text
http://my-mac.tailnet.ts.net:4521/?access_token=<token>
```

Keep the port and `access_token` unchanged. Traffic between Tailscale nodes is encrypted by WireGuard even though the URL uses `http://`.

### Workers with direct MagicDNS

- A local Worker on the Hub computer keeps using `http://127.0.0.1:4521`.
- LAN Workers keep using `http://<hub-lan-ip>:4521`.
- A remote Worker on another Tailscale machine can connect directly to `http://my-mac.tailnet.ts.net:4521` (Workers allow HTTP for loopback, RFC 1918 LAN ranges, Tailscale `100.64.0.0/10`, and IPv6 ULA).

If you put a MagicDNS name in `--host`, Tailscale must be running before the Hub starts so DNS resolution succeeds.

## Option 2: Automatic HTTPS with `tailscale serve`

Enable **MagicDNS** and **HTTPS Certificates** in your Tailscale admin console, then run the Hub on loopback behind `tailscale serve`:

```sh title="Hub computer"
codesesh hub stop
codesesh hub start \
  --port 4521 \
  --remote-access \
  --trust-proxy \
  --public-url https://my-mac.tailnet.ts.net
tailscale serve --bg http://127.0.0.1:4521
codesesh hub status
```

Open the `Console` URL printed by `codesesh hub status` from any device on your tailnet. Because the Hub stays bound to `127.0.0.1`, nothing is exposed on your local Wi-Fi or LAN.

### Workers with `tailscale serve`

`--trust-proxy` requires every `/api/*` request—including Worker sync calls—to arrive through the HTTPS proxy with `X-Forwarded-Proto: https`. Point both local and remote Workers to `https://my-mac.tailnet.ts.net`. Because `worker start` saves a new service configuration, keep any original startup flags (such as `--agent` or `--name`) and source environment variables, replacing only `--hub`:

```sh title="Hub or remote Worker computer"
codesesh worker stop
codesesh worker start --hub https://my-mac.tailnet.ts.net
# If this Worker originally restricted agents, pass those flags again:
# codesesh worker start --hub https://my-mac.tailnet.ts.net --agent claudecode,codex
```

An already-paired Worker verifies the Hub identity with its saved credentials and updates the stored Hub URL without re-pairing.

## Access token and troubleshooting

- `--remote-access` enables browser token authentication by default, and each Hub restart generates a new token (fetch the fresh link with `codesesh hub status`). If your Hub is only reachable inside your private tailnet, pass `--no-auth` alongside `--remote-access` to keep a clean, token-free URL.
- Browser `access_token` credentials are separate from Worker pairing tokens.
- If a remote Tailscale device cannot connect with Option 1, verify `codesesh hub status` lists the Tailscale IP and check that the Hub firewall allows TCP `4521` on the Tailscale interface.
- For LAN-only setups without Tailscale, see the [LAN access guide](/guides/lan-access/). For pairing Workers across machines, continue with [multi-machine sync](/guides/multi-machine-sync/).
