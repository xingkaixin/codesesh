import { t } from "../i18n/translate";
import {
  applySessionWindowChanges,
  formatSessionReference,
  type AgentInfo,
  type AppConfig,
  type ApiProjectGroup,
  type ApiProjectPage,
  type SessionHead,
  type SessionsUpdatedEvent,
} from "@codesesh/contract";
import {
  hashKey,
  queryOptions,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useRef } from "react";
import { fetchAgents, fetchProjects, fetchSessions } from "../lib/api";
import { createAgentCatalog } from "../lib/agents";
import { DASHBOARD_STALE_TIME_MS, dashboardQueryOptions } from "../lib/dashboard-query";
import { queryKeys, type SessionProjectionScope } from "../lib/query-keys";
import {
  invalidateLiveSessionCollections,
  invalidateLiveSessionDerivedQueries,
  invalidateQueriesOutsideReload,
  PendingSessionProjectionLoads,
} from "../lib/session-query-consistency";

export interface SessionProjection {
  sessions: SessionHead[];
  complete: boolean;
}

export interface LiveSessionApplyResult {
  visibleNewSessions: number;
}

const LIVE_AGGREGATE_REFRESH_INTERVAL_MS = DASHBOARD_STALE_TIME_MS;
const EMPTY_PROJECTS: ApiProjectGroup[] = [];
const EMPTY_PROJECT_PAGE: ApiProjectPage = {
  projects: EMPTY_PROJECTS,
  summary: {
    projects: 0,
    sessions: 0,
    tokens: 0,
    cost: 0,
    latestActivity: null,
  },
};

const EMPTY_AGENTS: AgentInfo[] = [];
const EMPTY_SESSIONS: SessionHead[] = [];

function projectsOptions(window: AppConfig["window"]) {
  return queryOptions({
    queryKey: queryKeys.projectPage(window),
    queryFn: ({ signal }) => fetchProjects(window, { signal }),
    staleTime: LIVE_AGGREGATE_REFRESH_INTERVAL_MS,
    retry: false,
  });
}

function agentCatalogOptions(window: AppConfig["window"]) {
  return queryOptions({
    queryKey: queryKeys.agentCatalog(window),
    queryFn: ({ signal }) => fetchAgents(window, { signal }),
    staleTime: LIVE_AGGREGATE_REFRESH_INTERVAL_MS,
  });
}

export type { SessionProjectionScope };

interface LoadedSessionProjection extends SessionProjection {
  loadId: number;
  window: AppConfig["window"];
  scope: SessionProjectionScope | null;
}

function matchesProjectionScope(session: SessionHead, scope: SessionProjectionScope): boolean {
  if ("agent" in scope) {
    return session.reference.agentName.toLowerCase() === scope.agent.toLowerCase();
  }
  return (
    session.project_identity?.kind === scope.projectKind &&
    session.project_identity?.key === scope.projectKey
  );
}

function applyProjectionEvent(
  sessions: SessionHead[],
  event: SessionsUpdatedEvent,
  window: AppConfig["window"],
  scope: SessionProjectionScope | null = null,
) {
  const result = applySessionWindowChanges(sessions, {
    changedSessionHeads: event.changedSessionHeads,
    projectionRelatedSessionHeads: event.projectionRelatedSessionHeads,
    projectionSessionOrder: event.projectionSessionOrder,
    removedSessionRefs: event.removedSessionRefs,
    from: window.from,
    to: window.to,
  });
  if (!scope) return result;
  return {
    ...result,
    sessions: result.sessions.filter((session) => matchesProjectionScope(session, scope)),
  };
}

async function fetchSessionProjection(
  queryClient: QueryClient,
  signal: AbortSignal,
  window: AppConfig["window"],
  scope: SessionProjectionScope | null,
  pendingLoads: PendingSessionProjectionLoads,
): Promise<LoadedSessionProjection> {
  const loadId = pendingLoads.begin();
  let readyToCommit = false;
  const project = (sessions: SessionHead[], complete: boolean): SessionProjection => {
    const event = pendingLoads.read(loadId);
    return {
      sessions: event ? applyProjectionEvent(sessions, event, window, scope).sessions : sessions,
      complete,
    };
  };
  try {
    const result = await fetchSessions(
      {
        from: window.from,
        to: window.to,
        ...(window.days === 0 ? { days: 0 } : {}),
        ...(scope ? scope : {}),
      },
      { signal },
      {
        onFirstPage(sessions) {
          if (!signal.aborted) {
            queryClient.setQueryData<SessionProjection>(
              queryKeys.sessionProjection(window, scope),
              (previous) => previous ?? project(sessions, false),
            );
          }
        },
      },
    );
    signal.throwIfAborted();
    readyToCommit = true;
    return {
      sessions: result.sessions,
      complete: true,
      loadId,
      window,
      scope,
    };
  } finally {
    if (!readyToCommit) pendingLoads.cancel(loadId);
  }
}

