import {
  For,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
} from "solid-js";
import { Portal, type JSX } from "@solidjs/web";
import { useLocation, useNavigate } from "@solidjs/router";
import type { ApiProjectAgentStat, ApiProjectGroup, AppConfig } from "@codesesh/contract";
import { usePopoverDialog } from "../hooks/usePopoverDialog";
import {
  useProjectLookup,
  useProjectPagination,
  type ProjectPageLocation,
  type ProjectPaginationControl,
} from "../hooks/useProjects";
import { t } from "../i18n/translate";
import { findAgent, type AgentCatalog } from "../lib/agents";
import type { DashboardFilters, ProjectSort } from "../lib/api";
import {
  formatCompact,
  formatMoney,
  formatNumber,
  formatRelativeTime,
  formatUsdCompact,
} from "../lib/format";
import { getProjectPath } from "../lib/projects";
import { Link } from "../lib/router-link";
import { useUrlSearchParams } from "../lib/search-params";
import { sessionRoutePath, type IndexedSession } from "../lib/session-indexes";
import type { TimeWindowPreset } from "../lib/time-window";
import { cn } from "../lib/utils";
import { AgentIcon } from "./AgentIcon";
import { SourceFilter } from "./nodes/SourceFilter";
import { OverviewScreen } from "./overview/OverviewScreen";
import { OverviewProjectKpisSkeleton } from "./overview/OverviewSkeleton";
import { ProjectTimeline } from "./project-timeline/ProjectTimeline";
import { ResourceLoadFailure } from "./ResourceLoadFailure";
import { BUTTON_OUTLINE_CLASS } from "./ui/dialog-styles";
import { EmptyState } from "./ui/empty-state";
import { OverflowTooltip, OverflowTooltipGroup } from "./ui/overflow-tooltip";
import { Panel } from "./ui/panel";
import { StickyHorizontalScroll } from "./ui/scroll-area";
import { ScrollFadeStrip } from "./ui/scroll-fade-strip";
import { SegmentedControl } from "./ui/segmented-control";
import { SmartMiddleText } from "./ui/smart-middle-text";

function parseProjectSort(raw: string | null): ProjectSort {
  return raw === "sessions" || raw === "cost" ? raw : "latest";
}

function windowParamKey(window: AppConfig["window"] | null): string | null {
  if (!window) return null;
  return `${window.days ?? ""}:${window.from ?? ""}:${window.to ?? ""}`;
}

const EMPTY_PROJECTS: ApiProjectGroup[] = [];
const SUMMARY_SKELETON_SLOTS = [0, 1, 2] as const;
const TABLE_SKELETON_ROWS = [0, 1, 2, 3, 4, 5] as const;

const PAGER_BUTTON_CLASS =
  "rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1 text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-40";

function SummaryMetric(props: {
  label: string;
  value: string;
  compactValue?: string;
  exactValue?: string;
  compact: boolean;
  class?: string;
}): JSX.Element {
  const displayValue = () =>
    props.compact && props.compactValue ? props.compactValue : props.value;
  const tooltipText = () =>
    props.exactValue ?? (displayValue() !== props.value ? props.value : undefined);

  return (
    <div
      data-summary-metric=""
      class={cn(
        "relative flex min-w-0 flex-col gap-0.5 overflow-hidden border-[var(--console-border)] px-3 py-3 sm:gap-1 sm:px-5 sm:py-4",
        props.class,
      )}
    >
      <span class="text-[11px] text-[var(--console-muted)] sm:text-xs">{props.label}</span>
      {/* Off-flow ruler keeps the full value's intrinsic width measurable even while compact is active. */}
      <span
        aria-hidden="true"
        data-metric-full=""
        class="console-mono pointer-events-none invisible absolute text-[26px] leading-tight font-light whitespace-nowrap @max-[560px]/projects-summary:text-xl @max-[420px]/projects-summary:text-lg @max-[360px]/projects-summary:text-base"
      >
        {props.value}
      </span>
      <OverflowTooltip text={tooltipText()} always={Boolean(tooltipText())}>
        <span class="console-mono text-[26px] leading-tight font-light whitespace-nowrap text-[var(--console-text)] @max-[560px]/projects-summary:text-xl @max-[420px]/projects-summary:text-lg @max-[360px]/projects-summary:text-base">
          {displayValue()}
        </span>
      </OverflowTooltip>
    </div>
  );
}

