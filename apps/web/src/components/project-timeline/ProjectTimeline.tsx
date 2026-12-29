/**
 * Screen 2a — the project timeline. Sessions are grouped by calendar day and
 * every sub-session stays under its parent's row, so the day groups only ever
 * carry top-level work.
 */
import { For, Show, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SessionHead, SessionReference } from "@codesesh/contract";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import type { AgentCatalog } from "../../lib/agents";
import {
  buildProjectTimeline,
  getProjectTimelinePage,
  TIMELINE_MAIN_PAGE_SIZE,
  type SubSessionMode,
} from "../../lib/session-timeline";
import { ChevronLeft, ChevronRight } from "../ui/icons";
import { Panel } from "../ui/panel";
import { StickyHorizontalScroll } from "../ui/scroll-area";
import { useRegisterMainScrollTrack } from "../app/MainScrollTrackContext";
import { SubSessionModeSwitch } from "./SubSessionModeSwitch";
import { TimelineDayGroup } from "./TimelineDayGroup";

const COLUMNS = [
  { label: "Time", class: "w-14 pl-[18px]" },
  { label: "Session", class: "" },
  { label: "Tags", class: "" },
  { label: "Sub-sessions", class: "w-24" },
  { label: "Cost", class: "w-28 pr-[18px] text-right" },
] as const;

const PAGER_BUTTON_CLASS =
  "inline-flex h-7 items-center gap-1 rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-40";

export function ProjectTimeline(props: {
  sessions: SessionHead[];
  projectName: string;
  agentCatalog: AgentCatalog;
  onOpenSession: (reference: SessionReference) => void;
}): JSX.Element {
  const locale = useLocale();

  const [mode, setMode] = createSignal<SubSessionMode>("collapsed");
  const [openIds, setOpenIds] = createSignal<ReadonlySet<string>>(new Set());
  const [pageOffset, setPageOffset] = createSignal(0);

  const timeline = createMemo(() => {
    locale();
    return buildProjectTimeline(props.sessions);
  });
  const page = createMemo(() => getProjectTimelinePage(timeline(), pageOffset()));
  const paged = () => timeline().mainCount > TIMELINE_MAIN_PAGE_SIZE;

  // Mode changes deliberately leave openIds alone: collapsed -> expanded -> collapsed
  // must restore the rows the user had opened.
  const toggleRow = (routeKey: string) => {
    setOpenIds((current) => {
      const next = new Set(current);
      if (!next.delete(routeKey)) next.add(routeKey);
      return next;
    });
  };

  const resolveGroupLabel = (
    _scrollTop: number,
    thumbCenterRatio: number,
    viewport: HTMLElement,
  ) => {
    const groups = viewport.querySelectorAll<HTMLElement>("[data-scroll-group]");
    if (groups.length === 0) return null;
    const vpRect = viewport.getBoundingClientRect();
    const targetY = vpRect.top + thumbCenterRatio * vpRect.height;
    let active: string | null = null;
    for (const group of groups) {
      const rect = group.getBoundingClientRect();
      if (rect.top <= targetY + 12) {
        active = group.dataset.scrollGroup ?? active;
      } else {
        break;
      }
    }
    return active ?? groups[0]?.dataset.scrollGroup ?? null;
  };

  useRegisterMainScrollTrack({ resolveGroupLabel });

  return (
    <Panel aria-label={t("{0} timeline", [props.projectName])} class="min-w-0 overflow-clip">
      <div class="flex min-h-12 flex-wrap items-center justify-between gap-3 border-b border-[var(--console-border)] px-[18px] py-2.5">
        <h3 class="text-sm font-semibold text-[var(--console-text)]">{t("Timeline")}</h3>
        <SubSessionModeSwitch mode={mode()} onChange={setMode} />
      </div>

      <StickyHorizontalScroll viewportClassName="overflow-hidden md:overflow-x-auto">
        <table class="block w-full border-separate border-spacing-0 text-[13px] md:table md:min-w-[680px]">
          <caption class="sr-only">{t("{0} timeline", [props.projectName])}</caption>
          <thead class="hidden md:table-header-group">
            <tr>
              <For each={COLUMNS}>
                {(column) => (
                  <th
                    scope="col"
                    class={`h-9 border-b border-[var(--console-border)] bg-[var(--console-bg)] px-3 text-left text-xs font-medium whitespace-nowrap text-[var(--console-muted)] ${column.class}`}
                  >
                    {t(column.label)}
                  </th>
                )}
              </For>
            </tr>
          </thead>
          <For each={page().days}>
            {(day) => (
              <TimelineDayGroup
                day={day}
                mode={mode()}
                openIds={openIds()}
                agentCatalog={props.agentCatalog}
                onToggle={toggleRow}
                onOpen={(ref) => props.onOpenSession(ref)}
              />
            )}
          </For>
        </table>
      </StickyHorizontalScroll>

      <Show when={paged() || timeline().orphanCount > 0}>
        <div class="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--console-border)] px-[18px] py-3 text-xs text-[var(--console-muted)]">
          <div class="flex min-w-0 flex-wrap gap-x-2">
            <Show when={paged()}>
              <span>{t("Page {0} · {1} shown", [page().pageNumber, page().shown])}</span>
            </Show>
            <Show when={timeline().orphanCount > 0}>
              <span>
                {timeline().orphanCount} {t("unmounted sub-sessions · parent file is gone")}
              </span>
            </Show>
          </div>
          <Show when={paged()}>
            <div class="flex items-center gap-2">
              <button
                type="button"
                aria-label={t("Previous timeline page")}
                disabled={!page().hasPrevious}
                onClick={() => setPageOffset(page().offset - TIMELINE_MAIN_PAGE_SIZE)}
                class={PAGER_BUTTON_CLASS}
              >
                <ChevronLeft aria-hidden="true" class="size-3.5" />
                {t("Previous")}
              </button>
              <button
                type="button"
                aria-label={t("Next timeline page")}
                disabled={!page().hasNext}
                onClick={() => setPageOffset(page().offset + TIMELINE_MAIN_PAGE_SIZE)}
                class={PAGER_BUTTON_CLASS}
              >
                {t("Next")}
                <ChevronRight aria-hidden="true" class="size-3.5" />
              </button>
            </div>
          </Show>
        </div>
      </Show>
    </Panel>
  );
}