/**
 * How far the displayed session list is from the full window.
 * - `loading`: no page, or only the first page, has arrived and the rest is on its way.
 * - `complete`: every page is displayed; a background refresh does not leave this state.
 * - `failed`: the list may be incomplete or out of date; `retrying` while a new attempt runs.
 */
export type SessionListLoad =
  | { status: "loading" }
  | { status: "complete" }
  | { status: "failed"; retrying: boolean };

function sessionListLoad(query: {
  data: SessionProjection | undefined;
  isError: boolean;
  isFetching: boolean;
}): SessionListLoad {
  if (query.isError) return { status: "failed", retrying: query.isFetching };
  if (query.data === undefined) return { status: "loading" };
  if (query.data.complete) return { status: "complete" };
  return query.isFetching ? { status: "loading" } : { status: "failed", retrying: false };
}

function commitSessionProjection(
  projection: SessionProjection,
  pendingLoads: PendingSessionProjectionLoads,
): SessionProjection {
  if (!("loadId" in projection) || !("window" in projection)) return projection;
  const loaded = projection as LoadedSessionProjection;
  const event = pendingLoads.complete(loaded.loadId);
  return {
    sessions: event
      ? applyProjectionEvent(loaded.sessions, event, loaded.window, loaded.scope).sessions
      : loaded.sessions,
    complete: loaded.complete,
  };
}

function removeOtherSessionProjections(
  queryClient: QueryClient,
  activeWindow: AppConfig["window"],
): void {
  const activeWindowHash = hashKey([queryKeys.sessionProjection(activeWindow)[1]]);
  queryClient.removeQueries({
    queryKey: queryKeys.sessionProjections,
    predicate: (query) => hashKey([query.queryKey[1]]) !== activeWindowHash,
  });
}

async function refreshLiveSnapshotAggregates(
  queryClient: QueryClient,
  window: AppConfig["window"],
): Promise<void> {
  const agentOptions = agentCatalogOptions(window);
  await Promise.all([
    queryClient.invalidateQueries(
      { queryKey: agentOptions.queryKey, exact: true, refetchType: "active" },
      { throwOnError: true, cancelRefetch: false },
    ),
    queryClient.invalidateQueries(
      { queryKey: queryKeys.dashboards, refetchType: "active" },
      { throwOnError: true, cancelRefetch: false },
    ),
    queryClient.invalidateQueries({ queryKey: queryKeys.searches }),
    queryClient.invalidateQueries({ queryKey: queryKeys.nodeSessions }),
    queryClient.invalidateQueries({
      queryKey: queryKeys.pricingUnmatcheds,
      refetchType: "active",
    }),
  ]);
}

async function refreshProjectQueries(
  queryClient: QueryClient,
  window: AppConfig["window"],
  cancelRefetch = false,
): Promise<void> {
  await queryClient.invalidateQueries(
    { queryKey: queryKeys.projectWindow(window), refetchType: "active" },
    { cancelRefetch },
  );
  const error = queryClient.getQueryState(queryKeys.projectPage(window))?.error;
  if (error) throw error;
}

function liveAggregateRefreshDelay(queryClient: QueryClient, window: AppConfig["window"]): number {
  const states = [
    queryClient.getQueryState(agentCatalogOptions(window).queryKey),
    queryClient.getQueryState(projectsOptions(window).queryKey),
    ...queryClient
      .getQueryCache()
      .findAll({ queryKey: queryKeys.dashboards, type: "active" })
      .map((query) => query.state),
    ...queryClient
      .getQueryCache()
      .findAll({ queryKey: queryKeys.pricingUnmatcheds, type: "active" })
      .map((query) => query.state),
  ];
  if (states.some((state) => !state || state.data === undefined || state.isInvalidated)) return 0;
  const oldestUpdate = Math.min(...states.map((state) => state!.dataUpdatedAt));
  return Math.max(0, LIVE_AGGREGATE_REFRESH_INTERVAL_MS - (Date.now() - oldestUpdate));
}

