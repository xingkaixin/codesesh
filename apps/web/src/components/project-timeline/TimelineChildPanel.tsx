import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
/**
 * The sub-sessions of one timeline row, rendered as indented rows under the
 * parent so a child never gets its own place in the day group.
 */
import type { SessionReference } from "@codesesh/contract";
import { useMemo, useState } from "react";
import { formatClockTime, formatInt, formatUsd } from "../../lib/format";
import {
  getTimelineChildPage,
  TIMELINE_CHILD_PAGE_SIZE,
  type TimelineRow,
} from "../../lib/session-timeline";
import { cn } from "../../lib/utils";
import { SmartTagChips } from "../SmartTagChips";
import { TIMELINE_CELL_CLASS, TIMELINE_TIME_CLASS } from "./timeline-cells";

const CHILD_CELL_CLASS = cn(TIMELINE_CELL_CLASS, "bg-[var(--console-bg)]");
const PAGER_BUTTON_CLASS =
  "rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2 py-1 text-[11px] text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-40";

export function TimelineChildPanel({
  id,
  row,
  onOpen,
}: {
  id: string;
  row: TimelineRow;
  onOpen: (reference: SessionReference) => void;
}) {
  useLocale();

  const [pageOffset, setPageOffset] = useState(0);
  const page = useMemo(() => getTimelineChildPage(row, pageOffset), [pageOffset, row]);

  return (
    <tbody id={id} className="block md:table-row-group">
      {page.rows.map((child) => (
        <tr
          key={child.routeKey}
          className="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-x-2 gap-y-1 border-b border-[var(--console-border)] bg-[var(--console-bg)] py-2.5 pr-3.5 pl-7 md:table-row md:border-b-0 md:p-0"
        >
          <td className={cn(CHILD_CELL_CLASS, TIMELINE_TIME_CLASS, "hidden md:table-cell")}>
            {formatClockTime(child.time)}
          </td>
          <td className="block min-w-0 p-0 md:table-cell md:max-w-0 md:border-b md:border-[var(--console-border)] md:bg-[var(--console-bg)] md:py-2.5 md:pr-3 md:pl-[30px] md:align-middle">
            <button
              type="button"
              onClick={() => onOpen(child.reference)}
              className="block w-full min-w-0 rounded-sm text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              <span className="flex min-w-0 items-center gap-1.5 leading-[1.35] font-medium">
                {child.kind == null ? null : (
                  <span className="console-mono inline-flex h-[18px] shrink-0 items-center rounded-[5px] border border-[var(--console-border)] px-1.5 text-[10px] font-normal text-[var(--console-muted)]">
                    {child.kind}
                  </span>
                )}
                <span className="truncate">{child.title}</span>
              </span>
              <span className="mt-0.5 block truncate text-[11px] leading-[1.4] text-[var(--console-muted)]">
                {t("From this session · {0} msgs", [formatInt(child.messageCount)])}
              </span>
            </button>
          </td>
          <td
            className={cn(
              "col-span-2 block p-0 md:table-cell md:border-b md:border-[var(--console-border)] md:bg-[var(--console-bg)] md:px-3 md:py-2.5 md:align-middle",
              child.tags.length === 0 && child.customTags.length === 0 && "hidden md:table-cell",
            )}
          >
            <SmartTagChips tags={child.tags} customTags={child.customTags} limit={3} />
          </td>
          <td className={cn(CHILD_CELL_CLASS, "hidden md:table-cell")} />
          <td
            className={cn(
              "console-mono row-start-1 col-start-2 block p-0 text-right text-xs whitespace-nowrap md:table-cell md:border-b md:border-[var(--console-border)] md:bg-[var(--console-bg)] md:py-2.5 md:pr-[18px] md:pl-3 md:align-middle",
            )}
          >
            {formatUsd(child.cost)}
          </td>
        </tr>
      ))}
      {page.hasPrevious || page.hasNext ? (
        <tr className="block md:table-row">
          <td
            colSpan={5}
            className={cn(CHILD_CELL_CLASS, "block px-3.5 py-2 md:table-cell md:px-[18px]")}
          >
            <div className="flex items-center justify-end gap-2">
              <span className="mr-auto text-[11px] text-[var(--console-muted)]">
                {t("Page {0} · {1} shown", [page.pageNumber, page.rows.length])}
              </span>
              <button
                type="button"
                aria-label={t("Previous sub-session page")}
                disabled={!page.hasPrevious}
                onClick={() => setPageOffset(page.offset - TIMELINE_CHILD_PAGE_SIZE)}
                className={PAGER_BUTTON_CLASS}
              >
                {t("Previous")}
              </button>
              <button
                type="button"
                aria-label={t("Next sub-session page")}
                disabled={!page.hasNext}
                onClick={() => setPageOffset(page.offset + TIMELINE_CHILD_PAGE_SIZE)}
                className={PAGER_BUTTON_CLASS}
              >
                {t("Next")}
              </button>
            </div>
          </td>
        </tr>
      ) : null}
    </tbody>
  );
}
