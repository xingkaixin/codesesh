/**
 * The sub-sessions of one timeline row, rendered as indented rows under the
 * parent so a child never gets its own place in the day group.
 */
import { For, Show, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SessionReference } from "@codesesh/contract";
import { t } from "../../i18n/translate";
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

export function TimelineChildPanel(props: {
  id: string;
  row: TimelineRow;
  onOpen: (reference: SessionReference) => void;
}): JSX.Element {
  const [pageOffset, setPageOffset] = createSignal(0);
  const page = createMemo(() => getTimelineChildPage(props.row, pageOffset()));

  return (
    <tbody id={props.id} class="block md:table-row-group">
      <For each={page().rows}>
        {(child) => (
          <tr class="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-x-2 gap-y-1 border-b border-[var(--console-border)] bg-[var(--console-bg)] py-2.5 pr-3.5 pl-7 md:table-row md:border-b-0 md:p-0">
            <td class={cn(CHILD_CELL_CLASS, TIMELINE_TIME_CLASS, "hidden md:table-cell")}>
              {formatClockTime(child.time)}
            </td>
            <td class="block min-w-0 p-0 md:table-cell md:max-w-0 md:border-b md:border-[var(--console-border)] md:bg-[var(--console-bg)] md:py-2.5 md:pr-3 md:pl-[30px] md:align-middle">
              <button
                type="button"
                onClick={() => props.onOpen(child.reference)}
                class="block w-full min-w-0 rounded-sm text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                <span class="flex min-w-0 items-center gap-1.5 leading-[1.35] font-medium">
                  <Show when={child.kind != null}>
                    <span class="console-mono inline-flex h-[18px] shrink-0 items-center rounded-[5px] border border-[var(--console-border)] px-1.5 text-[10px] font-normal text-[var(--console-muted)]">
                      {child.kind}
                    </span>
                  </Show>
                  <span class="truncate">{child.title}</span>
                </span>
                <span class="mt-0.5 block truncate text-[11px] leading-[1.4] text-[var(--console-muted)]">
                  {t("From this session · {0} msgs", [formatInt(child.messageCount)])}
                </span>
              </button>
            </td>
            <td
              class={cn(
                "col-span-2 block p-0 md:table-cell md:border-b md:border-[var(--console-border)] md:bg-[var(--console-bg)] md:px-3 md:py-2.5 md:align-middle",
                child.tags.length === 0 && "hidden md:table-cell",
              )}
            >
              <SmartTagChips tags={child.tags} limit={3} />
            </td>
            <td class={cn(CHILD_CELL_CLASS, "hidden md:table-cell")} />
            <td class="console-mono row-start-1 col-start-2 block p-0 text-right text-xs whitespace-nowrap md:table-cell md:border-b md:border-[var(--console-border)] md:bg-[var(--console-bg)] md:py-2.5 md:pr-[18px] md:pl-3 md:align-middle">
              {formatUsd(child.cost)}
            </td>
          </tr>
        )}
      </For>
      <Show when={page().hasPrevious || page().hasNext}>
        <tr class="block md:table-row">
          <td
            colspan={5}
            class={cn(CHILD_CELL_CLASS, "block px-3.5 py-2 md:table-cell md:px-[18px]")}
          >
            <div class="flex items-center justify-end gap-2">
              <span class="mr-auto text-[11px] text-[var(--console-muted)]">
                {t("Page {0} · {1} shown", [page().pageNumber, page().rows.length])}
              </span>
              <button
                type="button"
                aria-label={t("Previous sub-session page")}
                disabled={!page().hasPrevious}
                onClick={() => setPageOffset(page().offset - TIMELINE_CHILD_PAGE_SIZE)}
                class={PAGER_BUTTON_CLASS}
              >
                {t("Previous")}
              </button>
              <button
                type="button"
                aria-label={t("Next sub-session page")}
                disabled={!page().hasNext}
                onClick={() => setPageOffset(page().offset + TIMELINE_CHILD_PAGE_SIZE)}
                class={PAGER_BUTTON_CLASS}
              >
                {t("Next")}
              </button>
            </div>
          </td>
        </tr>
      </Show>
    </tbody>
  );
}
