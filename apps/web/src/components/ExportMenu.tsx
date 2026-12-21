import { useRef } from "react";
import { createPortal } from "react-dom";
import type { AppConfig } from "@codesesh/contract";
import { useExportDataset } from "../hooks/useExportDataset";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import type { DashboardFilters, ExportDataset, ExportFormat, ExportRequest } from "../lib/api";
import { COST_RANGE_OPTIONS, buildSearchRequestOptions } from "../lib/search";
import { cn } from "../lib/utils";
import type { SearchFilterState } from "./app/types";
import { CheckCircle2, ChevronDown, Download, LoaderCircle, XCircle } from "./ui/icons";
import { Menu } from "./ui/popup-menu";

const EXPORT_MESSAGES = {
  Export: ["导出", "エクスポート"],
  "Exporting…": ["导出中…", "エクスポート中…"],
  "Export CSV": ["导出 CSV", "CSV をエクスポート"],
  "Export JSON": ["导出 JSON", "JSON をエクスポート"],
  "Exported CSV file.": ["已导出 CSV 文件。", "CSV ファイルをエクスポートしました。"],
  "Exported JSON file.": ["已导出 JSON 文件。", "JSON ファイルをエクスポートしました。"],
  "Couldn't export CSV file.": [
    "无法导出 CSV 文件。",
    "CSV ファイルをエクスポートできませんでした。",
  ],
  "Couldn't export JSON file.": [
    "无法导出 JSON 文件。",
    "JSON ファイルをエクスポートできませんでした。",
  ],
} as const;

const MENU_ITEM_CLASS =
  "flex w-full items-center gap-2 rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-text)] outline-none data-[highlighted]:bg-[var(--brand-soft)]";

export interface ExportMenuProps {
  dataset: ExportDataset;
  window?: AppConfig["window"] | null;
  project?: DashboardFilters["project"];
  agent?: string;
  sourceNodeId?: string;
  query?: string;
  searchFilters?: SearchFilterState;
  className?: string;
}

export function ExportMenu({
  dataset,
  window: timeWindow,
  project,
  agent,
  sourceNodeId,
  query,
  searchFilters,
  className,
}: ExportMenuProps) {
  const locale = useLocale();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const { runExport, isExporting, notice } = useExportDataset();

  const buildRequest = (format: ExportFormat): ExportRequest => {
    if (dataset === "search") {
      const costMin = COST_RANGE_OPTIONS.find(
        (option) => option.id === searchFilters?.costRange,
      )?.costMin;
      const searchOptions = buildSearchRequestOptions(searchFilters ?? {}, costMin);
      return {
        dataset,
        format,
        window: timeWindow,
        query: query ?? "",
        sourceNodeId: searchOptions.sourceNodeId,
        agent: searchOptions.agent,
        projectKind: searchOptions.projectKind,
        projectKey: searchOptions.projectKey,
        tag: searchOptions.tag,
        tool: searchOptions.tool,
        fileKind: searchOptions.fileKind,
        costMin: searchOptions.costMin,
        costMax: searchOptions.costMax,
      };
    }

    return {
      dataset,
      format,
      window: timeWindow,
      sourceNodeId,
      agent,
      projectKind: project?.kind,
      projectKey: project?.key,
    };
  };

  const handleExport = (format: ExportFormat) => {
    void runExport(buildRequest(format));
  };

  return (
    <>
      <Menu.Root modal={false}>
        <Menu.Trigger
          ref={triggerRef}
          disabled={isExporting}
          aria-label={
            isExporting
              ? t("Exporting…", [], locale, EXPORT_MESSAGES)
              : t("Export", [], locale, EXPORT_MESSAGES)
          }
          className={cn(
            "inline-flex h-7 items-center gap-1.5 rounded-lg border border-[var(--console-border)] bg-[var(--console-bg)] px-2.5 text-xs font-medium text-[var(--console-text)] shadow-[var(--shadow-raised)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-60",
            className,
          )}
        >
          {isExporting ? (
            <LoaderCircle
              aria-hidden="true"
              className="size-3.5 animate-spin text-[var(--console-muted)]"
            />
          ) : (
            <Download aria-hidden="true" className="size-3.5 text-[var(--console-muted)]" />
          )}
          <span>
            {isExporting
              ? t("Exporting…", [], locale, EXPORT_MESSAGES)
              : t("Export", [], locale, EXPORT_MESSAGES)}
          </span>
          <ChevronDown aria-hidden="true" className="size-3 text-[var(--console-muted)]" />
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Positioner side="bottom" align="end" sideOffset={6} className="z-50">
            <Menu.Popup
              finalFocus={triggerRef}
              className="motion-menu w-40 rounded-lg border border-[var(--console-border)] bg-[var(--console-bg)] p-1 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
            >
              <Menu.Item onClick={() => handleExport("csv")} className={MENU_ITEM_CLASS}>
                <span>{t("Export CSV", [], locale, EXPORT_MESSAGES)}</span>
              </Menu.Item>
              <Menu.Item onClick={() => handleExport("json")} className={MENU_ITEM_CLASS}>
                <span>{t("Export JSON", [], locale, EXPORT_MESSAGES)}</span>
              </Menu.Item>
            </Menu.Popup>
          </Menu.Positioner>
        </Menu.Portal>
      </Menu.Root>

      {notice && typeof document !== "undefined"
        ? createPortal(
            <div
              aria-live="polite"
              className="pointer-events-none fixed bottom-[calc(82px+var(--floating-notices-height,0px)+env(safe-area-inset-bottom,0px))] left-1/2 z-50 flex w-[min(420px,calc(100vw-32px))] -translate-x-1/2 flex-col items-center gap-2 min-[1025px]:bottom-[calc(16px+var(--floating-notices-height,0px))] min-[1360px]:bottom-4"
            >
              <div
                role="status"
                className="motion-menu pointer-events-auto relative flex w-fit max-w-full items-center gap-2.5 overflow-hidden rounded-[10px] border border-[var(--console-border)] bg-[var(--console-accent)] px-3.5 py-2.5 text-[var(--console-accent-fg)] shadow-[var(--shadow-overlay)]"
              >
                {notice.tone === "success" ? (
                  <CheckCircle2
                    aria-hidden="true"
                    className="size-4 shrink-0 text-[var(--positive)]"
                  />
                ) : (
                  <XCircle aria-hidden="true" className="size-4 shrink-0 text-[var(--negative)]" />
                )}
                <span className="min-w-0 flex-1 text-[12.5px] font-medium">
                  {t(notice.message, [], locale, EXPORT_MESSAGES)}
                </span>
              </div>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
