import { createEffect, createMemo, type Accessor } from "solid-js";
import {
  applySessionWindowChanges,
  formatSessionReference,
  type AgentInfo,
  type ApiProjectGroup,
  type ApiProjectPage,
  type AppConfig,
  type DashboardData,
  type SessionHead,
  type SessionsUpdatedEvent,
} from "@codesesh/contract";
import { t } from "../i18n/translate";
import { createAgentCatalog } from "../lib/agents";
import { fetchAgents, fetchProjects, fetchSessions } from "../lib/api";
import { DASHBOARD_STALE_TIME_MS, dashboardQueryOptions } from "../lib/dashboard-query";
import { queryKeys, type SessionProjectionScope } from "../lib/query-keys";
import {
  invalidateLiveSessionCollections,
  invalidateLiveSessionDerivedQueries,
  invalidateQueriesOutsideReload,
  PendingSessionProjectionLoads,
} from "../lib/session-query-consistency";
import {
  hashKey,
  queryOptions,
  type QueryClient,
  useQuery,
  useQueryClient,
} from "../lib/solid-query";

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
  if (!scope || result.sessions === sessions) return result;
  let allMatch = true;
  for (let i = 0; i < result.sessions.length; i += 1) {
    if (!matchesProjectionScope(result.sessions[i]!, scope)) {
      allMatch = false;
      break;
    }
  }
  if (allMatch) return result;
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
    // Respect pricingUnmatcheds' 60s staleTime so 2s SSE ticks do not force repeated unmatched scans.
    queryClient.invalidateQueries({
      queryKey: queryKeys.pricingUnmatcheds,
      refetchType: "active",
      stale: true,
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
  window: Accessor<AppConfig["window"] | null>,
  loadDashboard: Accessor<boolean> = () => true,
  sessionMode: Accessor<SessionProjectionMode> = () => "blocking",
  sessionScope: Accessor<SessionProjectionScope | null> = () => null,
) {
  const loadSessions = createMemo(() => sessionMode() !== "off");
  const blockOnSessions = createMemo(() => sessionMode() === "blocking");
  const queryClient = useQueryClient();
  const pendingProjectionLoads = new PendingSessionProjectionLoads();
  let liveAggregateRefresh: { dirty: boolean } | null = null;
  let liveAggregateWindow: AppConfig["window"] | null = null;
  let liveAggregateRefreshTimer: ReturnType<typeof setTimeout> | null = null;

  const projectionQuery = useQuery<SessionProjection>(() => {
    const currentWindow = window();
    const currentScope = sessionScope();
    return {
      queryKey: queryKeys.sessionProjection(currentWindow ?? {}, currentScope),
      staleTime: Infinity,
      // Skip replaceEqualDeep over thousands of SessionHead objects while still
      // committing any live events recorded during an in-flight projection load.
      structuralSharing: (_previous, next) =>
        commitSessionProjection(next as SessionProjection, pendingProjectionLoads),
      queryFn: ({ signal }): Promise<SessionProjection> =>
        fetchSessionProjection(
          queryClient,
          signal,
          currentWindow ?? {},
          currentScope,
          pendingProjectionLoads,
        ),
      enabled: currentWindow !== null && loadSessions(),
    };
  });

  const agentsQuery = useQuery(() => {
    const currentWindow = window();
    return {
      ...agentCatalogOptions(currentWindow ?? {}),
      enabled: currentWindow !== null,
    };
  });

  const dashboardQuery = useQuery(() => {
    const currentWindow = window();
    return {
      ...dashboardQueryOptions(currentWindow ?? {}, {}),
      enabled: currentWindow !== null && loadDashboard(),
    };
  });

  const projectsQuery = useQuery(() => {
    const currentWindow = window();
    return {
      ...projectsOptions(currentWindow ?? {}),
      enabled: currentWindow !== null,
    };
  });

  const trackedWindow = createMemo(() => window(), {
    equals: (prev, next) => prev === next || sameWindow(prev, next),
  });

  createEffect(
    () => trackedWindow(),
    (currentWindow) => {
      if (currentWindow) removeOtherSessionProjections(queryClient, currentWindow);
      return () => {
        liveAggregateRefresh = null;
        if (liveAggregateRefreshTimer) {
          clearTimeout(liveAggregateRefreshTimer);
          liveAggregateRefreshTimer = null;
        }
      };
    },
  );

  const reload = async (cancelPending = false): Promise<void> => {
    const activeWindow = window();
    if (!activeWindow) return;
    const activeScope = sessionScope();
    const shouldLoadSessions = loadSessions();
    const activeProjectionKey = queryKeys.sessionProjection(activeWindow, activeScope);
    const shouldReloadProjection =
      shouldLoadSessions ||
      queryClient.getQueryData<SessionProjection>(activeProjectionKey) !== undefined;
    if (cancelPending) {
      // Explicitly cancel pending cold-start queries before refetching so TanStack Query
      // does not deduplicate against an in-flight stale request whose cache is still empty.
      await Promise.all([
        queryClient.cancelQueries({ queryKey: queryKeys.agentCatalog(activeWindow) }),
        shouldReloadProjection
          ? queryClient.cancelQueries({ queryKey: activeProjectionKey })
          : Promise.resolve(),
        queryClient.cancelQueries({ queryKey: queryKeys.dashboards }),
        queryClient.cancelQueries({ queryKey: queryKeys.pricing }),
        queryClient.cancelQueries({ queryKey: queryKeys.projectWindow(activeWindow) }),
      ]);
    }
    const activeProjectionHash = hashKey(activeProjectionKey);
    const [agentsResult, projectionResult] = await Promise.all([
      agentsQuery.refetch({ cancelRefetch: true }),
      shouldReloadProjection
        ? projectionQuery.refetch({ cancelRefetch: true })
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
      refreshProjectQueries(queryClient, activeWindow, true),
    ]);
    const failure = agentsResult.error ?? projectionResult.error;
    if (failure) throw failure;
  };

  const applyLiveEvent = async (
    event: SessionsUpdatedEvent,
  ): Promise<LiveSessionApplyResult | null> => {
    const activeWindow = window();
    if (!activeWindow) return null;
    const activeScope = sessionScope();
    const shouldLoadSessions = loadSessions();
    pendingProjectionLoads.record(event);
    const activeProjectionKey = queryKeys.sessionProjection(activeWindow, activeScope);
    const activeProjectionHash = hashKey(activeProjectionKey);
    const agentCatalogKey = queryKeys.agentCatalog(activeWindow);
    const currentProjection = queryClient.getQueryData<SessionProjection>(activeProjectionKey);
    const currentAgents = queryClient.getQueryData<AgentInfo[]>(agentCatalogKey);
    if (currentAgents === undefined || (!currentProjection && shouldLoadSessions)) {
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
        activeScope,
      );
      if (
        projection.sessions !== currentProjection.sessions &&
        event.newSessionRefs.length > 0 &&
        projection.visibleAddedSessions > 0
      ) {
        const candidateKeys = new Set(event.newSessionRefs.map(formatSessionReference));
        for (let i = 0; i < currentProjection.sessions.length; i += 1) {
          candidateKeys.delete(formatSessionReference(currentProjection.sessions[i]!.reference));
          if (candidateKeys.size === 0) break;
        }
        if (candidateKeys.size > 0) {
          for (let i = 0; i < projection.sessions.length; i += 1) {
            if (candidateKeys.delete(formatSessionReference(projection.sessions[i]!.reference))) {
              visibleNewSessions += 1;
              if (candidateKeys.size === 0) break;
            }
          }
        }
      }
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
      if (projection.sessions !== currentProjection.sessions) {
        queryClient.setQueryData<SessionProjection>(activeProjectionKey, {
          ...currentProjection,
          sessions: projection.sessions,
        });
      }
    }
    await Promise.all([
      invalidateLiveSessionDerivedQueries(queryClient, event),
      queryClient.invalidateQueries({
        queryKey: queryKeys.sessionProjections,
        predicate: (query) => query.queryHash !== activeProjectionHash,
        refetchType: "none",
      }),
    ]);
    const forceAggregateRefresh = !sameWindow(liveAggregateWindow, activeWindow);
    const refreshAggregates = () => {
      liveAggregateRefreshTimer = null;
      if (liveAggregateRefresh) {
        liveAggregateRefresh.dirty = true;
        return;
      }
      const refresh = { dirty: false };
      liveAggregateRefresh = refresh;
      const run = async () => {
        try {
          do {
            refresh.dirty = false;
            await Promise.all([
              refreshLiveSnapshotAggregates(queryClient, activeWindow),
              refreshProjectQueries(queryClient, activeWindow),
            ]);
            if (liveAggregateRefresh !== refresh) return;
            liveAggregateWindow = activeWindow;
          } while (refresh.dirty);
        } finally {
          if (liveAggregateRefresh === refresh) liveAggregateRefresh = null;
        }
      };
      void run().catch(() => undefined);
    };
    if (forceAggregateRefresh || liveAggregateRefresh) {
      refreshAggregates();
    } else if (!liveAggregateRefreshTimer) {
      const delay = liveAggregateRefreshDelay(queryClient, activeWindow);
      if (delay === 0) refreshAggregates();
      else liveAggregateRefreshTimer = setTimeout(refreshAggregates, delay);
    }
    return { visibleNewSessions };
  };

  const resyncLiveState = async (): Promise<void> => {
    if (!window()) return;
    await Promise.all([reload(true), invalidateQueriesOutsideReload(queryClient)]);
  };

  const retryLoad = async (): Promise<void> => {
    if (!window()) return;
    try {
      await reload();
    } catch {
      // reload already exposed the failure; rethrowing would only leak an
      // unhandled rejection from the button handler.
    }
  };

  const retrySessions = async (): Promise<void> => {
    if (!window()) return;
    await projectionQuery.refetch({ cancelRefetch: true });
  };

  const retryProjects = async (): Promise<void> => {
    if (!window()) return;
    await projectsQuery.refetch({ cancelRefetch: true });
  };

  const hasSessionData = createMemo(
    () =>
      window() !== null &&
      agentsQuery.data !== undefined &&
      (!blockOnSessions() || projectionQuery.data !== undefined),
  );
  const agents = createMemo(() =>
    hasSessionData() ? (agentsQuery.data ?? EMPTY_AGENTS) : EMPTY_AGENTS,
  );
  const sessions = createMemo(() =>
    hasSessionData() ? (projectionQuery.data?.sessions ?? EMPTY_SESSIONS) : EMPTY_SESSIONS,
  );
  const sessionCount = createMemo(() =>
    projectionQuery.data !== undefined && sessionScope() === null
      ? projectionQuery.data.sessions.length
      : agents().reduce((sum, agent) => sum + agent.count, 0),
  );
  const projectPage = createMemo(() => projectsQuery.data ?? EMPTY_PROJECT_PAGE);
  const projects = createMemo(() => projectPage().projects);
  const projectsLoading = createMemo(() => window() === null || projectsQuery.isPending);
  const projectsError = createMemo(() =>
    window() !== null && projectsQuery.isError
      ? projectsQuery.error instanceof Error
        ? projectsQuery.error.message
        : t("Unable to load projects.")
      : null,
  );
  const agentCatalog = createMemo(() => createAgentCatalog(agents()));
  const validAgentKeys = createMemo(() => new Set(agentCatalog().byKey.keys()));
  const loadFailed = createMemo(
    () =>
      (blockOnSessions() && projectionQuery.isError && projectionQuery.data === undefined) ||
      (agentsQuery.isError && agentsQuery.data === undefined),
  );
  const error = createMemo(() =>
    loadFailed() ? t("Failed to load session data for the selected time window.") : null,
  );
  const currentSessionListLoad = createMemo<SessionListLoad>(() =>
    !loadSessions() && projectionQuery.data === undefined
      ? { status: "complete" }
      : sessionListLoad(projectionQuery),
  );

  return {
    get window(): AppConfig["window"] | null {
      return hasSessionData() ? window() : null;
    },
    get agents(): AgentInfo[] {
      return agents();
    },
    get sessions(): SessionHead[] {
      return sessions();
    },
    get sessionCount(): number {
      return sessionCount();
    },
    get sessionListLoad(): SessionListLoad {
      return currentSessionListLoad();
    },
    get projects(): ApiProjectGroup[] {
      return projects();
    },
    get projectPage(): ApiProjectPage {
      return projectPage();
    },
    get projectsError(): string | null {
      return projectsError();
    },
    get projectsLoading(): boolean {
      return projectsLoading();
    },
    get dashboard(): DashboardData | null {
      return window() !== null && loadDashboard() ? (dashboardQuery.data ?? null) : null;
    },
    get loading(): boolean {
      return window() === null || (!loadFailed() && !hasSessionData());
    },
    get loadPending(): boolean {
      return (
        window() === null ||
        (loadSessions() && projectionQuery.isFetching) ||
        agentsQuery.isFetching ||
        projectsQuery.isFetching ||
        (loadDashboard() && dashboardQuery.isFetching)
      );
    },
    get loadError(): string | null {
      return (
        error() ??
        projectsError() ??
        (window() !== null && loadDashboard() && dashboardQuery.isError
          ? "Failed to load dashboard data."
          : null)
      );
    },
    get error(): string | null {
      return error();
    },
    get version(): number {
      return projectionQuery.dataUpdatedAt;
    },
    get activeAgents(): AgentInfo[] {
      return agentCatalog().active;
    },
    get agentCatalog() {
      return agentCatalog();
    },
    get validAgentKeys(): Set<string> {
      return validAgentKeys();
    },
    get agentNameMap() {
      return agentCatalog().displayNameByKey;
    },
    reload,
    applyLiveEvent,
    resyncLiveState,
    retryLoad,
    retrySessions,
    retryProjects,
  };
}