function ProjectsSummaryStrip(props: {
  sessions: number;
  tokens: number;
  cost: number;
}): JSX.Element {
  let stripEl: HTMLDivElement | undefined;
  const [compact, setCompact] = createSignal(false);

  const sessionsText = createMemo(() => formatNumber(props.sessions));
  const tokensText = createMemo(() => formatCompact(props.tokens));
  const costText = createMemo(() => formatMoney(props.cost));

  createEffect(
    () => [sessionsText(), tokensText(), costText()] as const,
    () => {
      const strip = stripEl;
      if (!strip) return;

      const measure = () => {
        const cells = strip.querySelectorAll<HTMLElement>("[data-summary-metric]");
        let needsCompact = false;
        for (const cell of cells) {
          const ruler = cell.querySelector<HTMLElement>("[data-metric-full]");
          if (!ruler) continue;
          const style = window.getComputedStyle(cell);
          const padX =
            (Number.parseFloat(style.paddingLeft) || 0) +
            (Number.parseFloat(style.paddingRight) || 0);
          const available = cell.clientWidth - padX;
          if (available > 0 && ruler.scrollWidth > available + 1) {
            needsCompact = true;
            break;
          }
        }
        setCompact((current) => (current === needsCompact ? current : needsCompact));
      };

      let active = true;
      measure();
      void document.fonts?.ready.then(() => {
        if (active) measure();
      });
      if (typeof ResizeObserver === "undefined") {
        return () => {
          active = false;
        };
      }
      const observer = new ResizeObserver(measure);
      observer.observe(strip);
      return () => {
        active = false;
        observer.disconnect();
      };
    },
  );

  return (
    <div
      ref={(el) => {
        stripEl = el;
      }}
    >
      <Panel class="@container/projects-summary grid grid-cols-3 overflow-hidden">
        <SummaryMetric
          label={t("Sessions")}
          value={sessionsText()}
          compactValue={formatCompact(props.sessions)}
          compact={compact()}
        />
        <SummaryMetric
          label={t("Tokens")}
          value={tokensText()}
          exactValue={formatNumber(props.tokens)}
          compact={compact()}
          class="border-l"
        />
        <SummaryMetric
          label={t("Total Cost")}
          value={costText()}
          compactValue={formatUsdCompact(props.cost)}
          compact={compact()}
          class="border-l"
        />
      </Panel>
    </div>
  );
}

