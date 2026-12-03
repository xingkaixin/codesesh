import { Popover } from "@base-ui/react/popover";
import { t } from "../../i18n/translate";
import { CollectionSources } from "../CollectionStatus";
import { X } from "../ui/icons";
import { useLocale } from "../../hooks/useLocale";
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
    <Popover.Root>
      <Popover.Trigger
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
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner side="top" sideOffset={8} align="end" className="z-50">
          <Popover.Popup className="console-scrollbar max-h-[min(32rem,var(--available-height))] w-[min(24rem,calc(100vw-2rem))] overflow-y-auto rounded-lg border border-border bg-popover p-4 text-popover-foreground shadow-[var(--shadow-overlay)] focus:outline-none">
            <div className="flex items-center justify-between gap-3">
              <Popover.Title className="console-display text-sm font-semibold">
                {t("Local collection")}
              </Popover.Title>
              <Popover.Close
                aria-label={t("Close")}
                className="rounded-sm p-1 text-muted-foreground hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-brand"
              >
                <X aria-hidden="true" className="size-4" />
              </Popover.Close>
            </div>
            <Popover.Description className="mb-2 mt-1 text-xs text-muted-foreground">
              {t("Available history remains searchable.")}
            </Popover.Description>
            <CollectionSources sources={scanStatus?.sources} />
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
