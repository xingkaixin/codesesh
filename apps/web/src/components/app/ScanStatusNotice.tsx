import { Show, createEffect, createMemo, createSignal, createUniqueId } from "solid-js";
import { Portal, type JSX } from "@solidjs/web";
import { usePopoverDialog } from "../../hooks/usePopoverDialog";
import { useScanStatus } from "../../hooks/useScanStatus";
import { t } from "../../i18n/translate";
import { formatScanStatusLabel, hasScanStatusIssue } from "../../lib/scan-format";
import { CollectionSources } from "../CollectionStatus";
import { X } from "../ui/icons";
import { ScrollArea } from "../ui/scroll-area";

export function ScanStatusNotice(props: { visible: boolean; issuesOnly?: boolean }): JSX.Element {
  const scanStatus = useScanStatus();
  const [open, setOpen] = createSignal(false);
  const [anchor, setAnchor] = createSignal<{ bottom: number; right: number; maxHeight: number }>({
    bottom: 64,
    right: 16,
    maxHeight: 512,
  });
  let triggerEl: HTMLButtonElement | undefined;
  let popupEl: HTMLDivElement | undefined;
  const popupId = createUniqueId();
  const titleId = createUniqueId();
  const descriptionId = createUniqueId();

  const closePopup = (restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      queueMicrotask(() => triggerEl?.focus());
    }
  };

  const computeAnchor = () => {
    const trigger = triggerEl;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    setAnchor({
      bottom: Math.max(16, Math.round(window.innerHeight - rect.top + 8)),
      right: Math.max(16, Math.round(window.innerWidth - rect.right)),
      maxHeight: Math.max(160, Math.min(512, Math.round(rect.top - 24))),
    });
  };

  const togglePopup = () => {
    setOpen((previous) => !previous);
  };

  const issuesOnly = () => props.issuesOnly ?? false;
  const label = createMemo(() => formatScanStatusLabel(scanStatus(), issuesOnly()));
  const hasSources = () => scanStatus()?.sources != null;
  const hasIssue = createMemo(() => hasScanStatusIssue(scanStatus()));
  const triggerLabel = () =>
    label() ?? (hasIssue() ? t("Some sources need attention") : t("Local collection"));
  const show = () => props.visible && (issuesOnly() ? hasIssue() : label() != null || hasSources());
  const backfillActive = () => !issuesOnly() && Boolean(scanStatus()?.backfill.active);
  const determinateProgress = createMemo(() => {
    if (!backfillActive()) return null;
    const progress = scanStatus()?.backfill.progress;
    if (progress?.total != null && progress.total > 0 && progress.processed != null) {
      return { processed: progress.processed, total: progress.total };
    }
    return null;
  });

  createEffect(
    () => show() && open(),
    (isOpen) => {
      if (!isOpen) return;
      computeAnchor();
      window.addEventListener("resize", computeAnchor);
      return () => window.removeEventListener("resize", computeAnchor);
    },
  );

  usePopoverDialog(
    () => show() && open(),
    () => triggerEl,
    () => popupEl,
    closePopup,
  );

  return (
    <Show when={show()}>
      <button
        ref={(el) => {
          triggerEl = el;
        }}
        type="button"
        aria-expanded={open() ? "true" : "false"}
        aria-haspopup="dialog"
        aria-controls={open() ? popupId : undefined}
        onClick={togglePopup}
        class={`block w-fit max-w-full rounded-[10px] px-2.5 py-1.5 text-left text-xs leading-relaxed shadow-[var(--shadow-overlay)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand ${backfillActive() ? "min-w-[260px]" : ""} ${hasIssue() ? "border border-[var(--console-warning-border)] bg-[var(--console-warning-bg)] text-[var(--console-warning)]" : "border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-text-secondary)] hover:text-[var(--console-text)]"}`}
      >
        <div class="flex items-center justify-between gap-2">
          <span class="tabular-nums">{triggerLabel()}</span>
          <span class="shrink-0 underline underline-offset-2">{t("View status")}</span>
        </div>
        <Show when={backfillActive()}>
          <div
            role="progressbar"
            aria-label={triggerLabel()}
            aria-valuenow={
              determinateProgress()
                ? Math.min(determinateProgress()!.processed, determinateProgress()!.total)
                : undefined
            }
            aria-valuemin={determinateProgress() ? 0 : undefined}
            aria-valuemax={determinateProgress()?.total}
            class="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--console-border)]"
          >
            <Show
              when={determinateProgress()}
              fallback={
                <div class="scan-progress-indeterminate h-full rounded-full bg-[var(--brand)]" />
              }
            >
              {(progress) => (
                <div
                  class="h-full rounded-full bg-[var(--brand)] transition-[width] duration-150"
                  style={{
                    width: `${Math.min(100, (progress().processed / progress().total) * 100)}%`,
                  }}
                />
              )}
            </Show>
          </div>
        </Show>
      </button>
      <Show when={open() && typeof document !== "undefined"}>
        <Portal mount={document.body}>
          <div
            class="fixed z-50"
            style={{ bottom: `${anchor().bottom}px`, right: `${anchor().right}px` }}
          >
            <div
              ref={(el) => {
                popupEl = el;
              }}
              id={popupId}
              role="dialog"
              tabindex={-1}
              aria-labelledby={titleId}
              aria-describedby={descriptionId}
              style={{ "max-height": `${anchor().maxHeight}px` }}
              class="flex w-[min(24rem,calc(100vw-2rem))] flex-col overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground shadow-[var(--shadow-overlay)] focus:outline-none"
            >
              <ScrollArea
                capThumb
                class="min-h-0 flex-1"
                viewportClassName="overflow-y-auto p-4"
                viewportProps={{ style: { "max-height": `${anchor().maxHeight}px` } }}
              >
                <div class="flex items-center justify-between gap-3">
                  <h2 id={titleId} class="console-display text-sm font-semibold">
                    {t("Local collection")}
                  </h2>
                  <button
                    type="button"
                    aria-label={t("Close")}
                    onClick={() => closePopup(true)}
                    class="rounded-sm p-1 text-muted-foreground hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand"
                  >
                    <X aria-hidden="true" class="size-4" />
                  </button>
                </div>
                <p id={descriptionId} class="mb-2 mt-1 text-xs text-muted-foreground">
                  {t("Available history remains searchable.")}
                </p>
                <CollectionSources sources={scanStatus()?.sources} />
              </ScrollArea>
            </div>
          </div>
        </Portal>
      </Show>
    </Show>
  );
}