function HiddenAgentsPopover(props: {
  agents: ApiProjectAgentStat[];
  agentCatalog: AgentCatalog;
}): JSX.Element {
  const [open, setOpen] = createSignal(false);
  let triggerEl: HTMLButtonElement | undefined;
  let popupEl: HTMLDivElement | undefined;
  const popupId = createUniqueId();

  const closePopup = (restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      queueMicrotask(() => triggerEl?.focus());
    }
  };

  usePopoverDialog(
    open,
    () => triggerEl,
    () => popupEl,
    closePopup,
  );

  createEffect(
    () => open(),
    (isOpen) => {
      if (!isOpen) return;
      const trigger = triggerEl;
      const popup = popupEl;
      if (!trigger || !popup) return;

      const updatePosition = () => {
        const rect = trigger.getBoundingClientRect();
        const popupRect = popup.getBoundingClientRect();
        const pad = 8;
        let top = rect.bottom + 4;
        if (
          top + popupRect.height > window.innerHeight - pad &&
          rect.top - popupRect.height - 4 >= pad
        ) {
          top = rect.top - popupRect.height - 4;
        }
        top = Math.max(
          pad,
          Math.min(top, Math.max(pad, window.innerHeight - popupRect.height - pad)),
        );
        const left = Math.max(
          pad,
          Math.min(rect.left, Math.max(pad, window.innerWidth - popupRect.width - pad)),
        );
        popup.style.top = `${top}px`;
        popup.style.left = `${left}px`;
      };

      const handleScroll = () => closePopup(false);
      updatePosition();
      window.addEventListener("resize", updatePosition);
      window.addEventListener("scroll", handleScroll, true);
      return () => {
        window.removeEventListener("resize", updatePosition);
        window.removeEventListener("scroll", handleScroll, true);
      };
    },
  );

  return (
    <>
      <button
        ref={(el) => {
          triggerEl = el;
        }}
        type="button"
        aria-label={t("More agents")}
        aria-haspopup="dialog"
        aria-expanded={open() ? "true" : "false"}
        aria-controls={open() ? popupId : undefined}
        onClick={() => setOpen((current) => !current)}
        class="console-mono inline-flex h-[18px] items-center rounded-full border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-1.5 text-[10px] font-medium text-[var(--console-text-secondary)] motion-hover hover:border-[var(--brand-line)] hover:bg-[var(--brand-soft)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        +{props.agents.length}
      </button>
      <Show when={open() && typeof document !== "undefined"}>
        <Portal mount={document.body}>
          <div
            ref={(el) => {
              popupEl = el;
            }}
            id={popupId}
            role="dialog"
            aria-label={t("More agents")}
            tabindex={-1}
            style={{ position: "fixed", top: "0px", left: "0px" }}
            class="motion-menu z-50 min-w-[168px] rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
          >
            <For each={props.agents} keyed={(agent) => agent.name}>
              {(agent) => {
                const agentInfo = createMemo(() => findAgent(props.agentCatalog, agent().name));
                return (
                  <div class="flex items-center justify-between gap-3 rounded-md px-2 py-1 text-xs text-[var(--console-text)]">
                    <span class="flex min-w-0 items-center gap-1.5">
                      <Show when={agentInfo()?.icon}>
                        {(icon) => (
                          <AgentIcon
                            icon={icon()}
                            iconColored={agentInfo()?.iconColored}
                            alt=""
                            class="size-3.5 shrink-0 object-contain"
                          />
                        )}
                      </Show>
                      <span class="truncate">{agentInfo()?.displayName ?? agent().name}</span>
                    </span>
                    <span class="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                      {formatNumber(agent().sessions)}
                    </span>
                  </div>
                );
              }}
            </For>
          </div>
        </Portal>
      </Show>
    </>
  );
}

function ProjectAgents(props: {
  agents: ApiProjectAgentStat[];
  agentCatalog: AgentCatalog;
}): JSX.Element {
  const visible = createMemo(() => props.agents.slice(0, 4));
  const hidden = createMemo(() => props.agents.slice(4));

  return (
    <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
      <For each={visible()} keyed={(agent) => agent.name}>
        {(agent) => {
          const agentInfo = createMemo(() => findAgent(props.agentCatalog, agent().name));
          const label = () => `${agentInfo()?.displayName ?? agent().name} · ${agent().sessions}`;
          return (
            <span title={label()} class="inline-flex items-center gap-1">
              <Show when={agentInfo()?.icon}>
                {(icon) => (
                  <AgentIcon
                    icon={icon()}
                    iconColored={agentInfo()?.iconColored}
                    alt=""
                    class="size-3.5 object-contain"
                  />
                )}
              </Show>
              <span class="sr-only">{label()}</span>
              <span aria-hidden="true" class="console-mono text-[11px] text-[var(--console-muted)]">
                {agent().sessions}
              </span>
            </span>
          );
        }}
      </For>
      <Show when={hidden().length > 0}>
        <HiddenAgentsPopover agents={hidden()} agentCatalog={props.agentCatalog} />
      </Show>
    </div>
  );
}

