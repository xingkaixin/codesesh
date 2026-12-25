import { ScanStatusAnnouncement } from "./components/app/ScanStatusAnnouncement";
import { useLocale } from "./hooks/useLocale";
import { t } from "./i18n/translate";
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useLocation, useMatches, useNavigate } from "react-router-dom";
import type { AgentInfo, BookmarkView, SessionDetail, SessionHead } from "@codesesh/contract";
import { logClientEvent } from "./lib/api";
import { getSessionRoutePath } from "./lib/session-indexes";
import { viewStateFromRouteMatches } from "./lib/view-state";
import { useHasScanStatusIssue, useScanStatusPublisher } from "./hooks/useScanStatus";
import { useSessionDetail } from "./hooks/useSessionDetail";
import { useSessionSearch } from "./hooks/useSessionSearch";
import { useBookmarks } from "./hooks/useBookmarks";
import { useModelPricing } from "./hooks/useModelPricing";
import { useSidebarModel } from "./hooks/useSidebarModel";
import { useNodes } from "./hooks/useNodes";
import {
  useSessionStore,
  type SessionProjection,
  type SessionProjectionMode,
  type SessionProjectionScope,
} from "./hooks/useSessionStore";
import { useAppConfig } from "./hooks/useAppConfig";
import { useProjectLookup } from "./hooks/useProjects";
import { useWindowLoadTelemetry } from "./hooks/useWindowLoadTelemetry";
import { useLiveSync } from "./hooks/useLiveSync";
import { useKeyboardShortcuts } from "./hooks/useKeyboardShortcuts";
import { useTimeWindow } from "./hooks/useTimeWindow";
import { useUiPreferences } from "./hooks/useUiPreferences";
import { ResolvedThemeContext, useTheme } from "./hooks/useTheme";
import { buildRouteHeaderModel } from "./lib/build-route-header-model";
import { AppSidebar } from "./components/app/AppSidebar";
import type { SearchControlsHandle } from "./components/app/SearchControls";
import {
  AppRouteContent,
  preloadRouteChunk,
  type AppRouteModel,
} from "./components/app/AppRouteContent";
import { AppPageHeader, AppPageHero } from "./components/app/AppPageHeader";
import { AppToasts, type AppToastItem } from "./components/app/AppToasts";
import {
  MobileSessionDockContext,
  type SessionDockOverride,
} from "./components/app/MobileSessionDockContext";
import { SessionHeaderActions } from "./components/app/SessionHeaderActions";
import { ChevronLeft } from "./components/ui/icons";
import { TimeRangeControl } from "./components/app/TimeRangeControl";
import { HubStatusNotice } from "./components/nodes/HubStatusNotice";
import { sourceName } from "./components/nodes/SourceBadge";
import { AppMainContent } from "./components/app/AppMainContent";
import { PricingNotice } from "./components/app/PricingNotice";
import type { PricingDrawerTab } from "./components/pricing/PricingDrawer";
import { findAgent } from "./lib/agents";
import { toBookmarkView } from "./lib/bookmarks";
import { getProjectIdentityKey, getProjectPath, isProjectIdentityKind } from "./lib/projects";
import { queryKeys } from "./lib/query-keys";
import {
  agentRoutePath,
  buildSessionIndexes,
  getSessionAgentKey,
  getSessionReferenceKey,
  sessionRoutePath,
} from "./lib/session-indexes";
import { useCopySessionAsMarkdown } from "./hooks/useCopySessionAsMarkdown";
import { useMobileScrollRestoration } from "./hooks/useMobileScrollRestoration";
import { useSessionAliasDialog } from "./hooks/useSessionAliasDialog";
import { APP_ROUTE_IDS } from "./lib/app-routes";
import { buildLocalRecentResults, readSearchUrlState } from "./lib/search";
import { formatTimeWindowLabel } from "./lib/scan-format";
import { playSound } from "./lib/sound";
import { cn } from "./lib/utils";

const MOBILE_MEDIA_QUERY = "(max-width: 1024px)";

function subscribeMobileViewport(onStoreChange: () => void): () => void {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return () => {};
  }
  const mq = window.matchMedia(MOBILE_MEDIA_QUERY);
  mq.addEventListener("change", onStoreChange);
  return () => mq.removeEventListener("change", onStoreChange);
}

function getMobileViewportSnapshot(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia(MOBILE_MEDIA_QUERY).matches;
}

import type {
  MobileBottomNavActions,
  MobileBottomNavModel,
} from "./components/app/MobileBottomNav";

interface SessionDockStore {
  get: () => SessionDockOverride | null;
  set: (next: SessionDockOverride | null) => void;
  subscribe: (listener: () => void) => () => void;
}

