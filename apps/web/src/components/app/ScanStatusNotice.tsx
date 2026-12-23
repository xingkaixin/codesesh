import { useCallback, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { t } from "../../i18n/translate";
import { CollectionSources } from "../CollectionStatus";
import { X } from "../ui/icons";
import { ScrollArea } from "../ui/scroll-area";
import { useLocale } from "../../hooks/useLocale";
import { usePopoverDialog } from "../../hooks/usePopoverDialog";
import { useScanStatus } from "../../hooks/useScanStatus";
import { formatScanStatusLabel, hasScanStatusIssue } from "../../lib/scan-format";

export function ScanStatusNotice({
  visible,
  issuesOnly = false,
}: {
  visible: boolean;
  issuesOnly?: boolean;
}) {
  useLocale();

  const scanStatus = useScanStatus();
  const [open, setOpen] = useState(false);
  const [anchor, setAnchor] = useState<{ bottom: number; right: number; maxHeight: number }>({
    bottom: 64,
    right: 16,
    maxHeight: 512,
  });
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popupRef = useRef<HTMLDivElement>(null);
  const popupId = useId();
  const titleId = useId();
  const descriptionId = useId();

  const closePopup = useCallback((restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      queueMicrotask(() => triggerRef.current?.focus());
    }
  }, []);

  const computeAnchor = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    setAnchor({
      bottom: Math.max(16, Math.round(window.innerHeight - rect.top + 8)),
      right: Math.max(16, Math.round(window.innerWidth - rect.right)),
      maxHeight: Math.max(160, Math.min(512, Math.round(rect.top - 24))),
    });
  }, []);

  const togglePopup = useCallback(() => {
    setOpen((previous) => !previous);
  }, []);

  useLayoutEffect(() => {
    if (!open) return;
    computeAnchor();
    window.addEventListener("resize", computeAnchor);
    return () => window.removeEventListener("resize", computeAnchor);
  }, [computeAnchor, open]);

  usePopoverDialog(open, triggerRef, popupRef, closePopup);

  const label = formatScanStatusLabel(scanStatus, issuesOnly);
  const hasSources = scanStatus?.sources != null;
  const hasIssue = hasScanStatusIssue(scanStatus);
  const triggerLabel =
    label ?? (hasIssue ? t("Some sources need attention") : t("Local collection"));
  const show = visible && (issuesOnly ? hasIssue : label != null || hasSources);
  const backfillActive = !issuesOnly && Boolean(scanStatus?.backfill.active);
  const progress = backfillActive ? scanStatus?.backfill.progress : undefined;
  const total = progress?.total;
  const processed = progress?.processed;
  const determinate = total != null && total > 0 && processed != null;

  if (!show) return null;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-controls={open ? popupId : undefined}
        onClick={togglePopup}
        className={`block w-fit max-w-full rounded-[10px] px-2.5 py-1.5 text-left text-xs leading-relaxed shadow-[var(--shadow-overlay)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand ${backfillActive ? "min-w-[260px]" : ""} ${hasIssue ? "border border-[var(--console-warning-border)] bg-[var(--console-warning-bg)] text-[var(--console-warning)]" : "border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-text-secondary)] hover:text-[var(--console-text)]"}`}
      >
        <div className="flex items-center justify-between gap-2">
          <span className="tabular-nums">{triggerLabel}</span>
          <span className="shrink-0 underline underline-offset-2">{t("View status")}</span>
        </div>
        {backfillActive ? (
          <div
            role="progressbar"
            aria-label={triggerLabel}
            aria-valuenow={determinate ? Math.min(processed, total) : undefined}
            aria-valuemin={determinate ? 0 : undefined}
            aria-valuemax={determinate ? total : undefined}
            className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--console-border)]"
          >
            {determinate ? (
              <div
                className="h-full rounded-full bg-[var(--brand)] transition-[width] duration-150"
                style={{ width: `${Math.min(100, (processed / total) * 100)}%` }}
              />
            ) : (
              <div className="scan-progress-indeterminate h-full rounded-full bg-[var(--brand)]" />
            )}
          </div>
        ) : null}
      </button>
      {open && typeof document !== "undefined"
        ? createPortal(
            <div className="fixed z-50" style={{ bottom: anchor.bottom, right: anchor.right }}>
              <div
                ref={popupRef}
                id={popupId}
                role="dialog"
                tabIndex={-1}
                aria-labelledby={titleId}
                aria-describedby={descriptionId}
                style={{ maxHeight: anchor.maxHeight }}
                className="flex w-[min(24rem,calc(100vw-2rem))] flex-col overflow-hidden rounded-lg border border-border bg-popover text-popover-foreground shadow-[var(--shadow-overlay)] focus:outline-none"
              >
                <ScrollArea
                  capThumb
                  className="min-h-0 flex-1"
                  viewportClassName="overflow-y-auto p-4"
                  viewportProps={{ style: { maxHeight: anchor.maxHeight } }}
                >
                  <div className="flex items-center justify-between gap-3">
                    <h2 id={titleId} className="console-display text-sm font-semibold">
                      {t("Local collection")}
                    </h2>
                    <button
                      type="button"
                      aria-label={t("Close")}
                      onClick={() => closePopup(true)}
                      className="rounded-sm p-1 text-muted-foreground hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand"
                    >
                      <X aria-hidden="true" className="size-4" />
                    </button>
                  </div>
                  <p id={descriptionId} className="mb-2 mt-1 text-xs text-muted-foreground">
                    {t("Available history remains searchable.")}
                  </p>
                  <CollectionSources sources={scanStatus?.sources} />
                </ScrollArea>
              </div>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