export function ProjectsOverview(props: {
  window: AppConfig["window"] | null;
  agentCatalog: AgentCatalog;
  loading: boolean;
  error: string | null;
  onRetry: () => void;
}): JSX.Element {
  const [searchParams, setSearchParams] = useUrlSearchParams();
  const location = useLocation<{ projectCursors?: unknown }>();
  const previousCursors = createMemo(() => {
    const savedCursors: unknown = location.state?.projectCursors;
    return Array.isArray(savedCursors) && savedCursors.every((value) => typeof value === "string")
      ? savedCursors
      : undefined;
  });
  const sort = createMemo(() => parseProjectSort(searchParams().get("sort")));
  const sourceNodeId = createMemo(() => searchParams().get("sourceNodeId") || undefined);
  const cursor = createMemo(() => searchParams().get("cursor") || undefined);
  const urlPageNumber = createMemo(() => {
    const parsedPage = Number.parseInt(searchParams().get("page") ?? "", 10);
    return cursor() && Number.isInteger(parsedPage) && parsedPage > 1 ? parsedPage : undefined;
  });

  const handleSortChange = (nextSort: ProjectSort) => {
    setSearchParams((current) => {
      const updated = new URLSearchParams(current);
      if (nextSort === "latest") updated.delete("sort");
      else updated.set("sort", nextSort);
      updated.delete("page");
      updated.delete("cursor");
      return updated;
    });
  };

  const handleSourceNodeChange = (nextSourceNodeId?: string) => {
    setSearchParams((current) => {
      const updated = new URLSearchParams(current);
      if (nextSourceNodeId) updated.set("sourceNodeId", nextSourceNodeId);
      else updated.delete("sourceNodeId");
      updated.delete("page");
      updated.delete("cursor");
      return updated;
    });
  };

  const handleNavigatePage = (next: ProjectPageLocation, options?: { replace?: boolean }) => {
    setSearchParams(
      (current) => {
        const updated = new URLSearchParams(current);
        if (next.cursor) {
          updated.set("page", String(next.pageNumber));
          updated.set("cursor", next.cursor);
        } else {
          updated.delete("page");
          updated.delete("cursor");
        }
        return updated;
      },
      { replace: options?.replace, state: { projectCursors: next.previousCursors } },
    );
  };

  const currentWindowKey = createMemo(() => windowParamKey(props.window));
  let previousWindowKey: string | null = null;
  let initializedWindowKey = false;
  createEffect(
    () => ({
      windowKey: currentWindowKey(),
      hasPagination: searchParams().has("cursor") || searchParams().has("page"),
    }),
    ({ windowKey, hasPagination }) => {
      if (!initializedWindowKey) {
        initializedWindowKey = true;
        previousWindowKey = windowKey;
        return;
      }
      if (windowKey === null) return;
      if (previousWindowKey !== null && previousWindowKey !== windowKey && hasPagination) {
        setSearchParams(
          (current) => {
            const updated = new URLSearchParams(current);
            updated.delete("page");
            updated.delete("cursor");
            return updated;
          },
          { replace: true },
        );
      }
      previousWindowKey = windowKey;
    },
  );

  const paginationControl = createMemo<ProjectPaginationControl>(() => ({
    cursor: cursor(),
    pageNumber: urlPageNumber(),
    previousCursors: previousCursors(),
    onNavigate: handleNavigatePage,
  }));
  const pagination = useProjectPagination(
    () => props.window,
    sourceNodeId,
    sort,
    paginationControl,
  );
  const currentError = () => pagination.error ?? props.error;
  const retry = () => {
    if (pagination.error) void pagination.retry();
    else props.onRetry();
  };
  const projects = createMemo(() => pagination.page?.projects.slice(0, 250) ?? []);
  const isEmptyAllSources = createMemo(() =>
    Boolean(pagination.page && pagination.page.summary.projects === 0 && !sourceNodeId()),
  );

  return (
    <Switch>
      <Match when={!pagination.page}>
        <div class="mx-auto max-w-6xl space-y-4">
          <SourceFilter value={sourceNodeId()} onChange={handleSourceNodeChange} />
          <Show
            when={currentError()}
            fallback={
              <div class="space-y-4">
                <span class="sr-only">{t("Loading projects...")}</span>
                <Panel aria-hidden="true" class="grid grid-cols-3 overflow-hidden">
                  <For each={SUMMARY_SKELETON_SLOTS}>
                    {(slot) => (
                      <div
                        class={
                          slot > 0
                            ? "border-l border-[var(--console-border)] px-5 py-4"
                            : "px-5 py-4"
                        }
                      >
                        <div class="skeleton-shimmer h-3 w-16 rounded-sm" />
                        <div class="skeleton-shimmer mt-2 h-7 w-24 rounded-sm" />
                      </div>
                    )}
                  </For>
                </Panel>
                <Panel aria-hidden="true" class="overflow-hidden">
                  <For each={TABLE_SKELETON_ROWS}>
                    {() => (
                      <div class="flex items-center justify-between gap-4 border-b border-[var(--console-border)] px-4 py-3 last:border-b-0">
                        <div class="skeleton-shimmer h-4 w-2/5 rounded-sm" />
                        <div class="skeleton-shimmer h-3.5 w-16 rounded-sm" />
                        <div class="skeleton-shimmer h-3.5 w-14 rounded-sm" />
                        <div class="skeleton-shimmer h-3.5 w-16 rounded-sm" />
                      </div>
                    )}
                  </For>
                </Panel>
              </div>
            }
          >
            {(err) => (
              <ResourceLoadFailure
                title={t("Couldn't load projects.")}
                message={err()}
                onRetry={retry}
              />
            )}
          </Show>
        </div>
      </Match>

      <Match when={isEmptyAllSources() ? currentError() : null}>
        {(err) => (
          <div class="mx-auto max-w-6xl">
            <ResourceLoadFailure
              title={t("Couldn't load projects.")}
              message={err()}
              onRetry={retry}
            />
          </div>
        )}
      </Match>

      <Match when={isEmptyAllSources() && (props.loading || pagination.loading)}>
        <Panel class="mx-auto max-w-6xl p-6 text-sm text-[var(--console-muted)]">
          {t("Loading projects...")}
        </Panel>
      </Match>

      <Match when={isEmptyAllSources()}>
        <Panel class="mx-auto max-w-6xl p-4">
          <EmptyState variant="wireframe" title={t("No projects found")}>
            <p class="max-w-sm leading-5">
              {t("Projects with sessions in the selected time range will appear here.")}
            </p>
            <Show when={Boolean(props.window && props.window.days !== 0)}>
              <button
                type="button"
                onClick={() =>
                  setSearchParams((current) => {
                    const updated = new URLSearchParams(current);
                    updated.set("range", "all");
                    updated.delete("from");
                    updated.delete("to");
                    updated.delete("page");
                    updated.delete("cursor");
                    return updated;
                  })
                }
                class={`${BUTTON_OUTLINE_CLASS} mt-1`}
              >
                {t("Show all time")}
              </button>
            </Show>
          </EmptyState>
        </Panel>
      </Match>

      <Match when={pagination.page}>
        {(page) => (
          <div class="mx-auto max-w-6xl space-y-4">
            <SourceFilter value={sourceNodeId()} onChange={handleSourceNodeChange} />
            <Show when={currentError()}>
              {(err) => (
                <ResourceLoadFailure
                  title={t("Couldn't refresh projects.")}
                  message={err()}
                  onRetry={retry}
                />
              )}
            </Show>
            <ProjectsSummaryStrip
              sessions={page().summary.sessions}
              tokens={page().summary.tokens}
              cost={page().summary.cost}
            />

            <div class="flex flex-wrap items-center justify-end gap-2">
              <SegmentedControl
                size="sm"
                ariaLabel={t("Sort projects")}
                value={sort()}
                onChange={handleSortChange}
                options={[
                  { value: "latest", label: t("Latest Activity") },
                  { value: "sessions", label: t("Sessions") },
                  { value: "cost", label: t("Cost") },
                ]}
              />
            </div>

            <Panel class="overflow-clip">
              <StickyHorizontalScroll viewportClassName="overflow-hidden md:overflow-x-auto">
                <table class="block w-full text-left text-xs md:table md:min-w-[780px] md:table-fixed">
                  <caption class="sr-only">{t("Projects")}</caption>
                  <colgroup class="hidden md:table-column-group">
                    <col />
                    <col class="w-[140px] lg:w-[22%]" />
                    <col class="w-[84px]" />
                    <col class="w-[88px]" />
                    <col class="w-[96px]" />
                    <col class="w-[124px]" />
                  </colgroup>
                  <thead class="hidden md:table-header-group">
                    <tr class="border-b border-[var(--console-border)] text-[11px] text-[var(--console-muted)]">
                      <th scope="col" class="px-4 py-2.5 font-normal">
                        {t("Project")}
                      </th>
                      <th scope="col" class="px-3 py-2.5 font-normal">
                        {t("Agents")}
                      </th>
                      <th scope="col" class="px-3 py-2.5 text-right font-normal">
                        {t("Sessions")}
                      </th>
                      <th scope="col" class="px-3 py-2.5 text-right font-normal">
                        {t("Tokens")}
                      </th>
                      <th scope="col" class="px-3 py-2.5 text-right font-normal">
                        {t("Cost")}
                      </th>
                      <th scope="col" class="px-4 py-2.5 font-normal">
                        {t("Latest Activity")}
                      </th>
                    </tr>
                  </thead>
                  <OverflowTooltipGroup>
                    <tbody class="block md:table-row-group">
                      <For
                        each={projects()}
                        keyed={(project) => `${project.identityKind}:${project.identityKey}`}
                      >
                        {(project) => {
                          const projectTo = () => {
                            const current = project();
                            const basePath = getProjectPath({
                              kind: current.identityKind,
                              key: current.identityKey,
                            });
                            const nodeId = sourceNodeId();
                            return nodeId
                              ? `${basePath}?sourceNodeId=${encodeURIComponent(nodeId)}`
                              : basePath;
                          };

                          return (
                            <tr class="grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-2.5 gap-y-1.5 border-b border-[var(--console-border)] px-3.5 py-3 last:border-b-0 hover:bg-[var(--console-surface-muted)] md:table-row md:p-0">
                              <th
                                scope="row"
                                class="col-span-3 block max-w-none min-w-0 p-0 text-left font-normal md:table-cell md:max-w-0 md:px-4 md:py-2.5"
                              >
                                <div class="flex items-baseline justify-between gap-2">
                                  <OverflowTooltip
                                    text={project().displayName}
                                    class="min-w-0 flex-1"
                                  >
                                    <Link
                                      to={projectTo()}
                                      class="block min-w-0 flex-1 truncate text-[13.5px] font-medium text-[var(--console-text)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none md:text-[13px]"
                                    >
                                      {project().displayName}
                                    </Link>
                                  </OverflowTooltip>
                                  <span class="console-mono shrink-0 text-[11px] text-[var(--console-muted)] md:hidden">
                                    {formatRelativeTime(project().lastActivity)}
                                  </span>
                                </div>
                                <OverflowTooltip text={project().identityKey} class="block w-full">
                                  <SmartMiddleText
                                    value={project().identityKey}
                                    mode="path"
                                    trailingSegments={2}
                                    class="console-mono text-[11px] text-[var(--console-muted)]"
                                  />
                                </OverflowTooltip>
                              </th>
                              <td class="block p-0 md:table-cell md:px-3 md:py-2.5">
                                <ProjectAgents
                                  agents={project().agentStats}
                                  agentCatalog={props.agentCatalog}
                                />
                              </td>
                              <td class="console-mono block p-0 text-right text-[11.5px] text-[var(--console-text)] md:table-cell md:px-3 md:py-2.5 md:text-xs">
                                {formatNumber(project().sessionCount)}
                              </td>
                              <td class="console-mono hidden px-3 py-2.5 text-right text-[var(--console-text)] md:table-cell">
                                {formatCompact(project().tokens)}
                              </td>
                              <td class="console-mono block p-0 text-right text-[11.5px] font-medium text-[var(--console-text)] md:table-cell md:px-3 md:py-2.5 md:text-xs md:font-normal">
                                {formatMoney(project().cost)}
                              </td>
                              <td class="console-mono hidden px-4 py-2.5 whitespace-nowrap text-[var(--console-muted)] md:table-cell">
                                {formatRelativeTime(project().lastActivity)}
                              </td>
                            </tr>
                          );
                        }}
                      </For>
                    </tbody>
                  </OverflowTooltipGroup>
                </table>
              </StickyHorizontalScroll>
            </Panel>

            <div class="flex items-center justify-between gap-3 text-xs text-[var(--console-muted)]">
              <span class="tabular-nums">
                {t("Page {0} · {1} shown", [
                  pagination.pageNumber,
                  formatNumber(projects().length),
                ])}
              </span>
              <div class="flex items-center gap-2">
                <button
                  type="button"
                  disabled={!pagination.canPrevious}
                  onClick={() => pagination.previous()}
                  class={PAGER_BUTTON_CLASS}
                >
                  {t("Previous")}
                </button>
                <button
                  type="button"
                  disabled={!pagination.canNext}
                  onClick={() => pagination.next()}
                  class={PAGER_BUTTON_CLASS}
                >
                  {t("Next")}
                </button>
              </div>
            </div>
          </div>
        )}
      </Match>
    </Switch>
  );
}

