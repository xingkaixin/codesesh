/**
 * 统计总览 (screen 3a). One component tree, one dashboard request: project and
 * agent are independent filters on that request, so the global view and a
 * project's view share the same cards and the same loading path. A project
 * dashboard IS the global dashboard with `project` set.
 *
 * Which project is covered comes from navigation and is fixed for the mount.
 * The agent filter is self-managed for the global view; the project page passes
 * `onAgentChange` to drive it from the picker that also filters its timeline.
 *
 * The time window is NOT owned here — the page bar's range control drives the
 * app's time-window controller, the single source of truth.
 */
import { Match, Show, Switch, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { AppConfig, SmartTag } from "@codesesh/contract";
import { useDashboard } from "../../hooks/useDashboard";
import { t } from "../../i18n/translate";
import type { AgentCatalog } from "../../lib/agents";
import type { DashboardFilters } from "../../lib/api";
import { useUrlSearchParams } from "../../lib/search-params";
import { writeCustomTimeWindow, type TimeWindowPreset } from "../../lib/time-window";
import { ResourceLoadFailure } from "../ResourceLoadFailure";
import { SourceFilter } from "../nodes/SourceFilter";
import { OverviewActiveHours } from "./OverviewActiveHours";
import { OverviewAgentBreakdown, OverviewModelBreakdown } from "./OverviewBreakdown";
import { OverviewDailyTokens } from "./OverviewDailyTokens";
import { OverviewFilterBar } from "./OverviewFilterBar";
import { OverviewProjectKpis } from "./OverviewProjectKpis";
import { OverviewRecentSessions } from "./OverviewRecentSessions";
import {
  OverviewChartsSkeleton,
  OverviewProjectKpisSkeleton,
  OverviewSkeleton,
} from "./OverviewSkeleton";
import { OverviewSmartTags } from "./OverviewSmartTags";
import { OverviewSummary } from "./OverviewSummary";

export function OverviewScreen(props: {
  children?: JSX.Element;
  project?: DashboardFilters["project"];
  agent?: string;
  onAgentChange?: (agent?: string) => void;
  sourceNodeId?: string;
  onSourceNodeChange?: (sourceNodeId?: string) => void;
  onSelectModel?: (model: string, scope: DashboardFilters) => void;
  onSelectTag?: (tag: SmartTag, scope: DashboardFilters) => void;
  window: AppConfig["window"] | null;
  agentCatalog: AgentCatalog;
  rangePreset: TimeWindowPreset;
  unmatchedModelCount?: number;
  onOpenPricing?: () => void;
}): JSX.Element {
  const [searchParams, setSearchParams] = useUrlSearchParams();
  const [ownAgent, setOwnAgent] = createSignal<string | undefined>(undefined);
  const agent = () => (props.onAgentChange ? props.agent : ownAgent());
  const urlSourceNodeId = () => searchParams().get("sourceNodeId") || undefined;
  const sourceNodeId = () => (props.onSourceNodeChange ? props.sourceNodeId : urlSourceNodeId());

  const setUrlSourceNodeId = (nextSourceNodeId?: string) => {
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

  const handleSourceNodeChange = (nextSourceNodeId?: string) => {
    if (props.onSourceNodeChange) props.onSourceNodeChange(nextSourceNodeId);
    else setUrlSourceNodeId(nextSourceNodeId);
  };

  const handleSelectDay = (date: string) => {
    setSearchParams((current) => {
      if (
        current.get("range") === "custom" &&
        current.get("from") === date &&
        current.get("to") === date
      ) {
        return current;
      }
      return writeCustomTimeWindow(current, date, date);
    });
  };

  const handleSelectAgent = (selectedAgent: string) => {
    const nextAgent = agent() === selectedAgent ? undefined : selectedAgent;
    if (props.onAgentChange) props.onAgentChange(nextAgent);
    else setOwnAgent(nextAgent);
  };

  const handleSelectModel = (model: string) => {
    props.onSelectModel?.(model, {
      project: props.project,
      agent: agent(),
      sourceNodeId: sourceNodeId(),
    });
  };

  const handleSelectTag = (tag: SmartTag) => {
    props.onSelectTag?.(tag, {
      project: props.project,
      agent: agent(),
      sourceNodeId: sourceNodeId(),
    });
  };

  const filters = createMemo<DashboardFilters>(() => ({
    project: props.project,
    agent: agent(),
    sourceNodeId: sourceNodeId(),
  }));
  const dashboardState = useDashboard(() => props.window, filters);

  return (
    <div data-testid="dashboard" class="mx-auto flex max-w-6xl flex-col gap-5">
      <Show
        when={props.project}
        fallback={
          <OverviewFilterBar
            agent={agent()}
            onAgentChange={props.onAgentChange ? undefined : setOwnAgent}
            agentCatalog={props.agentCatalog}
            scopeCounts={dashboardState.dashboard?.scopeCounts}
            window={props.window}
            rangePreset={props.rangePreset}
            sourcePicker={<SourceFilter value={sourceNodeId()} onChange={handleSourceNodeChange} />}
          />
        }
      >
        <Show when={!props.onSourceNodeChange}>
          <div class="flex flex-wrap items-center justify-end gap-2 empty:hidden">
            <SourceFilter value={sourceNodeId()} onChange={handleSourceNodeChange} />
          </div>
        </Show>
      </Show>

      <Show when={dashboardState.error}>
        {(error) => (
          <ResourceLoadFailure
            title={t("Couldn't load the dashboard.")}
            message={error()}
            onRetry={() => void dashboardState.retry()}
          />
        )}
      </Show>

      <Switch
        fallback={
          <>
            <OverviewSkeleton embedded />
            {props.children}
          </>
        }
      >
        <Match when={dashboardState.dashboard}>
          {(dashboard) => (
            <>
              <Show
                when={props.project}
                fallback={
                  <>
                    <OverviewSummary
                      totals={dashboard().totals}
                      daily={dashboard().dailyActivity}
                      rangeDays={dashboard().window.days}
                      unmatchedModelCount={props.unmatchedModelCount}
                      onOpenPricing={props.onOpenPricing}
                    />
                    <OverviewRecentSessions
                      sessions={dashboard().recentSessions}
                      agentCatalog={props.agentCatalog}
                    />
                  </>
                }
              >
                <OverviewProjectKpis
                  totals={dashboard().totals}
                  rangeDays={dashboard().window.days}
                  agentCatalog={props.agentCatalog}
                />
              </Show>
              {props.children}
              <OverviewDailyTokens
                daily={dashboard().dailyActivity}
                onSelectDay={handleSelectDay}
              />
              <div class="grid gap-4 lg:grid-cols-2">
                <OverviewModelBreakdown
                  models={dashboard().modelDistribution}
                  modelCost={dashboard().modelCost}
                  totals={dashboard().totals}
                  onSelectModel={props.onSelectModel ? handleSelectModel : undefined}
                />
                <OverviewAgentBreakdown
                  perAgent={dashboard().perAgent}
                  totals={dashboard().totals}
                  activeAgent={agent()}
                  onSelectAgent={handleSelectAgent}
                />
              </div>
              <Show when={!props.project}>
                <OverviewSmartTags
                  distribution={dashboard().smartTagDistribution}
                  onSelectTag={props.onSelectTag ? handleSelectTag : undefined}
                />
              </Show>
              <OverviewActiveHours activity={dashboard().activeHours} />
            </>
          )}
        </Match>
        <Match when={dashboardState.error}>{props.children}</Match>
        <Match when={props.project}>
          <OverviewProjectKpisSkeleton />
          {props.children}
          <OverviewChartsSkeleton />
        </Match>
      </Switch>
    </div>
  );
}
