import { Match, Switch } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "./pairing-messages";
import type { ConnectionScope } from "./pairing-command";

export function PairingTopology(props: { scope: ConnectionScope; port: string }): JSX.Element {
  return (
    <div class="overflow-hidden rounded-[10px] border border-[var(--console-border)] bg-[var(--console-surface-muted)]">
      <div class="px-3 pt-2.5 pb-2">
        <Switch>
          <Match when={props.scope === "local"}>
            <svg
              class="block h-auto w-full"
              viewBox="0 0 404 68"
              role="img"
              aria-label={t("Same machine diagram: Worker connects to Hub via 127.0.0.1")}
            >
              <rect
                x="8"
                y="6"
                width="388"
                height="56"
                rx="10"
                fill="var(--console-bg)"
                stroke="var(--console-border-strong)"
                stroke-width="1.2"
                stroke-dasharray="4 3"
              />
              <text
                x="20"
                y="21"
                font-size="10"
                font-weight="500"
                fill="var(--console-muted)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                {t("Same machine")}
              </text>
              <rect
                x="26"
                y="28"
                width="104"
                height="26"
                rx="7"
                fill="var(--console-surface)"
                stroke="var(--console-border)"
                stroke-width="1.2"
              />
              <circle cx="40" cy="41" r="3.5" fill="var(--console-success)" />
              <text
                x="50"
                y="45"
                font-size="11.5"
                font-weight="500"
                fill="var(--console-text)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                Worker
              </text>
              <line x1="138" y1="41" x2="254" y2="41" stroke="var(--brand)" stroke-width="1.5" />
              <path
                d="M250 37 L256 41 L250 45"
                fill="none"
                stroke="var(--brand)"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <rect x="157" y="29" width="78" height="16" rx="4" fill="var(--console-bg)" />
              <text
                x="196"
                y="40.5"
                text-anchor="middle"
                font-size="10.5"
                font-weight="500"
                fill="var(--brand-ink)"
                style={{ "font-family": "var(--font-mono)" }}
              >
                127.0.0.1
              </text>
              <rect
                x="262"
                y="28"
                width="116"
                height="26"
                rx="7"
                fill="var(--brand-soft)"
                stroke="var(--brand-line)"
                stroke-width="1.2"
              />
              <text
                x="320"
                y="45"
                text-anchor="middle"
                font-size="11.5"
                font-weight="600"
                fill="var(--brand-ink)"
                style={{ "font-family": "var(--font-mono)" }}
              >
                {`Hub :${props.port}`}
              </text>
            </svg>
          </Match>

          <Match when={props.scope === "lan"}>
            <svg
              class="block h-auto w-full"
              viewBox="0 0 404 68"
              role="img"
              aria-label={t(
                "Private network diagram: Worker machine connects to Hub over LAN or Tailscale",
              )}
            >
              <rect
                x="4"
                y="5"
                width="396"
                height="58"
                rx="10"
                fill="var(--console-bg)"
                stroke="var(--console-border-strong)"
                stroke-width="1.2"
                stroke-dasharray="4 3"
              />
              <text
                x="16"
                y="19"
                font-size="10"
                font-weight="500"
                fill="var(--console-muted)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                {t("Same LAN / Tailscale network")}
              </text>
              <rect
                x="16"
                y="26"
                width="104"
                height="30"
                rx="7"
                fill="var(--console-surface)"
                stroke="var(--console-border)"
                stroke-width="1.2"
              />
              <circle cx="29" cy="41" r="3.5" fill="var(--console-success)" />
              <text
                x="39"
                y="45"
                font-size="11"
                font-weight="500"
                fill="var(--console-text)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                {t("Worker host")}
              </text>
              <line x1="126" y1="44" x2="242" y2="44" stroke="var(--brand)" stroke-width="1.5" />
              <path
                d="M238 40 L244 44 L238 48"
                fill="none"
                stroke="var(--brand)"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <text
                x="184"
                y="36"
                text-anchor="middle"
                font-size="10"
                font-weight="500"
                fill="var(--brand-ink)"
                style={{ "font-family": "var(--font-mono)" }}
              >
                {t("HTTP · Private IP")}
              </text>
              <rect
                x="250"
                y="26"
                width="138"
                height="30"
                rx="7"
                fill="var(--brand-soft)"
                stroke="var(--brand-line)"
                stroke-width="1.2"
              />
              <text
                x="319"
                y="39"
                text-anchor="middle"
                font-size="11"
                font-weight="600"
                fill="var(--brand-ink)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                {t("Hub host")}
              </text>
              <text
                x="319"
                y="51"
                text-anchor="middle"
                font-size="9.5"
                fill="var(--brand-ink)"
                opacity="0.85"
                style={{ "font-family": "var(--font-mono)" }}
              >
                --remote-access
              </text>
            </svg>
          </Match>

          <Match when={props.scope === "public"}>
            <svg
              class="block h-auto w-full"
              viewBox="0 0 404 68"
              role="img"
              aria-label={t(
                "Public HTTPS diagram: Worker connects to Hub through an HTTPS reverse proxy",
              )}
            >
              <rect
                x="8"
                y="20"
                width="96"
                height="32"
                rx="7"
                fill="var(--console-surface)"
                stroke="var(--console-border)"
                stroke-width="1.2"
              />
              <circle cx="21" cy="36" r="3.5" fill="var(--console-success)" />
              <text
                x="31"
                y="40"
                font-size="11"
                font-weight="500"
                fill="var(--console-text)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                Worker
              </text>
              <line x1="110" y1="36" x2="180" y2="36" stroke="var(--brand)" stroke-width="1.5" />
              <path
                d="M176 32 L182 36 L176 40"
                fill="none"
                stroke="var(--brand)"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <text
                x="145"
                y="28"
                text-anchor="middle"
                font-size="10"
                font-weight="500"
                fill="var(--brand-ink)"
                style={{ "font-family": "var(--font-mono)" }}
              >
                HTTPS
              </text>
              <text
                x="145"
                y="51"
                text-anchor="middle"
                font-size="9.5"
                fill="var(--console-muted)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                {t("Internet")}
              </text>
              <rect
                x="188"
                y="20"
                width="96"
                height="32"
                rx="7"
                fill="var(--console-success-bg)"
                stroke="var(--console-success-border)"
                stroke-width="1.2"
              />
              <text
                x="236"
                y="34"
                text-anchor="middle"
                font-size="10.5"
                font-weight="600"
                fill="var(--console-success)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                {t("Proxy / TLS")}
              </text>
              <text
                x="236"
                y="46"
                text-anchor="middle"
                font-size="9.5"
                fill="var(--console-success)"
                opacity="0.85"
                style={{ "font-family": "var(--font-sans)" }}
              >
                {t("Trusted cert")}
              </text>
              <line
                x1="290"
                y1="36"
                x2="314"
                y2="36"
                stroke="var(--console-border-strong)"
                stroke-width="1.4"
              />
              <path
                d="M310 32.5 L315 36 L310 39.5"
                fill="none"
                stroke="var(--console-border-strong)"
                stroke-width="1.4"
                stroke-linecap="round"
                stroke-linejoin="round"
              />
              <rect
                x="320"
                y="20"
                width="76"
                height="32"
                rx="7"
                fill="var(--brand-soft)"
                stroke="var(--brand-line)"
                stroke-width="1.2"
              />
              <text
                x="358"
                y="40"
                text-anchor="middle"
                font-size="11.5"
                font-weight="600"
                fill="var(--brand-ink)"
                style={{ "font-family": "var(--font-sans)" }}
              >
                Hub
              </text>
            </svg>
          </Match>
        </Switch>
      </div>
      <div class="border-t border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2 text-[11.5px] leading-4 text-[var(--console-text-secondary)]">
        <Switch>
          <Match when={props.scope === "local"}>
            {t(
              "Connects over loopback on this machine. No --remote-access or firewall rule needed.",
            )}
          </Match>
          <Match when={props.scope === "lan"}>
            {t(
              "Cross-machine sync over LAN or Tailscale. Hub needs --remote-access and an open port; HTTP stays on private or 100.64.0.0/10 addresses.",
            )}
          </Match>
          <Match when={props.scope === "public"}>
            {t(
              "Public connections require HTTPS with a trusted certificate (typically via a reverse proxy).",
            )}
          </Match>
        </Switch>
      </div>
    </div>
  );
}