function ProjectHero(props: {
  project: ApiProjectGroup;
  agentCatalog: AgentCatalog;
  activeAgent?: string;
  onChangeAgent: (agent?: string) => void;
  sourceNodeId?: string;
  onChangeSourceNode: (sourceNodeId?: string) => void;
}): JSX.Element {
  const chipClass = (active: boolean) =>
    cn(
      "motion-hover inline-flex h-8 items-center gap-1.5 rounded-full border px-3.5 text-[13px] font-medium whitespace-nowrap focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
      active
        ? "border-[var(--brand-line)] bg-[var(--brand-soft)] text-[var(--brand)]"
        : "border-[var(--console-border-strong)] text-[var(--console-text)] hover:bg-[var(--console-surface-muted)]",
    );

  return (
    <div class="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
      <div class="flex min-w-0 flex-col gap-1">
        <h1 class="console-display min-w-0 text-2xl leading-tight font-light break-words text-[var(--console-text)] sm:text-[28px]">
          {props.project.displayName}
        </h1>
        <p class="console-mono mt-1 break-all text-xs text-[var(--console-muted)]">
          {props.project.identityKey}
        </p>
      </div>
      <div class="flex min-w-0 max-w-full flex-wrap items-center gap-2">
        <SourceFilter
          value={props.sourceNodeId}
          onChange={(next) => props.onChangeSourceNode(next)}
        />
        <ScrollFadeStrip
          ariaLabel={t("Filter by agent")}
          activeKey={props.activeAgent ?? "__all__"}
          class="min-w-0 max-w-full"
        >
          <button
            type="button"
            aria-pressed={!props.activeAgent ? "true" : "false"}
            onClick={() => props.onChangeAgent(undefined)}
            class={chipClass(!props.activeAgent)}
          >
            {t("All agents")}
          </button>
          <For each={props.project.agentStats} keyed={(agent) => agent.name}>
            {(agent) => {
              const agentInfo = createMemo(() => findAgent(props.agentCatalog, agent().name));
              const active = () => props.activeAgent === agent().name;
              return (
                <button
                  type="button"
                  aria-pressed={active() ? "true" : "false"}
                  onClick={() => props.onChangeAgent(active() ? undefined : agent().name)}
                  class={chipClass(active())}
                >
                  <Show when={agentInfo()?.icon}>
                    {(icon) => (
                      <AgentIcon
                        icon={icon()}
                        iconColored={agentInfo()?.iconColored}
                        alt=""
                        class="size-3.5 object-contain"
                      />
                    )}
                  </Show>
                  {agentInfo()?.displayName ?? agent().name}
                  <span class="console-mono text-[var(--console-muted)]">{agent().sessions}</span>
                </button>
              );
            }}
          </For>
        </ScrollFadeStrip>
      </div>
    </div>
  );
}

