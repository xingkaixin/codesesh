import { useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useLocale } from "../hooks/useLocale";
import { usePopoverDialog } from "../hooks/usePopoverDialog";
import { t } from "../i18n/translate";
import { Link, useLocation, useNavigate, useSearchParams } from "react-router-dom";
import type { ApiProjectAgentStat, ApiProjectGroup, AppConfig } from "@codesesh/contract";
import {
  useProjectPagination,
  useProjectLookup,
  type ProjectPageLocation,
} from "../hooks/useProjects";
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
import { sessionRoutePath, type IndexedSession } from "../lib/session-indexes";
import type { TimeWindowPreset } from "../lib/time-window";
import { AgentIcon } from "./AgentIcon";
import { OverviewScreen } from "./overview/OverviewScreen";
import { OverviewProjectKpisSkeleton } from "./overview/OverviewSkeleton";
import { ProjectTimeline } from "./project-timeline/ProjectTimeline";
import { ResourceLoadFailure } from "./ResourceLoadFailure";
import { BUTTON_OUTLINE_CLASS } from "./ui/dialog-styles";
import { EmptyState } from "./ui/empty-state";
import { Panel } from "./ui/panel";
import { StickyHorizontalScroll } from "./ui/scroll-area";
import { OverflowTooltip, OverflowTooltipGroup } from "./ui/overflow-tooltip";
import { ScrollFadeStrip } from "./ui/scroll-fade-strip";
import { SegmentedControl } from "./ui/segmented-control";
import { SmartMiddleText } from "./ui/smart-middle-text";
import { cn } from "../lib/utils";
import { SourceFilter } from "./nodes/SourceFilter";

function parseProjectSort(raw: string | null): ProjectSort {
  return raw === "sessions" || raw === "cost" ? raw : "latest";
}

function windowParamKey(window: AppConfig["window"] | null): string | null {
  if (!window) return null;
  return `${window.days ?? ""}:${window.from ?? ""}:${window.to ?? ""}`;
}

const PAGER_BUTTON_CLASS =
  "rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1 text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-40";

function SummaryMetric({
  label,
  value,
  compactValue,
  exactValue,
  compact,
  className,
}: {
  label: string;
  value: string;
  compactValue?: string;
  exactValue?: string;
  compact: boolean;
  className?: string;
}) {
  const displayValue = compact && compactValue ? compactValue : value;
  const tooltipText = exactValue ?? (displayValue !== value ? value : undefined);
  return (
    <div
      data-summary-metric=""
      className={cn(
        "relative flex min-w-0 flex-col gap-0.5 overflow-hidden border-[var(--console-border)] px-3 py-3 sm:gap-1 sm:px-5 sm:py-4",
        className,
      )}
    >
      <span className="text-[11px] text-[var(--console-muted)] sm:text-xs">{label}</span>
      {/* Off-flow ruler keeps the full value's intrinsic width measurable even while compact is active. */}
      <span
        aria-hidden="true"
        data-metric-full=""
        className="console-mono pointer-events-none invisible absolute text-[26px] leading-tight font-light whitespace-nowrap @max-[560px]/projects-summary:text-xl @max-[420px]/projects-summary:text-lg @max-[360px]/projects-summary:text-base"
      >
        {value}
      </span>
      <OverflowTooltip text={tooltipText} always={Boolean(tooltipText)}>
        <span className="console-mono text-[26px] leading-tight font-light whitespace-nowrap text-[var(--console-text)] @max-[560px]/projects-summary:text-xl @max-[420px]/projects-summary:text-lg @max-[360px]/projects-summary:text-base">
          {displayValue}
        </span>
      </OverflowTooltip>
    </div>
  );
}

function ProjectsSummaryStrip({
  sessions,
  tokens,
  cost,
}: {
  sessions: number;
  tokens: number;
  cost: number;
}) {
  const stripRef = useRef<HTMLDivElement>(null);
  const [compact, setCompact] = useState(false);

  const sessionsText = formatNumber(sessions);
  const tokensText = formatCompact(tokens);
  const costText = formatMoney(cost);

  useLayoutEffect(() => {
    const strip = stripRef.current;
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
  }, [costText, sessionsText, tokensText]);

  return (
    <div ref={stripRef}>
      <Panel className="@container/projects-summary grid grid-cols-3 overflow-hidden">
        <SummaryMetric
          label={t("Sessions")}
          value={sessionsText}
          compactValue={formatCompact(sessions)}
          compact={compact}
        />
        <SummaryMetric
          label={t("Tokens")}
          value={tokensText}
          exactValue={formatNumber(tokens)}
          compact={compact}
          className="border-l"
        />
        <SummaryMetric
          label={t("Total Cost")}
          value={costText}
          compactValue={formatUsdCompact(cost)}
          compact={compact}
          className="border-l"
        />
      </Panel>
    </div>
  );
}