function sameWindow(
  left: AppConfig["window"] | null | undefined,
  right: AppConfig["window"] | null | undefined,
): boolean {
  return (
    left != null &&
    right != null &&
    left.days === right.days &&
    left.from === right.from &&
    left.to === right.to
  );
}

export type SessionProjectionMode = "off" | "background" | "blocking";

export function useSessionStore(
  window: AppConfig["window"] | null,
  loadDashboard = true,
  sessionMode: SessionProjectionMode = "blocking",
  sessionScope: SessionProjectionScope | null = null,
) {
  const loadSessions = sessionMode !== "off";
  const blockOnSessions = sessionMode === "blocking";
  const queryClient = useQueryClient();
  const pendingProjectionLoads = useRef(new PendingSessionProjectionLoads()).current;
  const liveAggregateRefreshRef = useRef<{ dirty: boolean } | null>(null);
  const liveAggregateWindowRef = useRef<AppConfig["window"] | null>(null);
  const liveAggregateRefreshTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const projectionKey = queryKeys.sessionProjection(window ?? {}, sessionScope);
  const projectionQuery = useQuery<SessionProjection>({
    queryKey: projectionKey,
    staleTime: Infinity,
    // Skip replaceEqualDeep over thousands of SessionHead objects while still
    // committing any live events recorded during an in-flight projection load.
    structuralSharing: (_previous, next) =>
      commitSessionProjection(next as SessionProjection, pendingProjectionLoads),
    queryFn: ({ signal }): Promise<SessionProjection> =>
      fetchSessionProjection(
        queryClient,
        signal,
        window ?? {},
        sessionScope,
        pendingProjectionLoads,
      ),
    enabled: window !== null && loadSessions,
  });
  const agentsQuery = useQuery({
    ...agentCatalogOptions(window ?? {}),
    enabled: window !== null,
  });
  const dashboardQuery = useQuery({
    ...dashboardQueryOptions(window ?? {}, {}),
    enabled: window !== null && loadDashboard,
  });
  const projectsQuery = useQuery({
    ...projectsOptions(window ?? {}),
    enabled: window !== null,
  });
  const refetchProjection = projectionQuery.refetch;
  const refetchAgents = agentsQuery.refetch;
  const refetchProjects = projectsQuery.refetch;
  const hasSessionData =
    window !== null &&
    agentsQuery.data !== undefined &&
    (!blockOnSessions || projectionQuery.data !== undefined);

  useEffect(() => {
    if (window) removeOtherSessionProjections(queryClient, window);
  }, [queryClient, window]);

  useEffect(
    () => () => {
      liveAggregateRefreshRef.current = null;
      if (liveAggregateRefreshTimerRef.current) {
        clearTimeout(liveAggregateRefreshTimerRef.current);
        liveAggregateRefreshTimerRef.current = null;
      }
    },
    [window],
  );

  const reload = useCallback(
    async (cancelPending = false): Promise<void> => {
      if (!window) return;
      const activeProjectionKey = queryKeys.sessionProjection(window, sessionScope);
      const shouldReloadProjection =
        loadSessions ||
        queryClient.getQueryData<SessionProjection>(activeProjectionKey) !== undefined;
      if (cancelPending) {
        // Explicitly cancel pending cold-start queries before refetching so TanStack Query
        // does not deduplicate against an in-flight stale request whose cache is still empty.
        await Promise.all([
          queryClient.cancelQueries({ queryKey: queryKeys.agentCatalog(window) }),
          shouldReloadProjection
            ? queryClient.cancelQueries({ queryKey: activeProjectionKey })
            : Promise.resolve(),
          queryClient.cancelQueries({ queryKey: queryKeys.dashboards }),
          queryClient.cancelQueries({ queryKey: queryKeys.pricing }),
          queryClient.cancelQueries({ queryKey: queryKeys.projectWindow(window) }),
        ]);
      }
      const activeProjectionHash = hashKey(activeProjectionKey);
      const [agentsResult, projectionResult] = await Promise.all([
        refetchAgents({ cancelRefetch: true }),
        shouldReloadProjection
          ? refetchProjection({ cancelRefetch: true })
          : Promise.resolve({ error: null }),
        queryClient.invalidateQueries({
          queryKey: queryKeys.sessionProjections,
          predicate: (query) => query.queryHash !== activeProjectionHash,
          refetchType: "none",
        }),
        queryClient.invalidateQueries(
          { queryKey: queryKeys.dashboards, refetchType: "active" },
          { throwOnError: true, cancelRefetch: true },
        ),
        queryClient.invalidateQueries(
          {
            queryKey: queryKeys.pricing,
            refetchType: "active",
          },
          { cancelRefetch: true },
        ),
        refreshProjectQueries(queryClient, window, true),
      ]);
      const failure = agentsResult.error ?? projectionResult.error;
      if (failure) throw failure;
    },
    [loadSessions, queryClient, refetchAgents, refetchProjection, sessionScope, window],
  );

  const applyLiveEvent = useCallback(
    async (event: SessionsUpdatedEvent): Promise<LiveSessionApplyResult | null> => {
      if (!window) return null;
      const activeWindow = window;
      pendingProjectionLoads.record(event);
      const activeProjectionKey = queryKeys.sessionProjection(activeWindow, sessionScope);
      const activeProjectionHash = hashKey(activeProjectionKey);
      const agentCatalogKey = queryKeys.agentCatalog(activeWindow);
      const currentProjection = queryClient.getQueryData<SessionProjection>(activeProjectionKey);
      const currentAgents = queryClient.getQueryData<AgentInfo[]>(agentCatalogKey);
      if (currentAgents === undefined || (!currentProjection && loadSessions)) {
        await reload();
        await Promise.all([
          invalidateLiveSessionDerivedQueries(queryClient, event),
          invalidateLiveSessionCollections(queryClient),
        ]);
        return { visibleNewSessions: 0 };
      }

      let visibleNewSessions = 0;
      if (currentProjection) {
        const projection = applyProjectionEvent(
          currentProjection.sessions,
          event,
          activeWindow,
          sessionScope,
        );
        const visibleSessionKeys = new Set(
          projection.sessions.map((session) => formatSessionReference(session.reference)),
        );
        const previousSessionKeys = new Set(
          currentProjection.sessions.map((session) => formatSessionReference(session.reference)),
        );
        visibleNewSessions = event.newSessionRefs.filter((reference) => {
          const key = formatSessionReference(reference);
          return !previousSessionKeys.has(key) && visibleSessionKeys.has(key);
        }).length;
        console.debug("live.session_projection", {
          window_from: activeWindow.from,
          window_to: activeWindow.to,
          before_sessions: currentProjection.sessions.length,
          changed_sessions: event.changedSessionHeads.length,
          projection_related_sessions: event.projectionRelatedSessionHeads?.length ?? 0,
          removed_sessions: event.removedSessionRefs.length,
          after_sessions: projection.sessions.length,
          visible_added_sessions: projection.visibleAddedSessions,
          visible_removed_sessions: projection.visibleRemovedSessions,
          visible_new_sessions: visibleNewSessions,
        });
        queryClient.setQueryData<SessionProjection>(activeProjectionKey, {
          ...currentProjection,
          sessions: projection.sessions,
        });
      }
      await Promise.all([
        invalidateLiveSessionDerivedQueries(queryClient, event),
        queryClient.invalidateQueries({
          queryKey: queryKeys.sessionProjections,
          predicate: (query) => query.queryHash !== activeProjectionHash,
          refetchType: "none",
        }),
      ]);
      const forceAggregateRefresh = !sameWindow(liveAggregateWindowRef.current, activeWindow);
      const refreshAggregates = () => {
        liveAggregateRefreshTimerRef.current = null;
        if (liveAggregateRefreshRef.current) {
          liveAggregateRefreshRef.current.dirty = true;
          return;
        }
        const refresh = { dirty: false };
        liveAggregateRefreshRef.current = refresh;
        const run = async () => {
          try {
            do {
              refresh.dirty = false;
              await Promise.all([
                refreshLiveSnapshotAggregates(queryClient, activeWindow),
                refreshProjectQueries(queryClient, activeWindow),
              ]);
              if (liveAggregateRefreshRef.current !== refresh) return;
              liveAggregateWindowRef.current = activeWindow;
            } while (refresh.dirty);
          } finally {
            if (liveAggregateRefreshRef.current === refresh) liveAggregateRefreshRef.current = null;
          }
        };
        void run().catch(() => undefined);
      };
      if (forceAggregateRefresh || liveAggregateRefreshRef.current) {
        refreshAggregates();
      } else if (!liveAggregateRefreshTimerRef.current) {
        const delay = liveAggregateRefreshDelay(queryClient, activeWindow);
        if (delay === 0) refreshAggregates();
        else liveAggregateRefreshTimerRef.current = setTimeout(refreshAggregates, delay);
      }
      return { visibleNewSessions };
    },
    [loadSessions, pendingProjectionLoads, queryClient, reload, sessionScope, window],
  );

  const resyncLiveState = useCallback(async (): Promise<void> => {
    if (!window) return;
    await Promise.all([reload(true), invalidateQueriesOutsideReload(queryClient)]);
  }, [queryClient, reload, window]);

  const retryLoad = useCallback(async (): Promise<void> => {
    if (!window) return;
    try {
      await reload();
    } catch {
      // reload already exposed the failure; rethrowing would only leak an
      // unhandled rejection from the button handler.
    }
  }, [reload, window]);

  const retrySessions = useCallback(async (): Promise<void> => {
    if (!window) return;
    await refetchProjection({ cancelRefetch: true });
  }, [refetchProjection, window]);

  const agents = hasSessionData ? agentsQuery.data : EMPTY_AGENTS;
  const sessions = hasSessionData
    ? (projectionQuery.data?.sessions ?? EMPTY_SESSIONS)
    : EMPTY_SESSIONS;
  const sessionCount =
    projectionQuery.data !== undefined && sessionScope === null
      ? projectionQuery.data.sessions.length
      : agents.reduce((sum, agent) => sum + agent.count, 0);
  const projectPage = projectsQuery.data ?? EMPTY_PROJECT_PAGE;
  const projects = projectPage.projects;
  const projectsLoading = window === null || projectsQuery.isPending;
  const projectsError =
    window !== null && projectsQuery.isError
      ? projectsQuery.error instanceof Error
        ? projectsQuery.error.message
        : t("Unable to load projects.")
      : null;
  const retryProjects = useCallback(async (): Promise<void> => {
    if (!window) return;
    await refetchProjects({ cancelRefetch: true });
  }, [refetchProjects, window]);
  const agentCatalog = useMemo(() => createAgentCatalog(agents), [agents]);
  const validAgentKeys = useMemo(() => new Set(agentCatalog.byKey.keys()), [agentCatalog.byKey]);
  const loadFailed =
    (blockOnSessions && projectionQuery.isError && projectionQuery.data === undefined) ||
    (agentsQuery.isError && agentsQuery.data === undefined);
  const error = loadFailed ? t("Failed to load session data for the selected time window.") : null;

  return {
    window: hasSessionData ? window : null,
    agents,
    sessions,
    sessionCount,
    sessionListLoad:
      !loadSessions && projectionQuery.data === undefined
        ? ({ status: "complete" } as const)
        : sessionListLoad(projectionQuery),
    projects,
    projectPage,
    projectsError,
    projectsLoading,
    dashboard: window !== null && loadDashboard ? (dashboardQuery.data ?? null) : null,
    loading: window === null || (!loadFailed && !hasSessionData),
    loadPending:
      window === null ||
      (loadSessions && projectionQuery.isFetching) ||
      agentsQuery.isFetching ||
      projectsQuery.isFetching ||
      (loadDashboard && dashboardQuery.isFetching),
    loadError:
      error ??
      projectsError ??
      (window !== null && loadDashboard && dashboardQuery.isError
        ? "Failed to load dashboard data."
        : null),
    error,
    version: projectionQuery.dataUpdatedAt,
    activeAgents: agentCatalog.active,
    agentCatalog,
    validAgentKeys,
    agentNameMap: agentCatalog.displayNameByKey,
    reload,
    applyLiveEvent,
    resyncLiveState,
    retryLoad,
    retrySessions,
    retryProjects,
  };
}