export function ProjectDashboardView(props: {
  project: ApiProjectGroup | null;
  loading: boolean;
  error: string | null;
  onRetry: () => void;
  agentCatalog: AgentCatalog;
  projectKey: string;
  sessions: IndexedSession[];
  activeAgent?: string;
  onChangeAgent: (agent?: string) => void;
  onSelectModel?: (model: string, scope: DashboardFilters) => void;
  timeWindow: AppConfig["window"] | null;
  rangePreset: TimeWindowPreset;
}): JSX.Element {
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useUrlSearchParams();
  const sourceNodeId = createMemo(() => searchParams().get("sourceNodeId") || undefined);

  const handleSourceNodeChange = (nextSourceNodeId?: string) => {
    setSearchParams(
      (current) => {
        const updated = new URLSearchParams(current);
        if (nextSourceNodeId) updated.set("sourceNodeId", nextSourceNodeId);
        else updated.delete("sourceNodeId");
        return updated;
      },
      { replace: true },
    );
  };

  const scopedIdentity = createMemo(() => {
    const nodeId = sourceNodeId();
    const project = props.project;
    return nodeId && project ? { kind: project.identityKind, key: project.identityKey } : null;
  });

  const scopedProject = useProjectLookup(
    () => props.timeWindow,
    scopedIdentity,
    () => EMPTY_PROJECTS,
    sourceNodeId,
  );

  const scopedSessions = createMemo(() => {
    const agent = props.activeAgent;
    const nodeId = sourceNodeId();
    return props.sessions.filter((session) => {
      if (agent && session.reference.agentName !== agent) return false;
      if (nodeId && (session.reference.sourceNodeId ?? "local") !== nodeId) {
        return false;
      }
      return true;
    });
  });

  return (
    <Switch>
      <Match when={props.loading}>
        <div class="mx-auto flex max-w-6xl flex-col gap-5">
          <span class="sr-only">{t("Loading project...")}</span>
          <div aria-hidden="true" class="space-y-2">
            <div class="skeleton-shimmer h-7 w-56 rounded-sm" />
            <div class="skeleton-shimmer h-3.5 w-80 max-w-full rounded-sm" />
          </div>
          <OverviewProjectKpisSkeleton />
          <Panel aria-hidden="true" class="space-y-3 p-5">
            <div class="skeleton-shimmer h-4 w-32 rounded-sm" />
            <div class="skeleton-shimmer h-12 w-full rounded-sm" />
            <div class="skeleton-shimmer h-12 w-full rounded-sm" />
            <div class="skeleton-shimmer h-12 w-full rounded-sm" />
          </Panel>
        </div>
      </Match>

      <Match when={props.error}>
        {(err) => (
          <div class="mx-auto max-w-4xl">
            <ResourceLoadFailure
              title={t("Couldn't load project.")}
              message={err()}
              onRetry={() => props.onRetry()}
            />
          </div>
        )}
      </Match>

      <Match when={!props.project}>
        <Panel class="mx-auto max-w-4xl p-6">
          <h2 class="console-display text-[15px] font-semibold text-[var(--console-text)]">
            {t("Project Not Found")}
          </h2>
          <p class="console-mono mt-2 break-all text-xs text-[var(--console-muted)]">
            {props.projectKey}
          </p>
          <Link
            to="/projects"
            class="console-mono mt-4 inline-flex rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-2 py-1 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            {t("Back to Projects")}
          </Link>
        </Panel>
      </Match>

      <Match when={props.project}>
        {(project) => (
          <div class="mx-auto max-w-6xl space-y-5">
            <ProjectHero
              project={
                sourceNodeId()
                  ? { ...project(), agentStats: scopedProject.project?.agentStats ?? [] }
                  : project()
              }
              agentCatalog={props.agentCatalog}
              activeAgent={props.activeAgent}
              onChangeAgent={(agent) => props.onChangeAgent(agent)}
              sourceNodeId={sourceNodeId()}
              onChangeSourceNode={handleSourceNodeChange}
            />

            <Show when={scopedProject.error}>
              {(err) => (
                <ResourceLoadFailure
                  title={t("Couldn't load project.")}
                  message={err()}
                  onRetry={() => void scopedProject.retry()}
                />
              )}
            </Show>

            <Show when={`${project().identityKind}:${project().identityKey}`} keyed>
              <OverviewScreen
                project={{ kind: project().identityKind, key: project().identityKey }}
                agent={props.activeAgent}
                onAgentChange={(agent) => props.onChangeAgent(agent)}
                sourceNodeId={sourceNodeId()}
                onSourceNodeChange={handleSourceNodeChange}
                onSelectModel={props.onSelectModel}
                window={props.timeWindow}
                agentCatalog={props.agentCatalog}
                rangePreset={props.rangePreset}
              >
                <Show
                  when={`${project().identityKind}:${project().identityKey}:${props.activeAgent ?? "all"}:${sourceNodeId() ?? "all"}`}
                  keyed
                >
                  <ProjectTimeline
                    sessions={scopedSessions()}
                    projectName={project().displayName}
                    agentCatalog={props.agentCatalog}
                    onOpenSession={(reference) => navigate(sessionRoutePath(reference))}
                  />
                </Show>
              </OverviewScreen>
            </Show>
          </div>
        )}
      </Match>
    </Switch>
  );
}