function HiddenAgentsPopover({
  agents,
  agentCatalog,
}: {
  agents: ApiProjectAgentStat[];
  agentCatalog: AgentCatalog;
}) {
  const [open, setOpen] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popupRef = useRef<HTMLDivElement>(null);
  const popupId = useId();

  const closePopup = useCallback((restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      queueMicrotask(() => triggerRef.current?.focus());
    }
  }, []);

  usePopoverDialog(open, triggerRef, popupRef, closePopup);

  useLayoutEffect(() => {
    if (!open) return;
    const trigger = triggerRef.current;
    const popup = popupRef.current;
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
  }, [closePopup, open]);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-label={t("More agents")}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? popupId : undefined}
        onClick={() => setOpen((current) => !current)}
        className="console-mono inline-flex h-[18px] items-center rounded-full border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-1.5 text-[10px] font-medium text-[var(--console-text-secondary)] motion-hover hover:border-[var(--brand-line)] hover:bg-[var(--brand-soft)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        +{agents.length}
      </button>
      {open && typeof document !== "undefined"
        ? createPortal(
            <div
              ref={popupRef}
              id={popupId}
              role="dialog"
              aria-label={t("More agents")}
              tabIndex={-1}
              style={{ position: "fixed", top: 0, left: 0 }}
              className="motion-menu z-50 min-w-[168px] rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
            >
              {agents.map((agent) => {
                const agentInfo = findAgent(agentCatalog, agent.name);
                return (
                  <div
                    key={agent.name}
                    className="flex items-center justify-between gap-3 rounded-md px-2 py-1 text-xs text-[var(--console-text)]"
                  >
                    <span className="flex min-w-0 items-center gap-1.5">
                      {agentInfo?.icon ? (
                        <AgentIcon
                          icon={agentInfo.icon}
                          iconColored={agentInfo.iconColored}
                          alt=""
                          className="size-3.5 shrink-0 object-contain"
                        />
                      ) : null}
                      <span className="truncate">{agentInfo?.displayName ?? agent.name}</span>
                    </span>
                    <span className="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                      {formatNumber(agent.sessions)}
                    </span>
                  </div>
                );
              })}
            </div>,
            document.body,
          )
        : null}
    </>
  );
}

function ProjectAgents({
  agents,
  agentCatalog,
}: {
  agents: ApiProjectAgentStat[];
  agentCatalog: AgentCatalog;
}) {
  const visible = agents.slice(0, 4);
  const hidden = agents.slice(4);
  return (
    <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
      {visible.map((agent) => {
        const agentInfo = findAgent(agentCatalog, agent.name);
        const label = `${agentInfo?.displayName ?? agent.name} · ${agent.sessions}`;
        return (
          <span key={agent.name} title={label} className="inline-flex items-center gap-1">
            {agentInfo?.icon ? (
              <AgentIcon
                icon={agentInfo.icon}
                iconColored={agentInfo.iconColored}
                alt=""
                className="size-3.5 object-contain"
              />
            ) : null}
            <span className="sr-only">{label}</span>
            <span aria-hidden className="console-mono text-[11px] text-[var(--console-muted)]">
              {agent.sessions}
            </span>
          </span>
        );
      })}
      {hidden.length > 0 ? (
        <HiddenAgentsPopover agents={hidden} agentCatalog={agentCatalog} />
      ) : null}
    </div>
  );
}

