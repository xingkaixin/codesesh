import { Show, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { AppConfig } from "@codesesh/contract";
import { useQuery, useQueryClient } from "../../lib/solid-query";
import { createPairingToken, fetchPairingStatus } from "../../lib/api";
import { playSound } from "../../lib/sound";
import { useNodeClock } from "../../hooks/useNodes";
import { t } from "./pairing-messages";
import { Eye, EyeOff, RefreshCw } from "../ui/icons";
import { SegmentedControl, type SegmentedOption } from "../ui/segmented-control";
import { INPUT_CLASS } from "../ui/dialog-styles";
import { WorkerPassportIllustration } from "../ui/tactile-icons";
import { nodeButton, nodePrimary } from "./NodeDialog";
import { CopyButton } from "./CopyButton";
import { PairingTopology } from "./PairingTopology";
import {
  analyzePairingAddress,
  buildPairingCommand,
  defaultLocalHubAddress,
  detectConnectionScope,
  formatMaskedToken,
  pairingInputPlaceholder,
  type ConnectionScope,
} from "./pairing-command";

type RunMode = "background" | "foreground";

export function NodePairing(props: {
  token: string;
  expires: number;
  replacementNodeId?: string;
}): JSX.Element {
  const client = useQueryClient();
  const configured = client.getQueryData<AppConfig>(["config"])?.publicHubUrl;
  const port = window.location.port || "4521";
  const localDefault = defaultLocalHubAddress(port);
  const initialAddress = configured ?? window.location.origin;
  const initialScope: ConnectionScope =
    detectConnectionScope(initialAddress) ??
    (initialAddress.startsWith("https:") ? "public" : "lan");

  const defaultAddressForScope = (target: ConnectionScope): string => {
    if (target === "local") return localDefault;
    if (target === "public") {
      return configured ?? (window.location.protocol === "https:" ? window.location.origin : "");
    }
    return initialScope === "lan" ? initialAddress : "";
  };

  const [scope, setScope] = createSignal<ConnectionScope>(initialScope);
  const [address, setAddress] = createSignal(initialAddress);
  const [customEdited, setCustomEdited] = createSignal(false);
  const [background, setBackground] = createSignal(true);
  const [pairing, setPairing] = createSignal(() => ({
    token: props.token,
    expires: props.expires,
  }));
  const [revealed, setRevealed] = createSignal(false);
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

  const analysis = createMemo(() => analyzePairingAddress(address(), scope(), port));
  const fullCommand = createMemo(() => buildPairingCommand(analysis().url, background()));
  const expired = createMemo(() => now() >= pairing().expires);
  const masked = createMemo(() => formatMaskedToken(pairing().token));
  const showLocalReset = createMemo(() => scope() === "local" && address().trim() !== localDefault);

  const scopeOptions = createMemo<readonly SegmentedOption<ConnectionScope>[]>(() => [
    { value: "local", label: t("This machine") },
    { value: "lan", label: t("LAN / Private") },
    { value: "public", label: t("Public HTTPS") },
  ]);

  const modeOptions = createMemo<readonly SegmentedOption<RunMode>[]>(() => [
    {
      value: "background",
      label: (
        <>
          <span>{t("Background service")}</span>
          <span class="text-[11px] font-normal text-[var(--console-muted)]">
            {t("Keep collecting")}
          </span>
        </>
      ),
    },
    {
      value: "foreground",
      label: (
        <>
          <span>{t("Foreground")}</span>
          <span class="text-[11px] font-normal text-[var(--console-muted)]">
            {t("Try connection")}
          </span>
        </>
      ),
    },
  ]);

  const handleScopeChange = (next: ConnectionScope) => {
    setScope(next);
    if (!customEdited()) {
      setAddress(defaultAddressForScope(next));
    }
  };

  const handleAddressInput = (value: string) => {
    setAddress(value);
    const trimmed = value.trim();
    const isPreset =
      trimmed.length === 0 ||
      trimmed === localDefault ||
      trimmed === defaultAddressForScope("lan") ||
      trimmed === defaultAddressForScope("public");
    setCustomEdited(!isPreset);
    const detected = detectConnectionScope(trimmed);
    if (detected && detected !== scope()) {
      setScope(detected);
    }
  };

  const renew = async () => {
    if (renewing()) return;
    setRenewing(true);
    setError(null);
    try {
      const previous = props.replacementNodeId ? undefined : pairing().token;
      const value = await createPairingToken(props.replacementNodeId, previous);
      setPairing({ token: value.token, expires: Date.now() + value.expiresInSeconds * 1000 });
      setRevealed(false);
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
        <div class="mt-5 space-y-[18px]">
          <div class="space-y-2">
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-medium text-[var(--console-text)]">{t("Connection")}</span>
              <span class="text-[11.5px] text-[var(--console-muted)]">
                {t("Only changes Hub address and network setup")}
              </span>
            </div>
            <SegmentedControl
              ariaLabel={t("Connection")}
              options={scopeOptions()}
              value={scope()}
              onChange={handleScopeChange}
              fullWidth
            />
            <PairingTopology scope={scope()} port={port} />
          </div>

          <div class="space-y-2">
            <div class="flex items-center justify-between gap-2">
              <label
                for="pairing-hub-address"
                class="text-xs font-medium text-[var(--console-text)]"
              >
                {t("Hub address reachable from the Worker")}
              </label>
              <Show when={showLocalReset()}>
                <button
                  type="button"
                  class="rounded px-1.5 py-0.5 text-[11.5px] font-medium text-[var(--brand-ink)] hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                  onClick={() => {
                    setAddress(localDefault);
                    setCustomEdited(false);
                  }}
                >
                  {t("Use local default")}
                </button>
              </Show>
            </div>
            <input
              id="pairing-hub-address"
              aria-label={t("Hub address reachable from the Worker")}
              value={address()}
              onInput={(event) => handleAddressInput(event.currentTarget.value)}
              placeholder={pairingInputPlaceholder(scope(), port)}
              spellcheck={false}
              autocomplete="off"
              class={`${INPUT_CLASS} console-mono ${analysis().warning ? "border-[var(--console-warning)]" : ""}`}
            />
            <Show when={analysis().warning}>
              {(warning) => (
                <p role="status" class="text-[11.5px] leading-4 text-[var(--console-warning)]">
                  {warning() === "public_http"
                    ? t("Public addresses require HTTPS. Worker rejects plain HTTP on public IPs.")
                    : t("Enter only scheme, host, and port (no path, query, or credentials).")}
                </p>
              )}
            </Show>
          </div>

          <div class="space-y-2">
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-medium text-[var(--console-text)]">{t("Run mode")}</span>
              <span class="console-mono text-[11.5px] text-[var(--console-muted)]">
                {background() ? "worker start" : "worker"}
              </span>
            </div>
            <SegmentedControl
              ariaLabel={t("Run mode")}
              options={modeOptions()}
              value={background() ? "background" : "foreground"}
              onChange={(next) => setBackground(next === "background")}
              fullWidth
            />
            <p class="text-[11.5px] leading-4 text-[var(--console-muted)]">
              {background()
                ? t(
                    "Continues after closing the terminal. Manage it with codesesh worker status, stop, or restart. Autostart is not enabled.",
                  )
                : t("Runs in this terminal. Press Ctrl+C to stop.")}
            </p>
            <div class="flex flex-col gap-3 rounded-[10px] border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3.5 py-3">
              <code class="console-mono block text-xs leading-relaxed break-words text-[var(--console-text)]">
                <span class="whitespace-nowrap">codesesh</span>{" "}
                <span class="whitespace-nowrap">{background() ? "worker start" : "worker"}</span>{" "}
                <span class="whitespace-nowrap">--hub</span>{" "}
                <span class="whitespace-nowrap">
                  "
                  <Show
                    when={analysis().kind === "valid"}
                    fallback={
                      <span class="inline-block rounded border border-dashed border-[var(--brand-line)] bg-[var(--brand-soft)] px-1.5 leading-snug font-medium text-[var(--brand-ink)]">
                        {analysis().url}
                      </span>
                    }
                  >
                    <span class="break-all">{analysis().url}</span>
                  </Show>
                  "
                </span>{" "}
                <span class="whitespace-nowrap">--pair-token-stdin</span>
              </code>
              <div class="flex items-center justify-between gap-2">
                <span
                  class={
                    analysis().kind === "valid"
                      ? "text-[11.5px] text-[var(--console-muted)]"
                      : "text-[11.5px] text-[var(--brand-ink)]"
                  }
                >
                  {analysis().kind === "valid"
                    ? ""
                    : t("Contains placeholder address. Fill in above or replace before running.")}
                </span>
                <CopyButton value={fullCommand()} label={t("Copy command")} />
              </div>
            </div>
          </div>

          <div class="space-y-2">
            <div class="flex items-center justify-between gap-2">
              <span class="text-xs font-medium text-[var(--console-text)]">
                {t("One-time pairing token")}
              </span>
              <span
                role="status"
                class={
                  expired()
                    ? "text-[11.5px] font-medium text-[var(--console-warning)] tabular-nums"
                    : "text-[11.5px] text-[var(--console-muted)] tabular-nums"
                }
              >
                {expired()
                  ? t("Expired")
                  : t("Expires at {0}", [new Date(pairing().expires).toLocaleTimeString()])}
              </span>
            </div>

            <div
              class={`flex min-h-11 justify-between gap-2.5 rounded-[10px] border py-1.5 pr-2 pl-3 transition-colors ${
                expired()
                  ? "items-center border-[var(--console-warning-border)] bg-[var(--console-warning-bg)]"
                  : revealed()
                    ? "items-start border-[var(--console-border)] bg-[var(--console-surface)] py-2.5"
                    : "items-center border-[var(--console-border)] bg-[var(--console-surface)]"
              }`}
            >
              <div
                data-testid="pairing-token-display"
                class={`console-mono min-w-0 flex-1 text-xs leading-relaxed ${
                  expired()
                    ? "flex items-center gap-1.5 overflow-hidden whitespace-nowrap text-[var(--console-muted)] line-through select-none"
                    : revealed()
                      ? "break-all text-[var(--console-text)] select-all"
                      : "flex items-center gap-1.5 overflow-hidden whitespace-nowrap text-[var(--console-text)] select-none"
                }`}
              >
                <Show
                  when={revealed() && !expired()}
                  fallback={
                    <>
                      <span>{masked().head}</span>
                      <Show when={masked().tail}>
                        <span
                          aria-hidden="true"
                          class="overflow-hidden text-[11px] tracking-[0.14em] text-[var(--console-muted)]"
                        >
                          ••••••••••••
                        </span>
                        <span>{masked().tail}</span>
                      </Show>
                    </>
                  }
                >
                  {pairing().token}
                </Show>
              </div>

              <div class="flex shrink-0 items-center gap-1">
                <Show
                  when={!expired()}
                  fallback={
                    <button
                      type="button"
                      class={nodePrimary}
                      disabled={renewing()}
                      onClick={() => {
                        void renew();
                      }}
                    >
                      <RefreshCw
                        aria-hidden="true"
                        class={`size-3.5 ${renewing() ? "animate-spin" : ""}`}
                      />
                      {t("Generate new token")}
                    </button>
                  }
                >
                  <button
                    type="button"
                    aria-label={revealed() ? t("Hide token") : t("Show full token")}
                    title={revealed() ? t("Hide token") : t("Show full token")}
                    aria-pressed={revealed() ? "true" : "false"}
                    class="motion-hover inline-flex size-8 items-center justify-center rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-muted)] hover:border-[var(--console-border-strong)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                    onClick={() => setRevealed((current) => !current)}
                  >
                    <Show when={revealed()} fallback={<Eye aria-hidden="true" class="size-4" />}>
                      <EyeOff aria-hidden="true" class="size-4" />
                    </Show>
                  </button>
                  <button
                    type="button"
                    aria-label={t("Refresh pairing token")}
                    title={t("Refresh pairing token")}
                    disabled={renewing()}
                    class="motion-hover inline-flex size-8 items-center justify-center rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-muted)] hover:border-[var(--console-border-strong)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
                    onClick={() => {
                      void renew();
                    }}
                  >
                    <RefreshCw
                      aria-hidden="true"
                      class={`size-4 ${renewing() ? "animate-spin" : ""}`}
                    />
                  </button>
                  <CopyButton value={pairing().token} label={t("Copy")} />
                </Show>
              </div>
            </div>

            <p class="text-[11.5px] leading-4 text-[var(--console-muted)]">
              {expired()
                ? t("Pairing token expired. Generate a new token to continue.")
                : t(
                    "Paste into the Worker prompt. Copy always uses the full token; refresh invalidates the previous one.",
                  )}
            </p>
          </div>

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
