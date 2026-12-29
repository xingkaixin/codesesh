import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SessionDetail } from "@codesesh/contract";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import { formatMessageDateTime, formatMessageIsoTime } from "../lib/format";
import { playSound } from "../lib/sound";
import { createReceiptPayload, receiptHeight } from "./receipt-data";
import {
  createInteractiveReceiptSimulation,
  type InteractiveReceiptSimulation,
} from "./interactive-receipt-simulation";
import { BusyButtonLabel } from "./ui/stable-button-label";
import { ScrollArea } from "./ui/scroll-area";

interface InteractiveReceiptProps {
  session: SessionDetail;
  minWidthQuery?: string;
}

export function InteractiveReceipt(props: InteractiveReceiptProps): JSX.Element {
  const locale = useLocale();
  const [ready, setReady] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [exportError, setExportError] = createSignal(false);

  let canvasEl: HTMLCanvasElement | undefined;
  let anchorEl: HTMLDivElement | undefined;
  let hitSurfaceEl: HTMLDivElement | undefined;
  let simulation: InteractiveReceiptSimulation | null = null;

  const minWidthQuery = () => props.minWidthQuery ?? "(min-width: 0px)";
  const payload = createMemo(() => {
    locale();
    return createReceiptPayload(props.session);
  });

  createEffect(minWidthQuery, (query) => {
    if (!canvasEl || !anchorEl || !hitSurfaceEl) return;

    const nextSimulation = createInteractiveReceiptSimulation({
      canvas: canvasEl,
      anchor: anchorEl,
      hitSurface: hitSurfaceEl,
      payload: payload(),
      minWidthQuery: query,
      onReady: () => {
        setReady(true);
        playSound("receipt.feed");
      },
      onError: () => {
        setExportError(true);
        playSound("feedback.error");
      },
    });
    simulation = nextSimulation;

    return () => {
      nextSimulation?.destroy();
      if (simulation === nextSimulation) simulation = null;
    };
  });

  createEffect(payload, (nextPayload) => {
    simulation?.updatePayload(nextPayload);
  });

  const saveImage = async () => {
    const activeSimulation = simulation;
    if (!activeSimulation || saving()) return;
    setSaving(true);
    setExportError(false);
    try {
      const blob = await activeSimulation.exportPng();
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      const id = props.session.reference.sessionId.replace(/[^a-zA-Z0-9_-]/g, "-");
      link.download = `codesesh-receipt-${id}.png`;
      link.click();
      playSound("action.success");
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch {
      setExportError(true);
      playSound("feedback.error");
    } finally {
      setSaving(false);
    }
  };

  const updatedAt = createMemo(() => formatMessageDateTime(payload().updatedAt));
  const modelTables = createMemo(() => {
    const p = payload();
    return [
      ...p.models,
      {
        name: t("Session total"),
        provider: "",
        rows: p.rows,
        cost: p.totalCost,
        estimated: p.estimated,
      },
    ];
  });

  return (
    <>
      <div class="mb-2 flex items-center justify-end gap-3">
        <Show when={exportError()}>
          <p role="alert" class="mr-auto text-xs text-[var(--console-error)]">
            {t("Could not save receipt image. Reopen the receipt to retry.")}
          </p>
        </Show>
        <button
          type="button"
          disabled={!ready() || saving()}
          onClick={() => void saveImage()}
          class="console-mono shrink-0 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2 text-xs text-[var(--console-text)] hover:bg-[var(--console-surface-muted)] disabled:cursor-not-allowed disabled:opacity-50"
        >
          <BusyButtonLabel busy={saving()} busyLabel={t("Saving image…")}>
            {t("Save image")}
          </BusyButtonLabel>
        </button>
      </div>
      <ScrollArea
        class="h-[calc(100dvh-8.5rem)]"
        viewportClassName="overflow-y-auto"
        viewportProps={{ tabindex: 0, role: "region", "aria-label": t("Session Receipt") }}
      >
        <div class="sr-only">
          <h2>{payload().title}</h2>
          <dl>
            <div>
              <dt>{t("Updated")}</dt>
              <dd>
                <Show when={updatedAt()} fallback={t("unknown")}>
                  {(formatted) => (
                    <time datetime={formatMessageIsoTime(payload().updatedAt)}>{formatted()}</time>
                  )}
                </Show>
              </dd>
            </div>
            <For each={payload().items}>
              {(item) => (
                <div>
                  <dt>{item.label}</dt>
                  <dd>{item.count}</dd>
                </div>
              )}
            </For>
          </dl>
          <For each={modelTables()}>
            {(model) => (
              <table>
                <caption>
                  {model.name} {model.provider}
                </caption>
                <thead>
                  <tr>
                    <th>{t("Usage")}</th>
                    <th>{t("Tokens")}</th>
                    <th>{t("Cost")} (USD)</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={model.rows}>
                    {(row) => (
                      <tr>
                        <th>{row.label}</th>
                        <td>{row.tokens ?? "—"}</td>
                        <td>{row.cost ?? "—"}</td>
                      </tr>
                    )}
                  </For>
                </tbody>
                <tfoot>
                  <tr>
                    <th>{model.estimated ? t("Estimated subtotal") : t("Subtotal")}</th>
                    <td />
                    <td>{model.cost ?? "—"}</td>
                  </tr>
                </tfoot>
              </table>
            )}
          </For>
          <p>
            {t("Total tokens")}: {payload().totalTokens}
          </p>
          <p>{t("Cache is included in input; counted once.")}</p>
          <Show when={payload().missingCosts}>
            <p>{t("— Price breakdown unavailable")}</p>
          </Show>
        </div>
        <div
          ref={(el) => (anchorEl = el)}
          class="relative"
          style={{ height: `${receiptHeight(payload()) + 64}px` }}
        >
          <canvas
            ref={(el) => (canvasEl = el)}
            class="invisible pointer-events-none absolute inset-0 z-[61] block h-full w-full touch-none"
            aria-hidden="true"
          />
          <div
            ref={(el) => (hitSurfaceEl = el)}
            class="invisible absolute left-0 top-0 z-[62] cursor-grab touch-pan-y active:cursor-grabbing"
            aria-label={t("Interactive thermal receipt with Verlet paper simulation")}
          />
        </div>
      </ScrollArea>
    </>
  );
}
