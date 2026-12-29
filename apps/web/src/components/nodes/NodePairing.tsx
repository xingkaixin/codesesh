import { Show, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { AppConfig } from "@codesesh/contract";
import { useQuery, useQueryClient } from "../../lib/solid-query";
import { createPairingToken, fetchPairingStatus } from "../../lib/api";
import { playSound } from "../../lib/sound";
import { useNodeClock } from "../../hooks/useNodes";
import { t } from "./pairing-messages";
import { NativeSelect } from "../ui/native-select";
import { WorkerPassportIllustration } from "../ui/tactile-icons";
import { nodeButton } from "./NodeDialog";
import { CopyButton } from "./CopyButton";
import { pairingCommand, type ConnectionScope } from "./pairing-command";

export function NodePairing(props: {
  token: string;
  expires: number;
  replacementNodeId?: string;
}): JSX.Element {
  const client = useQueryClient();
  const configured = client.getQueryData<AppConfig>(["config"])?.publicHubUrl;
  const initialAddress = configured ?? window.location.origin;
  const initialScope: ConnectionScope = pairingCommand(initialAddress, "local", false)
    ? "local"
    : initialAddress.startsWith("https:")
      ? "public"
      : "lan";
  const [scope, setScope] = createSignal<ConnectionScope>(initialScope);
  const [address, setAddress] = createSignal(initialAddress);
  const [background, setBackground] = createSignal(false);
  const [pairing, setPairing] = createSignal(() => ({
    token: props.token,
    expires: props.expires,
  }));
  const [renewing, setRenewing] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const now = useNodeClock();

  const status = useQuery(() => {
    const activeToken = pairing().token;
    return {
      queryKey: ["pairing-status", activeToken],
      queryFn: async () => {
        const result = await fetchPairingStatus(activeToken);
        if (result.nodeId) void client.invalidateQueries({ queryKey: ["source-nodes"] });
        return result;
      },
      refetchInterval: (query) => (query.state.data?.nodeId ? false : 5000),
      retry: false,
    };
  });

  let pairedNotified = false;
  createEffect(
    () => status.data?.nodeId,
    (nodeId) => {
      if (nodeId && !pairedNotified) {
        pairedNotified = true;
        playSound("action.success");
      }
    },
  );

  const command = createMemo(() => pairingCommand(address(), scope(), background()));
  const expired = createMemo(() => now() >= pairing().expires);

  const renew = async () => {
    setRenewing(true);
    setError(null);
    try {
      const value = await createPairingToken(props.replacementNodeId);
      setPairing({ token: value.token, expires: Date.now() + value.expiresInSeconds * 1000 });
    } catch {
      playSound("feedback.error");
      setError(t("Unable to create a new token. Try again."));
    } finally {
      setRenewing(false);
    }
  };

  return (
    <Show
      when={status.data?.nodeId}
      fallback={
        <div class="mt-6 space-y-5">
          <label class="block space-y-2 text-sm">
            <span class="block">{t("Connection")}</span>
            <NativeSelect
              aria-label={t("Connection")}
              value={scope()}
              onChange={(event) => {
                const value = event.currentTarget.value;
                const next: ConnectionScope =
                  value === "local" || value === "public" ? value : "lan";
                setScope(next);
                setAddress(
                  next === "local"
                    ? `http://127.0.0.1:${window.location.port || "4521"}`
                    : next === "public"
                      ? (configured ??
                        (window.location.protocol === "https:" ? window.location.origin : ""))
                      : initialScope === "lan"
                        ? initialAddress
                        : "",
                );
              }}
            >
              <option value="local">{t("This machine")}</option>
              <option value="lan">{t("Local / private network (LAN, Tailscale)")}</option>
              <option value="public">{t("Public network")}</option>
            </NativeSelect>
          </label>
          <label class="block space-y-2 text-sm">
            <span class="block">{t("Hub address reachable from the Worker")}</span>
            <input
              aria-label={t("Hub address reachable from the Worker")}
              value={address()}
              onInput={(event) => setAddress(event.currentTarget.value)}
              placeholder={
                scope() === "lan" ? "http://192.168.1.10:4521" : "https://history.example.com"
              }
              spellcheck={false}
              class="w-full rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2 text-sm"
            />
            <span class="block min-h-12 text-xs leading-4 text-[var(--console-muted)]">
              {scope() === "local"
                ? t("Loopback addresses work only on the Hub machine.")
                : scope() === "lan"
                  ? `${t(
                      "Use a LAN or Tailscale IP or hostname (with port). Worker verifies that resolved addresses stay on a private or Tailscale network.",
                    )} ${t(
                      "Hub must run with --remote-access and listen on a reachable address. Allow its port through the firewall.",
                    )}`
                  : t("Public connections require HTTPS with a trusted certificate.")}
            </span>
          </label>
          <label class="block space-y-2 text-sm">
            <span class="block">{t("Run mode")}</span>
            <NativeSelect
              aria-label={t("Run mode")}
              value={background() ? "background" : "foreground"}
              onChange={(event) => setBackground(event.currentTarget.value === "background")}
            >
              <option value="foreground">{t("Foreground — try the connection")}</option>
              <option value="background">{t("Background service — keep collecting")}</option>
            </NativeSelect>
            <span class="block min-h-8 text-xs leading-4 text-[var(--console-muted)]">
              {background()
                ? t(
                    "Continues after closing the terminal. Manage it with codesesh worker status, stop, or restart. Autostart is not enabled.",
                  )
                : t("Runs in this terminal. Press Ctrl+C to stop.")}
            </span>
          </label>
          <div class="flex min-h-[96px] flex-col justify-between space-y-3 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-4">
            <Show
              when={command()}
              fallback={
                <p role="status" class="text-sm text-[var(--console-warning)]">
                  {t("Enter a valid Hub origin for the selected connection type.")}
                </p>
              }
            >
              {(resolvedCommand) => (
                <>
                  <code class="block break-all text-xs">{resolvedCommand()}</code>
                  <CopyButton value={resolvedCommand()} label={t("Copy command")} />
                </>
              )}
            </Show>
          </div>
          <label class="block space-y-2 text-sm">
            <span class="block">{t("One-time pairing token")}</span>
            <textarea
              readonly
              value={pairing().token}
              class="console-mono w-full resize-none rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] p-3 text-xs"
            />
          </label>
          <CopyButton value={pairing().token} label={t("Copy token")} disabled={expired()} />
          <p role="status" class="text-xs text-[var(--console-muted)]">
            {expired()
              ? t("Pairing token expired. Generate a new token below.")
              : t("Expires at {0}. Paste it into the Worker prompt.", [
                  new Date(pairing().expires).toLocaleTimeString(),
                ])}
          </p>
          <Show when={expired()}>
            <button
              type="button"
              class={nodeButton}
              disabled={renewing()}
              onClick={() => {
                void renew();
              }}
            >
              {t("Generate new token")}
            </button>
          </Show>
          <Show when={status.isError}>
            <p role="status" class="text-xs text-[var(--console-warning)]">
              {t("Pairing status unavailable. Check the Worker terminal or retry.")}{" "}
              <button
                type="button"
                class={nodeButton}
                onClick={() => {
                  void status.refetch();
                }}
              >
                {t("Retry")}
              </button>
            </p>
          </Show>
          <Show when={error()}>
            {(message) => (
              <p role="alert" class="text-sm text-[var(--console-error)]">
                {message()}
              </p>
            )}
          </Show>
        </div>
      }
    >
      {(nodeId) => (
        <div class="mt-6 flex flex-col items-center space-y-2.5 text-center" role="status">
          <WorkerPassportIllustration autoPlay />
          <p class="text-sm font-medium text-[var(--console-success)]">
            {t("Worker paired successfully")}
          </p>
          <p class="console-mono break-all text-xs text-[var(--console-muted)]">
            {t("Source node: {0}", [nodeId()])}
          </p>
          <p class="text-sm">{t("Check collection and upload progress in Source nodes.")}</p>
        </div>
      )}
    </Show>
  );
}