export function ProjectsOverview({
  window,
  agentCatalog,
  loading,
  error,
  onRetry,
}: {
  window: AppConfig["window"] | null;
  agentCatalog: AgentCatalog;
  loading: boolean;
  error: string | null;
  onRetry: () => void;
}) {
  useLocale();

  const [searchParams, setSearchParams] = useSearchParams();
  const location = useLocation();
  const savedCursors: unknown = location.state?.projectCursors;
  const previousCursors =
    Array.isArray(savedCursors) && savedCursors.every((value) => typeof value === "string")
      ? savedCursors
      : undefined;
  const sort = parseProjectSort(searchParams.get("sort"));
  const sourceNodeId = searchParams.get("sourceNodeId") || undefined;
  const cursor = searchParams.get("cursor") || undefined;
  const parsedPage = Number.parseInt(searchParams.get("page") ?? "", 10);
  const urlPageNumber =
    cursor && Number.isInteger(parsedPage) && parsedPage > 1 ? parsedPage : undefined;

  const handleSortChange = useCallback(
    (nextSort: ProjectSort) => {
      setSearchParams((current) => {
        const updated = new URLSearchParams(current);
        if (nextSort === "latest") updated.delete("sort");
        else updated.set("sort", nextSort);
        updated.delete("page");
        updated.delete("cursor");
        return updated;
      });
    },
    [setSearchParams],
  );

  const handleSourceNodeChange = useCallback(
    (nextSourceNodeId?: string) => {
      setSearchParams((current) => {
        const updated = new URLSearchParams(current);
        if (nextSourceNodeId) updated.set("sourceNodeId", nextSourceNodeId);
        else updated.delete("sourceNodeId");
        updated.delete("page");
        updated.delete("cursor");
        return updated;
      });
    },
    [setSearchParams],
  );

  const handleNavigatePage = useCallback(
    (next: ProjectPageLocation, options?: { replace?: boolean }) => {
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
    },
    [setSearchParams],
  );

  const currentWindowKey = windowParamKey(window);
  const previousWindowKeyRef = useRef<string | null>(currentWindowKey);
  useEffect(() => {
    if (currentWindowKey === null) return;
    if (
      previousWindowKeyRef.current !== null &&
      previousWindowKeyRef.current !== currentWindowKey &&
      (searchParams.has("cursor") || searchParams.has("page"))
    ) {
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
    previousWindowKeyRef.current = currentWindowKey;
  }, [currentWindowKey, searchParams, setSearchParams]);

  const paginationControl = useMemo(
    () => ({
      cursor,
      pageNumber: urlPageNumber,
      previousCursors,
      onNavigate: handleNavigatePage,
    }),
    [cursor, handleNavigatePage, previousCursors, urlPageNumber],
  );
  const pagination = useProjectPagination(window, sourceNodeId, sort, paginationControl);
  const page = pagination.page;
  const currentError = pagination.error ?? error;
  const retry = pagination.error ? () => void pagination.retry() : onRetry;

  if (!page)
    return (
      <div className="mx-auto max-w-6xl space-y-4">
        <SourceFilter value={sourceNodeId} onChange={handleSourceNodeChange} />
        {currentError ? (
          <ResourceLoadFailure
            title={t("Couldn't load projects.")}
            message={currentError}
            onRetry={retry}
          />
        ) : (
          <div className="space-y-4">
            <span className="sr-only">{t("Loading projects...")}</span>
            <Panel aria-hidden="true" className="grid grid-cols-3 overflow-hidden">
              {[0, 1, 2].map((slot) => (
                <div
                  key={slot}
                  className={
                    slot > 0 ? "border-l border-[var(--console-border)] px-5 py-4" : "px-5 py-4"
                  }
                >
                  <div className="skeleton-shimmer h-3 w-16 rounded-sm" />
                  <div className="skeleton-shimmer mt-2 h-7 w-24 rounded-sm" />
                </div>
              ))}
            </Panel>
            <Panel aria-hidden="true" className="overflow-hidden">
              {Array.from({ length: 6 }, (_, index) => (
                <div
                  key={index}
                  className="flex items-center justify-between gap-4 border-b border-[var(--console-border)] px-4 py-3 last:border-b-0"
                >
                  <div className="skeleton-shimmer h-4 w-2/5 rounded-sm" />
                  <div className="skeleton-shimmer h-3.5 w-16 rounded-sm" />
                  <div className="skeleton-shimmer h-3.5 w-14 rounded-sm" />
                  <div className="skeleton-shimmer h-3.5 w-16 rounded-sm" />
                </div>
              ))}
            </Panel>
          </div>
        )}
      </div>
    );
  const projects = page.projects.slice(0, 250);
  if (page.summary.projects === 0 && !sourceNodeId) {
    if (currentError) {
      return (
        <div className="mx-auto max-w-6xl">
          <ResourceLoadFailure
            title={t("Couldn't load projects.")}
            message={currentError}
            onRetry={retry}
          />
        </div>
      );
    }
    if (loading || pagination.loading) {
      return (
        <Panel className="mx-auto max-w-6xl p-6 text-sm text-[var(--console-muted)]">
          {t("Loading projects...")}
        </Panel>
      );
    }
    const isBoundedRange = Boolean(window && window.days !== 0);
    return (
      <Panel className="mx-auto max-w-6xl p-4">
        <EmptyState variant="wireframe" title={t("No projects found")}>
          <p className="max-w-sm leading-5">
            {t("Projects with sessions in the selected time range will appear here.")}
          </p>
          {isBoundedRange ? (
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
              className={`${BUTTON_OUTLINE_CLASS} mt-1`}
            >
              {t("Show all time")}
            </button>
          ) : null}
        </EmptyState>
      </Panel>
    );
  }

  return (
    <div className="mx-auto max-w-6xl space-y-4">
      <SourceFilter value={sourceNodeId} onChange={handleSourceNodeChange} />
      {currentError ? (
        <ResourceLoadFailure
          title={t("Couldn't refresh projects.")}
          message={currentError}
          onRetry={retry}
        />
      ) : null}
      <ProjectsSummaryStrip
        sessions={page.summary.sessions}
        tokens={page.summary.tokens}
        cost={page.summary.cost}
      />

      <div className="flex flex-wrap items-center justify-end gap-2">
        <SegmentedControl
          size="sm"
          ariaLabel={t("Sort projects")}
          value={sort}
          onChange={handleSortChange}
          options={[
            { value: "latest", label: t("Latest Activity") },
            { value: "sessions", label: t("Sessions") },
            { value: "cost", label: t("Cost") },
          ]}
        />
      </div>

      <Panel className="overflow-clip">
        <StickyHorizontalScroll viewportClassName="overflow-hidden md:overflow-x-auto">
          <table className="block w-full text-left text-xs md:table md:min-w-[780px] md:table-fixed">
            <caption className="sr-only">{t("Projects")}</caption>
            <colgroup className="hidden md:table-column-group">
              <col />
              <col className="w-[140px] lg:w-[22%]" />
              <col className="w-[84px]" />
              <col className="w-[88px]" />
              <col className="w-[96px]" />
              <col className="w-[124px]" />
            </colgroup>
            <thead className="hidden md:table-header-group">
              <tr className="border-b border-[var(--console-border)] text-[11px] text-[var(--console-muted)]">
                <th scope="col" className="px-4 py-2.5 font-normal">
                  {t("Project")}
                </th>
                <th scope="col" className="px-3 py-2.5 font-normal">
                  {t("Agents")}
                </th>
                <th scope="col" className="px-3 py-2.5 text-right font-normal">
                  {t("Sessions")}
                </th>
                <th scope="col" className="px-3 py-2.5 text-right font-normal">
                  {t("Tokens")}
                </th>
                <th scope="col" className="px-3 py-2.5 text-right font-normal">
                  {t("Cost")}
                </th>
                <th scope="col" className="px-4 py-2.5 font-normal">
                  {t("Latest Activity")}
                </th>
              </tr>
            </thead>
            <OverflowTooltipGroup>
              <tbody className="block md:table-row-group">
                {projects.map((project) => {
                  const basePath = getProjectPath({
                    kind: project.identityKind,
                    key: project.identityKey,
                  });
                  const projectTo = sourceNodeId
                    ? `${basePath}?sourceNodeId=${encodeURIComponent(sourceNodeId)}`
                    : basePath;
                  return (
                    <tr
                      key={`${project.identityKind}:${project.identityKey}`}
                      className="grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-2.5 gap-y-1.5 border-b border-[var(--console-border)] px-3.5 py-3 last:border-b-0 hover:bg-[var(--console-surface-muted)] md:table-row md:p-0"
                    >
                      <th
                        scope="row"
                        className="col-span-3 block max-w-none min-w-0 p-0 text-left font-normal md:table-cell md:max-w-0 md:px-4 md:py-2.5"
                      >
                        <div className="flex items-baseline justify-between gap-2">
                          <OverflowTooltip text={project.displayName} className="min-w-0 flex-1">
                            <Link
                              to={projectTo}
                              className="block min-w-0 flex-1 truncate text-[13.5px] font-medium text-[var(--console-text)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none md:text-[13px]"
                            >
                              {project.displayName}
                            </Link>
                          </OverflowTooltip>
                          <span className="console-mono shrink-0 text-[11px] text-[var(--console-muted)] md:hidden">
                            {formatRelativeTime(project.lastActivity)}
                          </span>
                        </div>
                        <OverflowTooltip text={project.identityKey} className="block w-full">
                          <SmartMiddleText
                            value={project.identityKey}
                            mode="path"
                            trailingSegments={2}
                            className="console-mono text-[11px] text-[var(--console-muted)]"
                          />
                        </OverflowTooltip>
                      </th>
                      <td className="block p-0 md:table-cell md:px-3 md:py-2.5">
                        <ProjectAgents agents={project.agentStats} agentCatalog={agentCatalog} />
                      </td>
                      <td className="console-mono block p-0 text-right text-[11.5px] text-[var(--console-text)] md:table-cell md:px-3 md:py-2.5 md:text-xs">
                        {formatNumber(project.sessionCount)}
                      </td>
                      <td className="console-mono hidden px-3 py-2.5 text-right text-[var(--console-text)] md:table-cell">
                        {formatCompact(project.tokens)}
                      </td>
                      <td className="console-mono block p-0 text-right text-[11.5px] font-medium text-[var(--console-text)] md:table-cell md:px-3 md:py-2.5 md:text-xs md:font-normal">
                        {formatMoney(project.cost)}
                      </td>
                      <td className="console-mono hidden px-4 py-2.5 whitespace-nowrap text-[var(--console-muted)] md:table-cell">
                        {formatRelativeTime(project.lastActivity)}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </OverflowTooltipGroup>
          </table>
        </StickyHorizontalScroll>
      </Panel>

      <div className="flex items-center justify-between gap-3 text-xs text-[var(--console-muted)]">
        <span className="tabular-nums">
          {t("Page {0} · {1} shown", [pagination.pageNumber, formatNumber(projects.length)])}
        </span>
        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={!pagination.canPrevious}
            onClick={pagination.previous}
            className={PAGER_BUTTON_CLASS}
          >
            {t("Previous")}
          </button>
          <button
            type="button"
            disabled={!pagination.canNext}
            onClick={pagination.next}
            className={PAGER_BUTTON_CLASS}
          >
            {t("Next")}
          </button>
        </div>
      </div>
    </div>
  );
}

function ProjectHero({
  project,
  agentCatalog,
  activeAgent,
  onChangeAgent,
  sourceNodeId,
  onChangeSourceNode,
}: {
  project: ApiProjectGroup;
  agentCatalog: AgentCatalog;
  activeAgent?: string;
  onChangeAgent: (agent?: string) => void;
  sourceNodeId?: string;
  onChangeSourceNode: (sourceNodeId?: string) => void;
}) {
  useLocale();

  const chipClass = (active: boolean) =>
    cn(
      "motion-hover inline-flex h-8 items-center gap-1.5 rounded-full border px-3.5 text-[13px] font-medium whitespace-nowrap focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
      active
        ? "border-[var(--brand-line)] bg-[var(--brand-soft)] text-[var(--brand)]"
        : "border-[var(--console-border-strong)] text-[var(--console-text)] hover:bg-[var(--console-surface-muted)]",
    );

  return (
    <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
      <div className="flex min-w-0 flex-col gap-1">
        <h1 className="console-display min-w-0 text-2xl leading-tight font-light break-words text-[var(--console-text)] sm:text-[28px]">
          {project.displayName}
        </h1>
        <p className="console-mono mt-1 break-all text-xs text-[var(--console-muted)]">
          {project.identityKey}
        </p>
      </div>
      <div className="flex min-w-0 max-w-full flex-wrap items-center gap-2">
        <SourceFilter value={sourceNodeId} onChange={onChangeSourceNode} />
        <ScrollFadeStrip
          ariaLabel={t("Filter by agent")}
          activeKey={activeAgent ?? "__all__"}
          className="min-w-0 max-w-full"
        >
          <button
            type="button"
            aria-pressed={!activeAgent}
            onClick={() => onChangeAgent(undefined)}
            className={chipClass(!activeAgent)}
          >
            {t("All agents")}
          </button>
          {project.agentStats.map((agent) => {
            const agentInfo = findAgent(agentCatalog, agent.name);
            const active = activeAgent === agent.name;
            return (
              <button
                key={agent.name}
                type="button"
                aria-pressed={active}
                onClick={() => onChangeAgent(active ? undefined : agent.name)}
                className={chipClass(active)}
              >
                {agentInfo?.icon ? (
                  <AgentIcon
                    icon={agentInfo.icon}
                    iconColored={agentInfo.iconColored}
                    alt=""
                    className="size-3.5 object-contain"
                  />
                ) : null}
                {agentInfo?.displayName ?? agent.name}
                <span className="console-mono text-[var(--console-muted)]">{agent.sessions}</span>
              </button>
            );
          })}
        </ScrollFadeStrip>
      </div>
    </div>
  );
}

export function ProjectDashboardView({
  project,
  loading,
  error,
  onRetry,
  agentCatalog,
  projectKey,
  sessions,
  activeAgent,
  onChangeAgent,
  onSelectModel,
  timeWindow,
  rangePreset,
}: {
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
}) {
  useLocale();

  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useSearchParams();
  const sourceNodeId = searchParams.get("sourceNodeId") || undefined;
  const handleSourceNodeChange = useCallback(
    (nextSourceNodeId?: string) => {
      setSearchParams(
        (current) => {
          const updated = new URLSearchParams(current);
          if (nextSourceNodeId) updated.set("sourceNodeId", nextSourceNodeId);
          else updated.delete("sourceNodeId");
          return updated;
        },
        { replace: true },
      );
    },
    [setSearchParams],
  );

  const scopedProject = useProjectLookup(
    timeWindow,
    sourceNodeId && project ? { kind: project.identityKind, key: project.identityKey } : null,
    [],
    sourceNodeId,
  );

  const scopedSessions = useMemo(
    () =>
      sessions.filter((session) => {
        if (activeAgent && session.reference.agentName !== activeAgent) return false;
        if (sourceNodeId && (session.reference.sourceNodeId ?? "local") !== sourceNodeId) {
          return false;
        }
        return true;
      }),
    [sessions, activeAgent, sourceNodeId],
  );

  if (loading) {
    return (
      <div className="mx-auto flex max-w-6xl flex-col gap-5">
        <span className="sr-only">{t("Loading project...")}</span>
        <div aria-hidden="true" className="space-y-2">
          <div className="skeleton-shimmer h-7 w-56 rounded-sm" />
          <div className="skeleton-shimmer h-3.5 w-80 max-w-full rounded-sm" />
        </div>
        <OverviewProjectKpisSkeleton />
        <Panel aria-hidden="true" className="space-y-3 p-5">
          <div className="skeleton-shimmer h-4 w-32 rounded-sm" />
          <div className="skeleton-shimmer h-12 w-full rounded-sm" />
          <div className="skeleton-shimmer h-12 w-full rounded-sm" />
          <div className="skeleton-shimmer h-12 w-full rounded-sm" />
        </Panel>
      </div>
    );
  }

  if (error) {
    return (
      <div className="mx-auto max-w-4xl">
        <ResourceLoadFailure
          title={t("Couldn't load project.")}
          message={error}
          onRetry={onRetry}
        />
      </div>
    );
  }

  if (!project) {
    return (
      <Panel className="mx-auto max-w-4xl p-6">
        <h2 className="console-display text-[15px] font-semibold text-[var(--console-text)]">
          {t("Project Not Found")}
        </h2>
        <p className="console-mono mt-2 break-all text-xs text-[var(--console-muted)]">
          {projectKey}
        </p>
        <Link
          to="/projects"
          className="console-mono mt-4 inline-flex rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-2 py-1 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          {t("Back to Projects")}
        </Link>
      </Panel>
    );
  }

  return (
    <div className="mx-auto max-w-6xl space-y-5">
      <ProjectHero
        project={
          sourceNodeId
            ? { ...project, agentStats: scopedProject.project?.agentStats ?? [] }
            : project
        }
        agentCatalog={agentCatalog}
        activeAgent={activeAgent}
        onChangeAgent={onChangeAgent}
        sourceNodeId={sourceNodeId}
        onChangeSourceNode={handleSourceNodeChange}
      />

      {scopedProject.error ? (
        <ResourceLoadFailure
          title={t("Couldn't load project.")}
          message={scopedProject.error}
          onRetry={() => void scopedProject.retry()}
        />
      ) : null}
      <OverviewScreen
        key={`${project.identityKind}:${project.identityKey}`}
        project={{ kind: project.identityKind, key: project.identityKey }}
        agent={activeAgent}
        onAgentChange={onChangeAgent}
        sourceNodeId={sourceNodeId}
        onSourceNodeChange={handleSourceNodeChange}
        onSelectModel={onSelectModel}
        window={timeWindow}
        agentCatalog={agentCatalog}
        rangePreset={rangePreset}
      >
        <ProjectTimeline
          key={`${project.identityKind}:${project.identityKey}:${activeAgent ?? "all"}:${sourceNodeId ?? "all"}`}
          sessions={scopedSessions}
          projectName={project.displayName}
          agentCatalog={agentCatalog}
          onOpenSession={(reference) => navigate(sessionRoutePath(reference))}
        />
      </OverviewScreen>
    </div>
  );
}