function createSessionDockStore(): SessionDockStore {
  let current: SessionDockOverride | null = null;
  const listeners = new Set<() => void>();
  return {
    get: () => current,
    set: (next) => {
      if (current === next) return;
      current = next;
      listeners.forEach((listener) => listener());
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

function MobileBottomNavHost({
  store,
  sessionRouteActive,
  model,
  actions,
  quickNavOpen,
  onCloseQuickNav,
}: {
  store: SessionDockStore;
  sessionRouteActive: boolean;
  model: MobileBottomNavModel;
  actions: MobileBottomNavActions;
  quickNavOpen: boolean;
  onCloseQuickNav: () => void;
}) {
  const sessionDock = useSyncExternalStore(store.subscribe, store.get, () => null);
  return (
    <Suspense fallback={null}>
      <MobileBottomNav
        model={model}
        actions={actions}
        sessionDock={sessionRouteActive ? sessionDock : null}
        quickNavOpen={quickNavOpen}
        onCloseQuickNav={onCloseQuickNav}
      />
    </Suspense>
  );
}

const MobileBottomNav = lazy(() =>
  import("./components/app/MobileBottomNav").then((module) => ({
    default: module.MobileBottomNav,
  })),
);
const MobileUtilityMenu = lazy(() =>
  import("./components/app/MobileUtilityMenu").then((module) => ({
    default: module.MobileUtilityMenu,
  })),
);

const NodePanel = lazy(() =>
  import("./components/nodes/NodePanel").then((module) => ({
    default: module.NodePanel,
  })),
);
const PricingDrawer = lazy(() =>
  import("./components/pricing/PricingDrawer").then((module) => ({
    default: module.PricingDrawer,
  })),
);
const ScanStatusNotice = lazy(() =>
  import("./components/app/ScanStatusNotice").then((module) => ({
    default: module.ScanStatusNotice,
  })),
);
const SessionSourceDetails = lazy(() =>
  import("./components/nodes/SessionSourceDetails").then((module) => ({
    default: module.SessionSourceDetails,
  })),
);
const SessionAliasDialog = lazy(() =>
  import("./components/SessionAliasDialog").then((module) => ({
    default: module.SessionAliasDialog,
  })),
);
const ShortcutHelpDialog = lazy(() =>
  import("./components/app/ShortcutHelpDialog").then((module) => ({
    default: module.ShortcutHelpDialog,
  })),
);
const CommandPalette = lazy(() =>
  import("./components/app/CommandPalette").then((module) => ({
    default: module.CommandPalette,
  })),
);

export default function App() {
  useLocale();

  const navigate = useNavigate();
  const appConfig = useAppConfig();
  const timeWindowController = useTimeWindow(appConfig.config?.window);
  const { timeWindow } = timeWindowController;
  const queryClient = useQueryClient();
  const routeMatches = useMatches();
  const location = useLocation();
  const activeMatch = routeMatches.at(-1);
  const activeRouteId = activeMatch?.id;
  const searchActiveFromUrl = useMemo(
    () => readSearchUrlState(new URLSearchParams(location.search)).active,
    [location.search],
  );
  const [lastProjectScope, setLastProjectScope] = useState<SessionProjectionScope | null>(null);
  const routeProjectScope = useMemo<SessionProjectionScope | null>(() => {
    if (activeRouteId !== APP_ROUTE_IDS.project) return null;
    const kind = activeMatch?.params.projectKind;
    const key = activeMatch?.params.projectKey;
    if (!kind || !key || !isProjectIdentityKind(kind)) return null;
    return { projectKind: kind, projectKey: key };
  }, [activeMatch?.params.projectKey, activeMatch?.params.projectKind, activeRouteId]);
  const isSessionRoute =
    activeRouteId === APP_ROUTE_IDS.session || activeRouteId === APP_ROUTE_IDS.sourceSession;
  const routeAgentKey = activeMatch?.params.agentKey?.toLowerCase();
  const routeSessionId = activeMatch?.params.sessionId;
  const routeSourceNodeId = activeMatch?.params.sourceNodeId;
  const cachedDetailKey =
    isSessionRoute && routeAgentKey && routeSessionId
      ? queryKeys.sessionDetail(routeAgentKey, routeSessionId, routeSourceNodeId)
      : null;
  const cachedDetail = cachedDetailKey
    ? queryClient.getQueryData<SessionDetail>(cachedDetailKey)
    : undefined;
  const cachedDetailStatus = cachedDetailKey
    ? queryClient.getQueryState(cachedDetailKey)?.status
    : undefined;
  const cachedDetailProjectKind = cachedDetail?.project_identity?.kind;
  const cachedDetailProjectKey = cachedDetail?.project_identity?.key;
  const cachedDetailScope: SessionProjectionScope | null =
    cachedDetailProjectKind && cachedDetailProjectKey
      ? { projectKind: cachedDetailProjectKind, projectKey: cachedDetailProjectKey }
      : null;

  const activeKnownProjectScope = routeProjectScope ?? cachedDetailScope;
  if (
    activeKnownProjectScope &&
    (lastProjectScope === null ||
      !("projectKind" in lastProjectScope) ||
      !("projectKind" in activeKnownProjectScope) ||
      lastProjectScope.projectKind !== activeKnownProjectScope.projectKind ||
      lastProjectScope.projectKey !== activeKnownProjectScope.projectKey)
  ) {
    setLastProjectScope(activeKnownProjectScope);
  }

  // Preserve the previous project scope while a session detail clicked from that project is loading.
  let warmSessionScope: SessionProjectionScope | null = null;
  if (
    isSessionRoute &&
    !cachedDetailScope &&
    cachedDetailStatus !== "error" &&
    timeWindow &&
    routeAgentKey &&
    routeSessionId &&
    lastProjectScope
  ) {
    const cachedProjection = queryClient.getQueryData<SessionProjection>(
      queryKeys.sessionProjection(timeWindow, lastProjectScope),
    );
    const targetRefKey = getSessionReferenceKey({
      agentName: routeAgentKey,
      sessionId: routeSessionId,
      sourceNodeId: routeSourceNodeId,
    });
    if (
      cachedProjection?.sessions.some(
        (item) => getSessionReferenceKey(item.reference) === targetRefKey,
      )
    ) {
      warmSessionScope = lastProjectScope;
    }
  }

  const cachedAgents = timeWindow
    ? queryClient.getQueryData<AgentInfo[]>(queryKeys.agentCatalog(timeWindow))
    : undefined;
  const isKnownMissingAgent =
    activeRouteId === APP_ROUTE_IDS.agent &&
    cachedAgents !== undefined &&
    (!routeAgentKey || !cachedAgents.some((a) => a.name.toLowerCase() === routeAgentKey));

  const routeAgentScope = useMemo<SessionProjectionScope | null>(
    () =>
      activeRouteId === APP_ROUTE_IDS.agent && routeAgentKey && !isKnownMissingAgent
        ? { agent: routeAgentKey }
        : null,
    [activeRouteId, isKnownMissingAgent, routeAgentKey],
  );
  const sessionFallbackAgentScope = useMemo<SessionProjectionScope | null>(
    () => (isSessionRoute && routeAgentKey ? { agent: routeAgentKey } : null),
    [isSessionRoute, routeAgentKey],
  );

  // Scoped routes (project, agent, session) fetch only their active project or agent
  // instead of paginating the entire account. Root/projects render from aggregates.
  let sessionMode: SessionProjectionMode;
  let sessionScope: SessionProjectionScope | null;
  if (searchActiveFromUrl) {
    sessionMode = "background";
    sessionScope = null;
  } else if (
    activeRouteId === APP_ROUTE_IDS.root ||
    activeRouteId === APP_ROUTE_IDS.projects ||
    activeRouteId === APP_ROUTE_IDS.notFound
  ) {
    sessionMode = "off";
    sessionScope = null;
  } else if (activeRouteId === APP_ROUTE_IDS.project) {
    sessionMode = routeProjectScope ? "blocking" : "off";
    sessionScope = routeProjectScope;
  } else if (activeRouteId === APP_ROUTE_IDS.agent) {
    sessionMode = isKnownMissingAgent ? "background" : "blocking";
    sessionScope = routeAgentScope;
  } else if (isSessionRoute) {
    if (cachedDetailScope) {
      sessionMode = "background";
      sessionScope = cachedDetailScope;
    } else if (warmSessionScope) {
      sessionMode = "background";
      sessionScope = warmSessionScope;
    } else if (cachedDetailStatus === "error" || cachedDetail != null) {
      sessionMode = "background";
      sessionScope = sessionFallbackAgentScope;
    } else {
      sessionMode = "off";
      sessionScope = null;
    }
  } else {
    sessionMode = "blocking";
    sessionScope = null;
  }

  const sessionStore = useSessionStore(
    timeWindow,
    activeRouteId === APP_ROUTE_IDS.root,
    sessionMode,
    sessionScope,
  );
  const {
    activeAgents,
    agentCatalog,
    sessions,
    sessionCount,
    sessionListLoad,
    projects,
    projectPage,
    projectsError,
    projectsLoading,
    window: loadedWindow,
    validAgentKeys,
    agentNameMap,
    reload,
    applyLiveEvent,
    resyncLiveState,
    retryProjects,
    retrySessions,
  } = sessionStore;
  const loading = appConfig.loading || (!appConfig.error && sessionStore.loading);
  const error = appConfig.error ?? sessionStore.error;
  const retryLoad = appConfig.error ? appConfig.retry : sessionStore.retryLoad;
  const isMobileViewport = useSyncExternalStore(
    subscribeMobileViewport,
    getMobileViewportSnapshot,
    () => false,
  );

  useEffect(() => {
    preloadRouteChunk(location.pathname);
  }, [location.pathname]);
  const setScanStatus = useScanStatusPublisher();
  const hasScanIssue = useHasScanStatusIssue();
  const hubEnabled = Boolean(appConfig.config?.hubEnabled);
  const [nodesPanelOpen, setNodesPanelOpen] = useState(false);
  const modelPricing = useModelPricing(timeWindow, appConfig.config != null);
  const pricingOverrides = modelPricing.overrides ?? [];
  const pricingUnmatchedError = modelPricing.unmatched.status === "error";
  const pricingOverridesError = modelPricing.overridesError;
  const pricingError = pricingUnmatchedError || pricingOverridesError;
  const unmatchedModelCount =
    modelPricing.unmatched.status === "ready" ? modelPricing.unmatched.models.length : undefined;
  const officialAvailableCount = pricingOverrides.filter(
    (item) => item.officialPriceAvailable,
  ).length;
  const pricingAttentionCount =
    (unmatchedModelCount ?? 0) +
    pricingOverrides.filter((item) => item.officialPriceAvailable || item.targetMissing).length;
  const pricingPending = modelPricing.unmatched.status === "pending" && !pricingError;
  const retryPricing = useCallback(() => {
    if (pricingUnmatchedError) modelPricing.retryUnmatched();
    if (pricingOverridesError) modelPricing.retryOverrides();
  }, [modelPricing, pricingOverridesError, pricingUnmatchedError]);
  const [pricingDrawerOpen, setPricingDrawerOpen] = useState(false);
  const [pricingDrawerMounted, setPricingDrawerMounted] = useState(false);
  const [pricingDrawerTab, setPricingDrawerTab] = useState<PricingDrawerTab>("unmatched");
  const [pricingNoticeDismissed, setPricingNoticeDismissed] = useState(false);
  const openPricingDrawer = useCallback((tab: PricingDrawerTab) => {
    setPricingDrawerTab(tab);
    setPricingDrawerMounted(true);
    setPricingDrawerOpen(true);
  }, []);
  const [shortcutHelpOpen, setShortcutHelpOpen] = useState(false);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [commandPaletteMounted, setCommandPaletteMounted] = useState(false);
  const openCommandPalette = useCallback(() => {
    setShortcutHelpOpen(false);
    setCommandPaletteMounted(true);
    setCommandPaletteOpen(true);
  }, []);
  const closeCommandPalette = useCallback(() => setCommandPaletteOpen(false), []);
  const toggleCommandPalette = useCallback(() => {
    setShortcutHelpOpen(false);
    setCommandPaletteMounted(true);
    setCommandPaletteOpen((open) => !open);
  }, []);
  const [sessionDockStore] = useState(createSessionDockStore);
  const setSessionDock = sessionDockStore.set;
  const [openSessionReceipt, setOpenSessionReceipt] = useState<(() => void) | null>(null);
  const [quickNavPath, setQuickNavPath] = useState<string | null>(null);
  const quickNavOpen = quickNavPath === location.pathname;
  const toggleQuickNav = useCallback(
    () => setQuickNavPath((cur) => (cur === location.pathname ? null : location.pathname)),
    [location.pathname],
  );
  const closeQuickNav = useCallback(() => setQuickNavPath(null), []);
  const {
    sidebarCollapsed,
    theme,
    soundEnabled,
    singleKeyShortcutsEnabled,
    setSidebarCollapsed,
    setTheme,
    setSoundEnabled,
    setSingleKeyShortcutsEnabled,
  } = useUiPreferences();
  const resolvedTheme = useTheme(theme);
  const { copySessionAsMarkdown, sessionCopyNotice } = useCopySessionAsMarkdown();

  const viewState = useMemo(
    () => viewStateFromRouteMatches(routeMatches, validAgentKeys),
    [routeMatches, validAgentKeys],
  );

  const targetMessageIndexFromHash = /^#message-\d+$/.test(location.hash)
    ? Number(location.hash.slice("#message-".length))
    : undefined;
  const sessionDetail = useSessionDetail(viewState, targetMessageIndexFromHash);
  const sessionPhase = sessionDetail.phase;
  const session = sessionPhase.kind === "ready" ? sessionPhase.session : null;

  useEffect(() => {
    logClientEvent("route.change", {
      mode: viewState.mode,
      agent: viewState.activeAgentKey,
      session: viewState.activeSessionId,
    });
  }, [location.pathname, viewState.mode, viewState.activeAgentKey, viewState.activeSessionId]);

  const activeProjectKind = viewState.mode === "project" ? viewState.activeProjectKind : null;
  const activeProjectKey = viewState.mode === "project" ? viewState.activeProjectKey : null;

  const activeProjectIdentityKey =
    activeProjectKind && activeProjectKey
      ? getProjectIdentityKey({ kind: activeProjectKind, key: activeProjectKey })
      : null;
  const activeProjectIdentity =
    activeProjectKind && activeProjectKey
      ? { kind: activeProjectKind, key: activeProjectKey }
      : null;
  const projectLookup = useProjectLookup(loadedWindow, activeProjectIdentity, projects);
  const resolvedProjects = useMemo(() => {
    if (!projectLookup.project || projects.includes(projectLookup.project)) return projects;
    return [...projects, projectLookup.project];
  }, [projectLookup.project, projects]);

  const sessionIndexes = useMemo(
    () => buildSessionIndexes(sessions, activeAgents, resolvedProjects),
    [sessions, activeAgents, resolvedProjects],
  );

  const search = useSessionSearch(
    sessionIndexes,
    loadedWindow,
    sessionListLoad.status === "loading" && sessions.length === 0,
  );
  const searchControlsRef = useRef<SearchControlsHandle>(null);
  const {
    activeSearchQuery,
    searchMode,
    searchState,
    searchResults,
    searchLoading,
    selectedSearchIndex,
    selectionStore,
    getSelectedSearchIndex,
    scrollResultIntoView,
    setSelectedSearchIndex,
    openSearch,
    submitSearch,
    closeSearch,
  } = search;
  const openSearchAndFocus = useCallback(() => {
    openSearch();
    searchControlsRef.current?.focusAndSelect();
  }, [openSearch]);
  const openFullSearchFromPalette = useCallback(
    (query: string) => {
      setCommandPaletteOpen(false);
      submitSearch(query);
    },
    [submitSearch],
  );
  const recentPaletteSessions = useMemo(
    () =>
      commandPaletteMounted && sessionScope === null
        ? buildLocalRecentResults(sessionIndexes, {}, undefined).slice(0, 8)
        : [],
    [commandPaletteMounted, sessionIndexes, sessionScope],
  );
  const clearSearchInput = useCallback(() => {
    searchControlsRef.current?.clear();
  }, []);
  const isSearchMode = searchMode;
  const detailHighlightQuery = isSearchMode
    ? activeSearchQuery
    : typeof location.state === "object" &&
        location.state !== null &&
        "searchQuery" in location.state &&
        typeof location.state.searchQuery === "string"
      ? location.state.searchQuery
      : "";
  const clearDetailHighlight = useCallback(() => {
    if (
      typeof location.state !== "object" ||
      location.state === null ||
      !("searchQuery" in location.state)
    ) {
      return;
    }
    const nextEntries = Object.entries(location.state).filter(([key]) => key !== "searchQuery");
    navigate(
      { pathname: location.pathname, search: location.search, hash: location.hash },
      {
        replace: true,
        preventScrollReset: true,
        state: nextEntries.length > 0 ? Object.fromEntries(nextEntries) : null,
      },
    );
  }, [location.hash, location.pathname, location.search, location.state, navigate]);

  const bookmarks = useBookmarks();
  const {
    bookmarkedSessions,
    loading: bookmarksLoading,
    error: bookmarksError,
    isSessionBookmarked,
    toggleBookmark,
    refresh: refreshBookmarks,
  } = bookmarks;
  const [removedBookmarkToast, setRemovedBookmarkToast] = useState<{
    id: string;
    bookmark: BookmarkView;
  } | null>(null);
  const removedBookmarkTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (removedBookmarkTimerRef.current !== null) {
        window.clearTimeout(removedBookmarkTimerRef.current);
      }
    };
  }, []);

  const clearRemovedBookmarkToast = useCallback(() => {
    if (removedBookmarkTimerRef.current !== null) {
      window.clearTimeout(removedBookmarkTimerRef.current);
      removedBookmarkTimerRef.current = null;
    }
    setRemovedBookmarkToast(null);
  }, []);

  const handleToggleBookmarkWithUndo = useCallback(
    (bookmark: BookmarkView) => {
      const wasBookmarked = isSessionBookmarked(
        bookmark.reference.agentName,
        bookmark.reference.sessionId,
        bookmark.reference.sourceNodeId,
      );
      if (wasBookmarked) {
        const toastId = `bookmark-undo:${Date.now()}`;
        toggleBookmark(bookmark, {
          onError: () => {
            setRemovedBookmarkToast((current) => {
              if (current?.id !== toastId) return current;
              if (removedBookmarkTimerRef.current !== null) {
                window.clearTimeout(removedBookmarkTimerRef.current);
                removedBookmarkTimerRef.current = null;
              }
              return null;
            });
          },
        });
        if (removedBookmarkTimerRef.current !== null) {
          window.clearTimeout(removedBookmarkTimerRef.current);
        }
        setRemovedBookmarkToast({ id: toastId, bookmark });
        removedBookmarkTimerRef.current = window.setTimeout(() => {
          removedBookmarkTimerRef.current = null;
          setRemovedBookmarkToast(null);
        }, 4500);
      } else {
        toggleBookmark(bookmark);
        clearRemovedBookmarkToast();
      }
    },
    [clearRemovedBookmarkToast, isSessionBookmarked, toggleBookmark],
  );

  const handleToggleSessionBookmarkWithUndo = useCallback(
    (sessionItem: SessionHead, agentKey: string) => {
      handleToggleBookmarkWithUndo(toBookmarkView(sessionItem, agentKey));
    },
    [handleToggleBookmarkWithUndo],
  );

  const actionToasts = useMemo<AppToastItem[]>(() => {
    if (!removedBookmarkToast) return [];
    return [
      {
        id: removedBookmarkToast.id,
        message: t("Removed from bookmarks"),
        durationMs: 4500,
        action: {
          label: t("Undo"),
          onClick: () => {
            const target = removedBookmarkToast.bookmark;
            clearRemovedBookmarkToast();
            if (
              !isSessionBookmarked(
                target.reference.agentName,
                target.reference.sessionId,
                target.reference.sourceNodeId,
              )
            ) {
              toggleBookmark(target);
            }
          },
        },
      },
    ];
  }, [clearRemovedBookmarkToast, isSessionBookmarked, removedBookmarkToast, toggleBookmark]);
  const sessionsError =
    sessionListLoad.status === "failed"
      ? t("Session loading failed. Displayed sessions may be incomplete or out of date.")
      : null;
  useWindowLoadTelemetry({
    window: timeWindow,
    pending:
      appConfig.loading || (!appConfig.error && (sessionStore.loadPending || bookmarksLoading)),
    error: error ?? sessionsError ?? sessionStore.loadError ?? bookmarksError,
    agentCount: sessionStore.agents.length,
    sessionCount,
  });

  const [projectAgentFilter, setProjectAgentFilter] = useState<{
    identityKey: string;
    agentKey?: string;
  } | null>(null);
  const selectedProjectAgent =
    projectAgentFilter?.identityKey === activeProjectIdentityKey
      ? projectAgentFilter?.agentKey
      : undefined;
  const selectProjectAgent = useCallback(
    (agentKey?: string) => {
      setProjectAgentFilter(
        activeProjectIdentityKey ? { identityKey: activeProjectIdentityKey, agentKey } : null,
      );
    },
    [activeProjectIdentityKey],
  );
  const sourceNodes = useNodes();
  const sidebar = useSidebarModel({
    viewState,
    sessionIndexes,
    session,
    agents: activeAgents,
    projects: resolvedProjects,
    selectedProjectAgent,
    isSessionBookmarked,
  });
  const {
    activeAgent,
    activeProject,
    activeProjectSessions,
    selectedProjectNavigation,
    sidebarSessions,
    bookmarkedSidebarSessionReferences,
  } = sidebar;
  const selectedProjectNavigationIdentity = selectedProjectNavigation?.identity ?? null;
  const selectedProjectNavigationId = selectedProjectNavigation?.identityKey ?? null;

  const handleSelectFlatSidebarSession = useCallback(
    (sessionItem: SessionHead) => {
      navigate(getSessionRoutePath(sessionItem));
    },
    [navigate],
  );

  const handleToggleSidebarSessionBookmark = useCallback(
    (sessionItem: SessionHead) => {
      handleToggleSessionBookmarkWithUndo(sessionItem, getSessionAgentKey(sessionItem));
    },
    [handleToggleSessionBookmarkWithUndo],
  );

  const handleCopySessionAsMarkdown = useCallback(
    (sessionHead: SessionHead) => {
      void copySessionAsMarkdown(sessionHead);
    },
    [copySessionAsMarkdown],
  );

  const { liveNotice } = useLiveSync({
    applyLiveEvent,
    resyncLiveState,
    setScanStatus,
    enabled: !loading,
  });

  const sessionAliases = useSessionAliasDialog(reload);

  const sessionSourceNodeId =
    viewState.mode === "session" && session ? (session.reference.sourceNodeId ?? "local") : null;
  const parentSessionReference =
    viewState.mode === "session" ? (session?.parent_reference ?? null) : null;
  const parentSession = parentSessionReference
    ? (sessionIndexes.byRouteKey.get(getSessionReferenceKey(parentSessionReference)) ?? null)
    : null;
  const parentSessionPath = parentSession ? sessionRoutePath(parentSession.reference) : null;
  const routeHeader = buildRouteHeaderModel({
    viewState,
    isSearchMode,
    searchResultCount:
      searchState.status === "loaded" && !searchLoading ? searchResults.length : null,
    projectCount: projectPage.summary.projects,
    activeProject: activeProject?.project ?? null,
    activeAgent,
    sidebarSessionCount: sidebarSessions.length,
    session,
    parentSession,
    sessionError:
      sessionPhase.kind === "missing" || sessionPhase.kind === "load-failed"
        ? sessionPhase.kind
        : null,
    sessionSourceLabel: sessionSourceNodeId
      ? sourceName(sessionSourceNodeId, sourceNodes.data?.nodes)
      : null,
    selectedProjectIdentity: selectedProjectNavigationIdentity,
    selectedProject: selectedProjectNavigation?.project ?? null,
  });

  const overview = {
    window: loadedWindow,
    rangePreset: timeWindowController.preset ?? "all",
    unmatchedModelCount,
    onOpenPricing: () => openPricingDrawer("unmatched"),
  };
  const bookmarkActions = {
    isBookmarked: bookmarks.isSessionBookmarked,
    toggleSessionBookmark: handleToggleSessionBookmarkWithUndo,
  };
  let routeContent: AppRouteModel;
  switch (viewState.mode) {
    case "root":
      routeContent = {
        ...viewState,
        agentCatalog,
        projectCount: projectPage.summary.projects,
        overview,
      };
      break;
    case "projects":
      routeContent = {
        ...viewState,
        agentCatalog,
        projectsLoad: {
          loading: projectsLoading,
          error: projectsError,
          retry: () => void retryProjects(),
        },
        window: loadedWindow,
      };
      break;
    case "project":
      routeContent = {
        ...viewState,
        agentCatalog,
        project: activeProject?.project ?? null,
        projectLoad: {
          loading: projectLookup.loading,
          error: projectLookup.error,
          retry: () => void projectLookup.retry(),
        },
        sessions: activeProjectSessions,
        agentFilter: {
          selectedAgent: selectedProjectAgent,
          onChangeAgent: selectProjectAgent,
        },
        overview,
      };
      break;
    case "agent":
      routeContent = {
        ...viewState,
        agents: activeAgents,
        agentCatalog,
        sessions: sessionIndexes.byLandingAgent.get(viewState.activeAgentKey) ?? [],
        bookmarks: bookmarkActions,
      };
      break;
    case "session":
      routeContent = {
        ...viewState,
        agents: activeAgents,
        agentCatalog,
        sessions: sessionIndexes.byLandingAgent.get(viewState.activeAgentKey) ?? [],
        bookmarks: bookmarkActions,
        detail: {
          phase: sessionPhase,
          retry: () => void sessionDetail.refresh(),
        },
        detailHighlightQuery,
        onClearDetailHighlight: clearDetailHighlight,
        childSessionsByParentRouteKey: sessionIndexes.childrenByParentRouteKey,
        singleKeyShortcutsEnabled,
      };
      break;
    case "missingAgent":
      routeContent = {
        ...viewState,
        agents: activeAgents,
        agentCatalog,
        sessions: sessionIndexes.landingSessions,
        bookmarks: bookmarkActions,
      };
      break;
    case "invalidRoute":
      routeContent = viewState;
      break;
  }

  const content = (
    <AppRouteContent
      load={{ loading, error, retry: () => void retryLoad() }}
      route={routeContent}
      search={{
        active: search.searchMode,
        query: search.activeSearchQuery,
        state: search.searchState,
        agentNameMap,
        agents: activeAgents,
        projectOptions: search.projectOptions,
        projectDisplayNames: search.projectDisplayNames,
        filters: search.searchFilters,
        onChangeFilters: search.setSearchFilters,
        onClose: search.closeSearch,
        onRetry: search.retrySearch,
        selectedIndex: search.selectedSearchIndex,
        selectionStore,
        onSelectIndex: search.selectSearchIndex,
        scrollResultIntoView,
        registerResultRef: search.registerResultRef,
        controls: searchControlsRef,
        onSubmit: submitSearch,
        singleKeyShortcutsEnabled,
      }}
    />
  );

  useKeyboardShortcuts({
    viewState,
    navigate,
    selectedProjectNavigationIdentity,
    parentSessionPath,
    shortcutHelpOpen,
    setShortcutHelpOpen,
    commandPaletteOpen,
    onToggleCommandPalette: toggleCommandPalette,
    isSearchMode,
    activeSearchQuery,
    searchResults,
    selectedSearchIndex,
    getSelectedSearchIndex,
    setSelectedSearchIndex,
    clearSearchInput,
    openSearch: openSearchAndFocus,
    closeSearch,
    singleKeyShortcutsEnabled,
  });

  const showShortcutHelp = useCallback(() => setShortcutHelpOpen(true), []);
  const sessionRouteActive = !isSearchMode && viewState.mode === "session";
  const resumeSession =
    sessionRouteActive && session
      ? {
          resumeCommandPrefix:
            findAgent(agentCatalog, viewState.activeAgentKey)?.resumeCommandPrefix ?? null,
          sessionId: session.reference.sessionId,
          directory: session.directory,
        }
      : null;
  const sessionBack =
    sessionRouteActive && viewState.activeAgentKey
      ? parentSessionPath
        ? { to: parentSessionPath, label: t("Parent session") }
        : selectedProjectNavigationIdentity
          ? { to: getProjectPath(selectedProjectNavigationIdentity), label: t("Back to project") }
          : { to: agentRoutePath(viewState.activeAgentKey), label: t("Back to sessions") }
      : null;
  const sessionLoadNotice =
    !loading && !error && sessionListLoad.status !== "complete" ? sessionListLoad : null;
  const resumeDescriptionId = useId();

  const searchExitButton = isSearchMode ? (
    <button
      type="button"
      onClick={closeSearch}
      className="inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-sidebar-accent)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
    >
      <kbd
        aria-hidden
        className="hidden h-[18px] items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)] sm:inline-flex"
      >
        Esc
      </kbd>
      {t("Exit search")}
    </button>
  ) : null;

  let headerActions: ReactNode = searchExitButton;
  if (sessionRouteActive && session && resumeSession) {
    const agentKey = viewState.activeAgentKey;
    headerActions = (
      <SessionHeaderActions
        back={sessionBack}
        bookmarked={isSessionBookmarked(
          agentKey,
          session.reference.sessionId,
          session.reference.sourceNodeId,
        )}
        onToggleBookmark={() => handleToggleSessionBookmarkWithUndo(session, agentKey)}
        onRename={() => sessionAliases.openSession(session)}
        onCopyAsMarkdown={() => void copySessionAsMarkdown(session)}
        onOpenReceipt={openSessionReceipt}
        resume={resumeSession}
        resumeDescriptionId={resumeDescriptionId}
      />
    );
  } else if (!sessionRouteActive && timeWindow && timeWindowController.preset) {
    headerActions = (
      <>
        {searchExitButton}
        <TimeRangeControl
          window={timeWindow}
          preset={timeWindowController.preset}
          customFrom={timeWindowController.customFrom}
          customTo={timeWindowController.customTo}
          onSelectPreset={timeWindowController.selectPreset}
          onSelectCustom={timeWindowController.selectCustom}
        />
        {viewState.mode === "root" && !isSearchMode ? (
          <button
            type="button"
            onClick={showShortcutHelp}
            className="hidden h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-sidebar-accent)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none sm:inline-flex"
          >
            {singleKeyShortcutsEnabled ? (
              <kbd className="inline-flex h-[18px] items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)]">
                ?
              </kbd>
            ) : null}
            {t("Shortcuts")}
          </button>
        ) : null}
      </>
    );
  }

  const isDashboardOrSearch = viewState.mode === "root" || isSearchMode;
  const scanStatusVisible =
    appConfig.config != null && !hubEnabled && (isDashboardOrSearch || hasScanIssue);
  const pricingNoticeVisible =
    appConfig.config != null &&
    !pricingNoticeDismissed &&
    (pricingAttentionCount > 0 || pricingError);
  const sidebarPricingTab: PricingDrawerTab = pricingUnmatchedError
    ? "unmatched"
    : pricingOverridesError
      ? "overrides"
      : (unmatchedModelCount ?? 0) === 0 &&
          (officialAvailableCount > 0 || pricingOverrides.length > 0)
        ? "overrides"
        : "unmatched";
  const showSessionHeroSkeleton =
    !routeHeader.hero && sessionRouteActive && sessionPhase.kind === "loading";
  const intro = routeHeader.hero ? (
    <AppPageHero hero={routeHeader.hero}>
      {sessionSourceNodeId ? (
        <Suspense fallback={<div aria-hidden="true" className="mt-2 h-16" />}>
          <SessionSourceDetails
            sourceNodeId={sessionSourceNodeId}
            canResume={Boolean(resumeSession?.resumeCommandPrefix)}
            resumeDescriptionId={resumeDescriptionId}
          />
        </Suspense>
      ) : null}
    </AppPageHero>
  ) : showSessionHeroSkeleton ? (
    <div aria-hidden="true" className="space-y-2 pb-1">
      <div className="skeleton-shimmer h-3 w-36 rounded-sm" />
      <div className="skeleton-shimmer h-7 w-72 max-w-full rounded-sm" />
      <div className="skeleton-shimmer h-3.5 w-64 max-w-full rounded-sm" />
    </div>
  ) : undefined;
  const hasFloatingNotices = Boolean(
    scanStatusVisible || pricingNoticeVisible || hubEnabled || sessionLoadNotice || liveNotice,
  );
  const floatingNotices = hasFloatingNotices ? (
    <>
      {liveNotice ? (
        <div
          role="status"
          className="inline-flex max-w-full flex-wrap items-center gap-2 rounded-[10px] border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2 text-xs font-medium text-[var(--console-text-secondary)] shadow-[var(--shadow-overlay)]"
        >
          <span>{liveNotice}</span>
        </div>
      ) : null}
      {scanStatusVisible ? (
        <Suspense fallback={null}>
          <ScanStatusNotice visible issuesOnly={!isDashboardOrSearch} />
        </Suspense>
      ) : null}
      {pricingNoticeVisible ? (
        <PricingNotice
          visible
          attentionCount={pricingAttentionCount}
          unmatchedCount={unmatchedModelCount ?? 0}
          officialAvailableCount={officialAvailableCount}
          unmatchedError={pricingUnmatchedError}
          overridesError={pricingOverridesError}
          onRetry={retryPricing}
          onOpenPricing={openPricingDrawer}
          onDismiss={() => setPricingNoticeDismissed(true)}
        />
      ) : null}
      {hubEnabled ? (
        <HubStatusNotice
          sidebarCollapsed={sidebarCollapsed}
          onManage={() => setNodesPanelOpen(true)}
        />
      ) : null}
      {sessionLoadNotice ? (
        <div
          role={sessionLoadNotice.status === "failed" ? "alert" : "status"}
          className="flex max-w-full flex-wrap items-center gap-2 rounded-[10px] border border-[var(--console-warning-border)] bg-[var(--console-warning-bg)] px-3 py-2 text-xs text-[var(--console-warning)] shadow-[var(--shadow-overlay)]"
        >
          <span>{sessionsError ?? t("Loading sessions… Results are not yet complete.")}</span>
          {sessionLoadNotice.status === "failed" ? (
            <button
              type="button"
              disabled={sessionLoadNotice.retrying}
              onClick={() => void retrySessions()}
              className="rounded-md border border-current px-2 py-0.5 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
            >
              {t("Retry session load")}
            </button>
          ) : null}
        </div>
      ) : null}
    </>
  ) : null;

  const parentBreadcrumb =
    routeHeader.breadcrumbs.length >= 2
      ? routeHeader.breadcrumbs[routeHeader.breadcrumbs.length - 2]
      : null;
  const mobileSessionBack = sessionRouteActive
    ? parentBreadcrumb?.to
      ? { to: parentBreadcrumb.to, label: parentBreadcrumb.label, mono: parentBreadcrumb.mono }
      : sessionBack
        ? { to: sessionBack.to, label: sessionBack.label, mono: false }
        : null
    : null;
  const mobileSessionBackLink = mobileSessionBack ? (
    <Link
      to={mobileSessionBack.to}
      className="inline-flex min-w-0 items-center gap-1 rounded-md py-1 pr-1.5 pl-0.5 text-[13px] font-medium text-[var(--console-text)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
    >
      <ChevronLeft aria-hidden="true" className="size-4 shrink-0 text-[var(--console-muted)]" />
      <span className={mobileSessionBack.mono ? "console-mono truncate" : "truncate"}>
        {mobileSessionBack.label}
      </span>
    </Link>
  ) : undefined;

  const mobileScrollReady =
    !loading &&
    (viewState.mode === "session"
      ? sessionPhase.kind !== "loading"
      : viewState.mode === "projects"
        ? !projectsLoading
        : true);
  const isRestoringSavedScroll = useMobileScrollRestoration(mobileScrollReady);
  const mobileSessionDockValue = useMemo(
    () => ({
      setSessionDock,
      setOpenReceipt: setOpenSessionReceipt,
      toggleQuickNav,
      quickNavOpen,
      closeQuickNav,
      isRestoringSavedScroll,
      isMobileViewport,
    }),
    [
      setSessionDock,
      toggleQuickNav,
      quickNavOpen,
      closeQuickNav,
      isRestoringSavedScroll,
      isMobileViewport,
    ],
  );

  return (
    <ResolvedThemeContext.Provider value={resolvedTheme}>
      <MobileSessionDockContext.Provider value={mobileSessionDockValue}>
        <div className="console-ui relative flex min-h-dvh flex-col bg-[var(--console-bg)] text-[var(--console-text)] min-[1025px]:h-dvh min-[1025px]:flex-row min-[1025px]:overflow-hidden min-[1025px]:bg-[var(--console-sidebar-bg)]">
          <a
            href="#main"
            className="sr-only rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-3 py-1.5 text-xs text-[var(--console-text)] focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[60] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none"
          >
            {t("Skip to content")}
          </a>
          <ScanStatusAnnouncement visible={scanStatusVisible} issuesOnly={!isDashboardOrSearch} />
          <AppSidebar
            model={{
              sidebarCollapsed,
              viewState,
              agentCatalog,
              projects: resolvedProjects,
              projectCount: projectPage.summary.projects,
              projectsError,
              projectsLoading,
              selectedProjectNavigationId,
              bookmarkedSessions,
              bookmarksError,
              bookmarksLoading,
              sidebarSessions,
              sidebarSessionLookup: sidebar.sidebarSessionLookup,
              bookmarkedSidebarSessionReferences,
              sourceNodes: sourceNodes.data?.nodes,
              isSearchMode,
              shortcutHelpOpen,
              commandPaletteOpen,
              hubEnabled,
              sessionCount,
              pricingAttentionCount: pricingPending ? null : pricingAttentionCount,
              pricingError,
              theme,
              soundEnabled,
              singleKeyShortcutsEnabled,
            }}
            actions={{
              onCollapse: () => {
                setSidebarCollapsed(true);
                playSound("toggle.off");
              },
              onToggleBookmark: handleToggleBookmarkWithUndo,
              onSelectFlatSidebarSession: handleSelectFlatSidebarSession,
              onCopySessionAsMarkdown: handleCopySessionAsMarkdown,
              onToggleSidebarSessionBookmark: handleToggleSidebarSessionBookmark,
              onRenameSession: sessionAliases.openSession,
              onRenameBookmarkedSession: sessionAliases.openBookmark,
              onRetryProjects: () => void retryProjects(),
              onRetryBookmarks: () => void refreshBookmarks(),
              onOpenSearch: openCommandPalette,
              onOpenPricing: () => openPricingDrawer(sidebarPricingTab),
              onManageNodes: () => setNodesPanelOpen(true),
              onChangeTheme: setTheme,
              onChangeSoundEnabled: setSoundEnabled,
              onShowShortcuts: showShortcutHelp,
            }}
          />

          <main
            id="main"
            tabIndex={-1}
            className={cn(
              "flex min-w-0 flex-1 flex-col bg-[var(--console-bg)] outline-none min-[1025px]:my-2 min-[1025px]:mr-2 min-[1025px]:ml-2 min-[1025px]:overflow-hidden min-[1025px]:rounded-lg min-[1025px]:border min-[1025px]:border-[var(--console-border)]",
              !sidebarCollapsed && "min-[1025px]:ml-0",
            )}
          >
            <AppPageHeader
              route={routeHeader}
              sidebarCollapsed={sidebarCollapsed}
              onExpandSidebar={() => {
                setSidebarCollapsed(false);
                playSound("toggle.on");
              }}
              mobileLeft={mobileSessionBackLink}
              actions={headerActions}
              mobileUtility={
                !sessionRouteActive && isMobileViewport ? (
                  <Suspense fallback={<div aria-hidden="true" className="size-8 shrink-0" />}>
                    <MobileUtilityMenu
                      hubEnabled={hubEnabled}
                      sessionCount={sessionCount}
                      pricingAttentionCount={pricingPending ? null : pricingAttentionCount}
                      pricingError={pricingError}
                      onOpenPricing={() => openPricingDrawer(sidebarPricingTab)}
                      onManageNodes={() => setNodesPanelOpen(true)}
                      theme={theme}
                      onChangeTheme={setTheme}
                      soundEnabled={soundEnabled}
                      onChangeSoundEnabled={setSoundEnabled}
                    />
                  </Suspense>
                ) : undefined
              }
            />
            <AppMainContent
              locationPath={location.pathname}
              mode={viewState.mode}
              searchActive={isSearchMode}
              sessionCount={sessionCount}
              intro={intro}
            >
              {content}
            </AppMainContent>
            <AppToasts
              messages={[sessionCopyNotice]}
              toasts={actionToasts}
              notices={floatingNotices}
            />
          </main>
          {isMobileViewport ? (
            <MobileBottomNavHost
              store={sessionDockStore}
              sessionRouteActive={sessionRouteActive}
              model={{
                viewState,
                isSearchMode,
                projects: resolvedProjects,
                projectCount: projectPage.summary.projects,
                projectsLoading,
                projectsError,
                selectedProjectNavigationId,
                bookmarkedSessions,
                bookmarksLoading,
                bookmarksError,
                agentCatalog,
              }}
              actions={{
                onOpenSearch: openSearchAndFocus,
                onCloseSearch: closeSearch,
                onRetryProjects: () => void retryProjects(),
                onRetryBookmarks: () => void refreshBookmarks(),
                onToggleBookmark: handleToggleBookmarkWithUndo,
                onCopySessionAsMarkdown: (sessionHead) => void copySessionAsMarkdown(sessionHead),
                onRenameBookmarkedSession: sessionAliases.openBookmark,
              }}
              quickNavOpen={quickNavOpen}
              onCloseQuickNav={closeQuickNav}
            />
          ) : null}
          {nodesPanelOpen ? (
            <Suspense fallback={null}>
              <NodePanel onClose={() => setNodesPanelOpen(false)} />
            </Suspense>
          ) : null}
          {pricingDrawerMounted ? (
            <Suspense fallback={null}>
              <PricingDrawer
                open={pricingDrawerOpen}
                onOpenChange={setPricingDrawerOpen}
                initialTab={pricingDrawerTab}
                agentCatalog={agentCatalog}
                pricing={modelPricing}
                scopeLabel={formatTimeWindowLabel(timeWindow)}
                sessionCount={sessionCount}
              />
            </Suspense>
          ) : null}
          {commandPaletteMounted ? (
            <Suspense fallback={null}>
              <CommandPalette
                open={commandPaletteOpen}
                onClose={closeCommandPalette}
                onOpenFullSearch={openFullSearchFromPalette}
                agentCatalog={agentCatalog}
                projectDisplayNames={sessionIndexes.projectDisplayNames}
                recentSessions={recentPaletteSessions}
                bookmarkedSessions={bookmarkedSessions}
                timeWindow={loadedWindow}
              />
            </Suspense>
          ) : null}
          {shortcutHelpOpen ? (
            <Suspense fallback={null}>
              <ShortcutHelpDialog
                open={shortcutHelpOpen}
                onClose={() => setShortcutHelpOpen(false)}
                singleKeyShortcutsEnabled={singleKeyShortcutsEnabled}
                onChangeSingleKeyShortcutsEnabled={setSingleKeyShortcutsEnabled}
              />
            </Suspense>
          ) : null}
          {sessionAliases.target ? (
            <Suspense fallback={null}>
              <SessionAliasDialog
                target={sessionAliases.target}
                onClose={sessionAliases.close}
                onSave={sessionAliases.save}
                onRemove={sessionAliases.remove}
              />
            </Suspense>
          ) : null}
        </div>
      </MobileSessionDockContext.Provider>
    </ResolvedThemeContext.Provider>
  );
}
