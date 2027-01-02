import {
  Loading,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  lazy,
  onSettled,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import { useLocation, useNavigate, useRouteMatches } from "@solidjs/router";
import type { AgentInfo, BookmarkView, SessionDetail, SessionHead } from "@codesesh/contract";
import { t } from "./i18n/translate";
import { logClientEvent } from "./lib/api";
import {
  agentRoutePath,
  buildSessionIndexes,
  getSessionAgentKey,
  getSessionReferenceKey,
  getSessionRoutePath,
  sessionRoutePath,
} from "./lib/session-indexes";
import { viewStateFromRouteMatches, type ViewState } from "./lib/view-state";
import { useQueryClient } from "./lib/solid-query";
import { Link } from "./lib/router-link";
import { findAgent } from "./lib/agents";
import { toBookmarkView } from "./lib/bookmarks";
import { getProjectIdentityKey, getProjectPath, isProjectIdentityKind } from "./lib/projects";
import { queryKeys } from "./lib/query-keys";
import { APP_ROUTE_IDS } from "./lib/app-routes";
import { buildLocalRecentResults, readSearchUrlState } from "./lib/search";
import { formatTimeWindowLabel } from "./lib/scan-format";
import { playSound } from "./lib/sound";
import { cn } from "./lib/utils";
import { buildRouteHeaderModel } from "./lib/build-route-header-model";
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
import { useCopySessionAsMarkdown } from "./hooks/useCopySessionAsMarkdown";
import { useMobileScrollRestoration } from "./hooks/useMobileScrollRestoration";
import { useSessionAliasDialog } from "./hooks/useSessionAliasDialog";
import { ScanStatusAnnouncement } from "./components/app/ScanStatusAnnouncement";
import {
  AppSidebar,
  type AppSidebarActions,
  type AppSidebarViewModel,
} from "./components/app/AppSidebar";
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
  type MobileSessionDockContextValue,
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
import type {
  MobileBottomNavActions,
  MobileBottomNavModel,
} from "./components/app/MobileBottomNav";

const MOBILE_MEDIA_QUERY = "(max-width: 1024px)";

function getMobileViewportSnapshot(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia(MOBILE_MEDIA_QUERY).matches;
}

function sameSessionScope(
  left: SessionProjectionScope | null | undefined,
  right: SessionProjectionScope | null | undefined,
): boolean {
  if (left === right) return true;
  if (!left || !right) return false;
  if ("agent" in left && "agent" in right) return left.agent === right.agent;
  if ("projectKind" in left && "projectKind" in right) {
    return left.projectKind === right.projectKind && left.projectKey === right.projectKey;
  }
  return false;
}

const MobileBottomNav = lazy(() => import("./components/app/MobileBottomNav"), {
  export: "MobileBottomNav",
});
const MobileUtilityMenu = lazy(() => import("./components/app/MobileUtilityMenu"), {
  export: "MobileUtilityMenu",
});
const NodePanel = lazy(() => import("./components/nodes/NodePanel"), {
  export: "NodePanel",
});
const PricingDrawer = lazy(() => import("./components/pricing/PricingDrawer"), {
  export: "PricingDrawer",
});
const ScanStatusNotice = lazy(() => import("./components/app/ScanStatusNotice"), {
  export: "ScanStatusNotice",
});
const SessionSourceDetails = lazy(() => import("./components/nodes/SessionSourceDetails"), {
  export: "SessionSourceDetails",
});
const SessionAliasDialog = lazy(() => import("./components/SessionAliasDialog"), {
  export: "SessionAliasDialog",
});
const ShortcutHelpDialog = lazy(() => import("./components/app/ShortcutHelpDialog"), {
  export: "ShortcutHelpDialog",
});
const CommandPalette = lazy(() => import("./components/app/CommandPalette"), {
  export: "CommandPalette",
});

export default function App(): JSX.Element {
  const navigate = useNavigate();
  const appConfig = useAppConfig();
  const timeWindowController = useTimeWindow(() => appConfig.config?.window);
  const queryClient = useQueryClient();
  const rawRouteMatches = useRouteMatches();
  const location = useLocation();

  const routeMatches = createMemo(() =>
    rawRouteMatches().map((match) => ({
      id: typeof match.route.info?.id === "string" ? match.route.info.id : "",
      params: match.params,
    })),
  );
  const activeMatch = createMemo(() => routeMatches().at(-1));
  const activeRouteId = createMemo(() => activeMatch()?.id);

  const searchActiveFromUrl = createMemo(
    () => readSearchUrlState(new URLSearchParams(location.search)).active,
  );

  const routeProjectScope = createMemo<SessionProjectionScope | null>(
    () => {
      if (activeRouteId() !== APP_ROUTE_IDS.project) return null;
      const match = activeMatch();
      const kind = match?.params.projectKind;
      const key = match?.params.projectKey;
      if (!kind || !key || !isProjectIdentityKind(kind)) return null;
      return { projectKind: kind, projectKey: key };
    },
    { equals: sameSessionScope },
  );

  const isSessionRoute = createMemo(() => {
    const routeId = activeRouteId();
    return routeId === APP_ROUTE_IDS.session || routeId === APP_ROUTE_IDS.sourceSession;
  });
  const routeAgentKey = createMemo(() => activeMatch()?.params.agentKey?.toLowerCase());
  const routeSessionId = createMemo(() => activeMatch()?.params.sessionId);
  const routeSourceNodeId = createMemo(() => activeMatch()?.params.sourceNodeId);

  // React to TanStack Query cache updates read via getQueryData/getQueryState in scope memos.
  const [cacheVersion, setCacheVersion] = createSignal(0, { ownedWrite: true });
  onSettled(() =>
    queryClient.getQueryCache().subscribe((event) => {
      if (event.type !== "updated" && event.type !== "removed") return;
      const rootKey = event.query.queryKey[0];
      if (
        rootKey === queryKeys.sessionDetails[0] ||
        rootKey === queryKeys.agentCatalogs[0] ||
        rootKey === queryKeys.sessionProjections[0]
      ) {
        setCacheVersion((version) => version + 1);
      }
    }),
  );

  const cachedDetailInfo = createMemo(
    () => {
      cacheVersion();
      const agentKey = routeAgentKey();
      const sessionId = routeSessionId();
      if (!isSessionRoute() || !agentKey || !sessionId) {
        return {
          hasData: false,
          status: undefined as string | undefined,
          scope: null as SessionProjectionScope | null,
        };
      }
      const key = queryKeys.sessionDetail(agentKey, sessionId, routeSourceNodeId());
      const detail = queryClient.getQueryData<SessionDetail>(key);
      const status = queryClient.getQueryState(key)?.status;
      const kind = detail?.project_identity?.kind;
      const projectKey = detail?.project_identity?.key;
      const scope: SessionProjectionScope | null =
        kind && projectKey ? { projectKind: kind, projectKey } : null;
      return { hasData: detail != null, status, scope };
    },
    {
      equals: (left, right) =>
        left.hasData === right.hasData &&
        left.status === right.status &&
        sameSessionScope(left.scope, right.scope),
    },
  );

  const lastProjectScope = createMemo<SessionProjectionScope | null>(
    (prev) => {
      const activeKnownProjectScope = routeProjectScope() ?? cachedDetailInfo().scope;
      if (!activeKnownProjectScope) return prev ?? null;
      if (prev && sameSessionScope(prev, activeKnownProjectScope)) return prev;
      return activeKnownProjectScope;
    },
    { equals: sameSessionScope },
  );

  // Preserve the previous project scope while a session detail clicked from that project is loading.
  const warmSessionScope = createMemo<SessionProjectionScope | null>(
    () => {
      cacheVersion();
      const detailInfo = cachedDetailInfo();
      const tw = timeWindowController.timeWindow;
      const agentKey = routeAgentKey();
      const sessionId = routeSessionId();
      const previousScope = lastProjectScope();
      if (
        !isSessionRoute() ||
        detailInfo.scope ||
        detailInfo.status === "error" ||
        !tw ||
        !agentKey ||
        !sessionId ||
        !previousScope
      ) {
        return null;
      }
      const cachedProjection = queryClient.getQueryData<SessionProjection>(
        queryKeys.sessionProjection(tw, previousScope),
      );
      const targetRefKey = getSessionReferenceKey({
        agentName: agentKey,
        sessionId,
        sourceNodeId: routeSourceNodeId(),
      });
      if (
        cachedProjection?.sessions.some(
          (item) => getSessionReferenceKey(item.reference) === targetRefKey,
        )
      ) {
        return previousScope;
      }
      return null;
    },
    { equals: sameSessionScope },
  );

  const isKnownMissingAgent = createMemo(() => {
    cacheVersion();
    if (activeRouteId() !== APP_ROUTE_IDS.agent) return false;
    const tw = timeWindowController.timeWindow;
    if (!tw) return false;
    const cachedAgents = queryClient.getQueryData<AgentInfo[]>(queryKeys.agentCatalog(tw));
    if (cachedAgents === undefined) return false;
    const agentKey = routeAgentKey();
    return !agentKey || !cachedAgents.some((agent) => agent.name.toLowerCase() === agentKey);
  });

  const routeAgentScope = createMemo<SessionProjectionScope | null>(
    () => {
      const agentKey = routeAgentKey();
      return activeRouteId() === APP_ROUTE_IDS.agent && agentKey && !isKnownMissingAgent()
        ? { agent: agentKey }
        : null;
    },
    { equals: sameSessionScope },
  );

  const sessionFallbackAgentScope = createMemo<SessionProjectionScope | null>(
    () => {
      const agentKey = routeAgentKey();
      return isSessionRoute() && agentKey ? { agent: agentKey } : null;
    },
    { equals: sameSessionScope },
  );

  // Scoped routes (project, agent, session) fetch only their active project or agent
  // instead of paginating the entire account. Root/projects render from aggregates.
  const sessionProjectionConfig = createMemo<{
    mode: SessionProjectionMode;
    scope: SessionProjectionScope | null;
  }>(
    () => {
      const routeId = activeRouteId();
      if (searchActiveFromUrl()) {
        return { mode: "background", scope: null };
      }
      if (
        routeId === APP_ROUTE_IDS.root ||
        routeId === APP_ROUTE_IDS.projects ||
        routeId === APP_ROUTE_IDS.notFound
      ) {
        return { mode: "off", scope: null };
      }
      if (routeId === APP_ROUTE_IDS.project) {
        const projectScope = routeProjectScope();
        return { mode: projectScope ? "blocking" : "off", scope: projectScope };
      }
      if (routeId === APP_ROUTE_IDS.agent) {
        return {
          mode: isKnownMissingAgent() ? "background" : "blocking",
          scope: routeAgentScope(),
        };
      }
      if (isSessionRoute()) {
        const detailInfo = cachedDetailInfo();
        if (detailInfo.scope) {
          return { mode: "background", scope: detailInfo.scope };
        }
        const warmScope = warmSessionScope();
        if (warmScope) {
          return { mode: "background", scope: warmScope };
        }
        if (detailInfo.status === "error" || detailInfo.hasData) {
          return { mode: "background", scope: sessionFallbackAgentScope() };
        }
        return { mode: "off", scope: null };
      }
      return { mode: "blocking", scope: null };
    },
    {
      equals: (left, right) =>
        left.mode === right.mode && sameSessionScope(left.scope, right.scope),
    },
  );
  const sessionMode = () => sessionProjectionConfig().mode;
  const sessionScope = () => sessionProjectionConfig().scope;

  const sessionStore = useSessionStore(
    () => timeWindowController.timeWindow,
    () => activeRouteId() === APP_ROUTE_IDS.root,
    sessionMode,
    sessionScope,
  );
  const loading = createMemo(() => appConfig.loading || (!appConfig.error && sessionStore.loading));
  const error = createMemo(() => appConfig.error ?? sessionStore.error);
  const retryLoad = () => (appConfig.error ? appConfig.retry() : sessionStore.retryLoad());

  const [isMobileViewport, setIsMobileViewport] = createSignal(getMobileViewportSnapshot());
  onSettled(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia(MOBILE_MEDIA_QUERY);
    setIsMobileViewport(mq.matches);
    const onChange = (event: MediaQueryListEvent) => setIsMobileViewport(event.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  });

  createEffect(
    () => location.pathname,
    (pathname) => {
      preloadRouteChunk(pathname);
    },
  );

  const setScanStatus = useScanStatusPublisher();
  const hasScanIssue = useHasScanStatusIssue();
  const hubEnabled = createMemo(() => Boolean(appConfig.config?.hubEnabled));
  const [nodesPanelOpen, setNodesPanelOpen] = createSignal(false);

  const modelPricing = useModelPricing(
    () => timeWindowController.timeWindow,
    () => appConfig.config != null,
  );
  const pricingOverrides = createMemo(() => modelPricing.overrides ?? []);
  const pricingUnmatchedError = createMemo(() => modelPricing.unmatched.status === "error");
  const pricingOverridesError = createMemo(() => modelPricing.overridesError);
  const pricingError = createMemo(() => pricingUnmatchedError() || pricingOverridesError());
  const unmatchedModelCount = createMemo(() =>
    modelPricing.unmatched.status === "ready" ? modelPricing.unmatched.models.length : undefined,
  );
  const officialAvailableCount = createMemo(
    () => pricingOverrides().filter((item) => item.officialPriceAvailable).length,
  );
  const pricingAttentionCount = createMemo(
    () =>
      (unmatchedModelCount() ?? 0) +
      pricingOverrides().filter((item) => item.officialPriceAvailable || item.targetMissing).length,
  );
  const pricingPending = createMemo(
    () => modelPricing.unmatched.status === "pending" && !pricingError(),
  );
  const retryPricing = () => {
    if (pricingUnmatchedError()) modelPricing.retryUnmatched();
    if (pricingOverridesError()) modelPricing.retryOverrides();
  };

  const [pricingDrawerOpen, setPricingDrawerOpen] = createSignal(false);
  const [pricingDrawerMounted, setPricingDrawerMounted] = createSignal(false);
  const [pricingDrawerTab, setPricingDrawerTab] = createSignal<PricingDrawerTab>("unmatched");
  const [pricingNoticeDismissed, setPricingNoticeDismissed] = createSignal(false);
  const openPricingDrawer = (tab: PricingDrawerTab) => {
    setPricingDrawerTab(tab);
    setPricingDrawerMounted(true);
    setPricingDrawerOpen(true);
  };

  const [shortcutHelpOpen, setShortcutHelpOpen] = createSignal(false);
  const [commandPaletteOpen, setCommandPaletteOpen] = createSignal(false);
  const [commandPaletteMounted, setCommandPaletteMounted] = createSignal(false);
  const openCommandPalette = () => {
    setShortcutHelpOpen(false);
    setCommandPaletteMounted(true);
    setCommandPaletteOpen(true);
  };
  const closeCommandPalette = () => setCommandPaletteOpen(false);
  const toggleCommandPalette = () => {
    setShortcutHelpOpen(false);
    setCommandPaletteMounted(true);
    setCommandPaletteOpen((open) => !open);
  };

  const [sessionDock, setSessionDock] = createSignal<SessionDockOverride | null>(null);
  const [openSessionReceipt, setOpenSessionReceipt] = createSignal<(() => void) | null>(null);
  // Wrap opener in an updater so Solid does not invoke a function value as a signal updater.
  const setOpenReceipt = (opener: (() => void) | null) => {
    setOpenSessionReceipt(() => opener);
  };
  const [quickNavPath, setQuickNavPath] = createSignal<string | null>(null);
  const quickNavOpen = createMemo(() => quickNavPath() === location.pathname);
  const toggleQuickNav = () =>
    setQuickNavPath((current) => (current === location.pathname ? null : location.pathname));
  const closeQuickNav = () => setQuickNavPath(null);

  const uiPrefs = useUiPreferences();
  const resolvedTheme = useTheme(() => uiPrefs.theme);
  const copyMarkdown = useCopySessionAsMarkdown();

  const directSessionViewState = createMemo<ViewState | null>(
    () => {
      if (!isSessionRoute()) return null;
      const agentKey = routeAgentKey();
      const sessionId = routeSessionId();
      if (!agentKey || !sessionId) return null;
      const sourceNodeId = routeSourceNodeId();
      return {
        mode: "session",
        activeAgentKey: agentKey,
        activeSessionId: sessionId,
        ...(sourceNodeId ? { sourceNodeId } : {}),
      };
    },
    {
      equals: (left, right) =>
        left === right ||
        (left !== null &&
          right !== null &&
          left.mode === "session" &&
          right.mode === "session" &&
          left.activeAgentKey === right.activeAgentKey &&
          left.activeSessionId === right.activeSessionId &&
          left.sourceNodeId === right.sourceNodeId),
    },
  );

  // Start fetching direct session details immediately without waiting on /api/config or /api/agents;
  // once agents load, fall back to viewStateFromRouteMatches so unknown agents still surface missingAgent.
  const sessionFetchViewState = createMemo<ViewState>(() => {
    const direct = directSessionViewState();
    if (direct && loading()) return direct;
    return viewStateFromRouteMatches(routeMatches(), sessionStore.validAgentKeys);
  });

  const targetMessageIndexFromHash = createMemo(() =>
    /^#message-\d+$/.test(location.hash)
      ? Number(location.hash.slice("#message-".length))
      : undefined,
  );
  const sessionDetail = useSessionDetail(sessionFetchViewState, targetMessageIndexFromHash);
  const sessionPhase = () => sessionDetail.phase;
  const session = createMemo(() => {
    const phase = sessionDetail.phase;
    return phase.kind === "ready" ? phase.session : null;
  });

  const sessionReadyBeforeStore = createMemo(
    () => directSessionViewState() !== null && sessionPhase().kind === "ready",
  );

  const viewState = createMemo<ViewState>(() => {
    const direct = directSessionViewState();
    if (direct && (loading() || sessionReadyBeforeStore())) return direct;
    return viewStateFromRouteMatches(routeMatches(), sessionStore.validAgentKeys);
  });

  const routeTelemetry = createMemo(
    () => {
      const current = viewState();
      return {
        pathname: location.pathname,
        mode: current.mode,
        agent: current.activeAgentKey,
        session: current.activeSessionId,
      };
    },
    {
      equals: (left, right) =>
        left.pathname === right.pathname &&
        left.mode === right.mode &&
        left.agent === right.agent &&
        left.session === right.session,
    },
  );

  createEffect(routeTelemetry, ({ mode, agent, session: sessionId }) => {
    logClientEvent("route.change", {
      mode,
      agent,
      session: sessionId,
    });
  });

  const activeProjectIdentity = createMemo(
    () => {
      const current = viewState();
      return current.mode === "project"
        ? { kind: current.activeProjectKind, key: current.activeProjectKey }
        : null;
    },
    {
      equals: (left, right) =>
        left === right ||
        (left !== null && right !== null && left.kind === right.kind && left.key === right.key),
    },
  );
  const activeProjectIdentityKey = createMemo(() => {
    const identity = activeProjectIdentity();
    return identity ? getProjectIdentityKey(identity) : null;
  });

  const projectLookup = useProjectLookup(
    () => sessionStore.window,
    activeProjectIdentity,
    () => sessionStore.projects,
  );
  const resolvedProjects = createMemo(() => {
    const projects = sessionStore.projects;
    const lookedUp = projectLookup.project;
    if (!lookedUp || projects.includes(lookedUp)) return projects;
    return [...projects, lookedUp];
  });

  // Only re-index sessions when agent keys or project display names actually change,
  // not when background /api/agents or /api/projects refreshes return fresh array objects.
  const indexAgents = createMemo(() => sessionStore.activeAgents, {
    equals: (prev, next) =>
      prev.length === next.length &&
      prev.every((agent, i) => agent.name.toLowerCase() === next[i]!.name.toLowerCase()),
  });
  const indexProjects = createMemo(() => resolvedProjects(), {
    equals: (prev, next) =>
      prev.length === next.length &&
      prev.every(
        (project, i) =>
          project.identityKind === next[i]!.identityKind &&
          project.identityKey === next[i]!.identityKey &&
          project.displayName === next[i]!.displayName,
      ),
  });

  const sessionIndexes = createMemo(() =>
    buildSessionIndexes(sessionStore.sessions, indexAgents(), indexProjects()),
  );

  const search = useSessionSearch(
    sessionIndexes,
    () => sessionStore.window,
    () => sessionStore.sessionListLoad.status === "loading" && sessionStore.sessions.length === 0,
  );
  const searchControlsRef: { current: SearchControlsHandle | null } = { current: null };
  const openSearchAndFocus = () => {
    search.openSearch();
    searchControlsRef.current?.focusAndSelect();
  };
  const openFullSearchFromPalette = (query: string) => {
    setCommandPaletteOpen(false);
    search.submitSearch(query);
  };
  const recentPaletteSessions = createMemo(() =>
    commandPaletteMounted() && sessionScope() === null
      ? buildLocalRecentResults(sessionIndexes(), {}, undefined).slice(0, 8)
      : [],
  );
  const clearSearchInput = () => {
    searchControlsRef.current?.clear();
  };

  const detailHighlightQuery = createMemo(() => {
    if (search.searchMode) return search.activeSearchQuery;
    const state = location.state;
    return typeof state === "object" &&
      state !== null &&
      "searchQuery" in state &&
      typeof state.searchQuery === "string"
      ? state.searchQuery
      : "";
  });

  const clearDetailHighlight = () => {
    const state = location.state;
    if (typeof state !== "object" || state === null || !("searchQuery" in state)) {
      return;
    }
    const nextEntries = Object.entries(state).filter(([key]) => key !== "searchQuery");
    navigate(`${location.pathname}${location.search}${location.hash}`, {
      replace: true,
      scroll: false,
      state: nextEntries.length > 0 ? Object.fromEntries(nextEntries) : null,
    });
  };

  const bookmarks = useBookmarks();
  const [removedBookmarkToast, setRemovedBookmarkToast] = createSignal<{
    id: string;
    bookmark: BookmarkView;
  } | null>(null);
  let removedBookmarkTimer: number | null = null;

  onSettled(() => () => {
    if (removedBookmarkTimer !== null) {
      window.clearTimeout(removedBookmarkTimer);
      removedBookmarkTimer = null;
    }
  });

  const clearRemovedBookmarkToast = () => {
    if (removedBookmarkTimer !== null) {
      window.clearTimeout(removedBookmarkTimer);
      removedBookmarkTimer = null;
    }
    setRemovedBookmarkToast(null);
  };

  const handleToggleBookmarkWithUndo = (bookmark: BookmarkView) => {
    const wasBookmarked = bookmarks.isSessionBookmarked(
      bookmark.reference.agentName,
      bookmark.reference.sessionId,
      bookmark.reference.sourceNodeId,
    );
    if (wasBookmarked) {
      const toastId = `bookmark-undo:${Date.now()}`;
      bookmarks.toggleBookmark(bookmark, {
        onError: () => {
          setRemovedBookmarkToast((current) => {
            if (current?.id !== toastId) return current;
            if (removedBookmarkTimer !== null) {
              window.clearTimeout(removedBookmarkTimer);
              removedBookmarkTimer = null;
            }
            return null;
          });
        },
      });
      if (removedBookmarkTimer !== null) {
        window.clearTimeout(removedBookmarkTimer);
      }
      setRemovedBookmarkToast({ id: toastId, bookmark });
      removedBookmarkTimer = window.setTimeout(() => {
        removedBookmarkTimer = null;
        setRemovedBookmarkToast(null);
      }, 4500);
    } else {
      bookmarks.toggleBookmark(bookmark);
      clearRemovedBookmarkToast();
    }
  };

  const handleToggleSessionBookmarkWithUndo = (sessionItem: SessionHead, agentKey: string) => {
    handleToggleBookmarkWithUndo(toBookmarkView(sessionItem, agentKey));
  };

  const actionToasts = createMemo<AppToastItem[]>(() => {
    const toast = removedBookmarkToast();
    if (!toast) return [];
    return [
      {
        id: toast.id,
        message: t("Removed from bookmarks"),
        durationMs: 4500,
        action: {
          label: t("Undo"),
          onClick: () => {
            const target = toast.bookmark;
            clearRemovedBookmarkToast();
            if (
              !bookmarks.isSessionBookmarked(
                target.reference.agentName,
                target.reference.sessionId,
                target.reference.sourceNodeId,
              )
            ) {
              bookmarks.toggleBookmark(target);
            }
          },
        },
      },
    ];
  });

  const sessionsError = createMemo(() =>
    sessionStore.sessionListLoad.status === "failed"
      ? t("Session loading failed. Displayed sessions may be incomplete or out of date.")
      : null,
  );

  useWindowLoadTelemetry({
    get window() {
      return timeWindowController.timeWindow;
    },
    get pending() {
      return (
        appConfig.loading || (!appConfig.error && (sessionStore.loadPending || bookmarks.loading))
      );
    },
    get error() {
      return error() ?? sessionsError() ?? sessionStore.loadError ?? bookmarks.error;
    },
    get agentCount() {
      return sessionStore.agents.length;
    },
    get sessionCount() {
      return sessionStore.sessionCount;
    },
  });

  const [projectAgentFilter, setProjectAgentFilter] = createSignal<{
    identityKey: string;
    agentKey?: string;
  } | null>(null);
  const selectedProjectAgent = createMemo(() => {
    const filter = projectAgentFilter();
    return filter?.identityKey === activeProjectIdentityKey() ? filter?.agentKey : undefined;
  });
  const selectProjectAgent = (agentKey?: string) => {
    const identityKey = activeProjectIdentityKey();
    setProjectAgentFilter(identityKey ? { identityKey, agentKey } : null);
  };

  const sourceNodes = useNodes();
  const sidebar = useSidebarModel({
    get viewState() {
      return viewState();
    },
    get sessionIndexes() {
      return sessionIndexes();
    },
    get session() {
      return session();
    },
    get agents() {
      return sessionStore.activeAgents;
    },
    get projects() {
      return resolvedProjects();
    },
    get selectedProjectAgent() {
      return selectedProjectAgent();
    },
    get bookmarkedSessionKeys() {
      return bookmarks.bookmarkKeySet;
    },
    isSessionBookmarked: bookmarks.isSessionBookmarked,
  });
  const selectedProjectNavigationIdentity = createMemo(
    () => sidebar.selectedProjectNavigation?.identity ?? null,
  );
  const selectedProjectNavigationId = createMemo(
    () => sidebar.selectedProjectNavigation?.identityKey ?? null,
  );

  const handleSelectFlatSidebarSession = (sessionItem: SessionHead) => {
    navigate(getSessionRoutePath(sessionItem));
  };

  const handleToggleSidebarSessionBookmark = (sessionItem: SessionHead) => {
    handleToggleSessionBookmarkWithUndo(sessionItem, getSessionAgentKey(sessionItem));
  };

  const handleCopySessionAsMarkdown = (sessionHead: SessionHead) => {
    void copyMarkdown.copySessionAsMarkdown(sessionHead);
  };

  const liveSync = useLiveSync({
    applyLiveEvent: sessionStore.applyLiveEvent,
    resyncLiveState: sessionStore.resyncLiveState,
    setScanStatus,
    get enabled() {
      return !loading();
    },
  });

  const sessionAliases = useSessionAliasDialog(sessionStore.reload);

  const sessionSourceNodeId = createMemo(() => {
    const currentSession = session();
    return viewState().mode === "session" && currentSession
      ? (currentSession.reference.sourceNodeId ?? "local")
      : null;
  });
  const parentSessionReference = createMemo(() =>
    viewState().mode === "session" ? (session()?.parent_reference ?? null) : null,
  );
  const parentSession = createMemo(() => {
    const ref = parentSessionReference();
    return ref ? (sessionIndexes().byRouteKey.get(getSessionReferenceKey(ref)) ?? null) : null;
  });
  const parentSessionPath = createMemo(() => {
    const parent = parentSession();
    return parent ? sessionRoutePath(parent.reference) : null;
  });

  const routeHeader = createMemo(() => {
    const phase = sessionPhase();
    const sourceNodeId = sessionSourceNodeId();
    return buildRouteHeaderModel({
      viewState: viewState(),
      isSearchMode: search.searchMode,
      searchResultCount:
        search.searchState.status === "loaded" && !search.searchLoading
          ? search.searchResults.length
          : null,
      projectCount: sessionStore.projectPage.summary.projects,
      activeProject: sidebar.activeProject?.project ?? null,
      activeAgent: sidebar.activeAgent,
      sidebarSessionCount: sidebar.sidebarSessions.length,
      session: session(),
      parentSession: parentSession(),
      sessionError: phase.kind === "missing" || phase.kind === "load-failed" ? phase.kind : null,
      sessionSourceLabel: sourceNodeId ? sourceName(sourceNodeId, sourceNodes.data?.nodes) : null,
      selectedProjectIdentity: selectedProjectNavigationIdentity(),
      selectedProject: sidebar.selectedProjectNavigation?.project ?? null,
    });
  });

  const bookmarkActions = {
    isBookmarked: bookmarks.isSessionBookmarked,
    toggleSessionBookmark: handleToggleSessionBookmarkWithUndo,
  };

  const overview = createMemo(() => ({
    window: sessionStore.window,
    rangePreset: timeWindowController.preset ?? "all",
    unmatchedModelCount: unmatchedModelCount(),
    onOpenPricing: () => openPricingDrawer("unmatched"),
  }));

  const routeContent = createMemo<AppRouteModel>(() => {
    const currentView = viewState();
    switch (currentView.mode) {
      case "root":
        return {
          ...currentView,
          agentCatalog: sessionStore.agentCatalog,
          projectCount: sessionStore.projectPage.summary.projects,
          overview: overview(),
        };
      case "projects":
        return {
          ...currentView,
          agentCatalog: sessionStore.agentCatalog,
          projectsLoad: {
            loading: sessionStore.projectsLoading,
            error: sessionStore.projectsError,
            retry: () => void sessionStore.retryProjects(),
          },
          window: sessionStore.window,
        };
      case "project":
        return {
          ...currentView,
          agentCatalog: sessionStore.agentCatalog,
          project: sidebar.activeProject?.project ?? null,
          projectLoad: {
            loading: projectLookup.loading,
            error: projectLookup.error,
            retry: () => void projectLookup.retry(),
          },
          sessions: sidebar.activeProjectSessions,
          agentFilter: {
            selectedAgent: selectedProjectAgent(),
            onChangeAgent: selectProjectAgent,
          },
          overview: overview(),
        };
      case "agent":
        return {
          ...currentView,
          agents: sessionStore.activeAgents,
          agentCatalog: sessionStore.agentCatalog,
          sessions: sessionIndexes().byLandingAgent.get(currentView.activeAgentKey) ?? [],
          bookmarks: bookmarkActions,
        };
      case "session":
        return {
          ...currentView,
          agents: sessionStore.activeAgents,
          agentCatalog: sessionStore.agentCatalog,
          sessions: sessionIndexes().byLandingAgent.get(currentView.activeAgentKey) ?? [],
          bookmarks: bookmarkActions,
          detail: {
            phase: sessionPhase(),
            retry: () => void sessionDetail.refresh(),
          },
          detailHighlightQuery: detailHighlightQuery(),
          onClearDetailHighlight: clearDetailHighlight,
          childSessionsByParentRouteKey: sessionIndexes().childrenByParentRouteKey,
          singleKeyShortcutsEnabled: uiPrefs.singleKeyShortcutsEnabled,
        };
      case "missingAgent":
        return {
          ...currentView,
          agents: sessionStore.activeAgents,
          agentCatalog: sessionStore.agentCatalog,
          sessions: sessionIndexes().landingSessions,
          bookmarks: bookmarkActions,
        };
      case "invalidRoute":
        return currentView;
    }
  });

  const routeLoadModel = {
    get loading() {
      return loading() && !sessionReadyBeforeStore();
    },
    get error() {
      return sessionReadyBeforeStore() ? null : error();
    },
    retry: () => void retryLoad(),
  };

  const routeSearchModel = {
    get active() {
      return search.searchMode;
    },
    get query() {
      return search.activeSearchQuery;
    },
    get state() {
      return search.searchState;
    },
    get agentNameMap() {
      return sessionStore.agentNameMap;
    },
    get agents() {
      return sessionStore.activeAgents;
    },
    get projectOptions() {
      return search.projectOptions;
    },
    get projectDisplayNames() {
      return search.projectDisplayNames;
    },
    get filters() {
      return search.searchFilters;
    },
    onChangeFilters: search.setSearchFilters,
    onClose: search.closeSearch,
    onRetry: search.retrySearch,
    get selectedIndex() {
      return search.selectedSearchIndex;
    },
    selectionStore: search.selectionStore,
    onSelectIndex: search.selectSearchIndex,
    scrollResultIntoView: search.scrollResultIntoView,
    registerResultRef: search.registerResultRef,
    controls: searchControlsRef,
    onSubmit: search.submitSearch,
    get singleKeyShortcutsEnabled() {
      return uiPrefs.singleKeyShortcutsEnabled;
    },
  };

  useKeyboardShortcuts({
    get viewState() {
      return viewState();
    },
    navigate,
    get selectedProjectNavigationIdentity() {
      return selectedProjectNavigationIdentity();
    },
    get parentSessionPath() {
      return parentSessionPath();
    },
    get shortcutHelpOpen() {
      return shortcutHelpOpen();
    },
    setShortcutHelpOpen: (open) => setShortcutHelpOpen(open),
    get commandPaletteOpen() {
      return commandPaletteOpen();
    },
    onToggleCommandPalette: toggleCommandPalette,
    get isSearchMode() {
      return search.searchMode;
    },
    get activeSearchQuery() {
      return search.activeSearchQuery;
    },
    get searchResults() {
      return search.searchResults;
    },
    get selectedSearchIndex() {
      return search.selectedSearchIndex;
    },
    getSelectedSearchIndex: search.getSelectedSearchIndex,
    setSelectedSearchIndex: search.setSelectedSearchIndex,
    clearSearchInput,
    openSearch: openSearchAndFocus,
    closeSearch: search.closeSearch,
    get singleKeyShortcutsEnabled() {
      return uiPrefs.singleKeyShortcutsEnabled;
    },
  });

  const showShortcutHelp = () => setShortcutHelpOpen(true);
  const sessionRouteActive = createMemo(() => !search.searchMode && viewState().mode === "session");

  const resumeSession = createMemo(() => {
    const currentView = viewState();
    const currentSession = session();
    if (!sessionRouteActive() || currentView.mode !== "session" || !currentSession) return null;
    return {
      resumeCommandPrefix:
        findAgent(sessionStore.agentCatalog, currentView.activeAgentKey)?.resumeCommandPrefix ??
        null,
      sessionId: currentSession.reference.sessionId,
      directory: currentSession.directory,
    };
  });

  const sessionBack = createMemo(() => {
    const currentView = viewState();
    if (!sessionRouteActive() || currentView.mode !== "session" || !currentView.activeAgentKey) {
      return null;
    }
    const parentPath = parentSessionPath();
    if (parentPath) return { to: parentPath, label: t("Parent session") };
    const projectIdentity = selectedProjectNavigationIdentity();
    if (projectIdentity) {
      return { to: getProjectPath(projectIdentity), label: t("Back to project") };
    }
    return { to: agentRoutePath(currentView.activeAgentKey), label: t("Back to sessions") };
  });

  const sessionLoadNotice = createMemo(() => {
    const listLoad = sessionStore.sessionListLoad;
    return !loading() && !error() && listLoad.status !== "complete" ? listLoad : null;
  });
  const failedSessionLoadNotice = createMemo(() => {
    const notice = sessionLoadNotice();
    return notice?.status === "failed" ? notice : null;
  });
  const resumeDescriptionId = createUniqueId();

  const activeSessionHeader = createMemo(() => {
    const currentView = viewState();
    const currentSession = session();
    const resume = resumeSession();
    if (!sessionRouteActive() || currentView.mode !== "session" || !currentSession || !resume) {
      return null;
    }
    return {
      agentKey: currentView.activeAgentKey,
      session: currentSession,
      resume,
    };
  });

  const activeTimeRangeHeader = createMemo(() => {
    const window = timeWindowController.timeWindow;
    const preset = timeWindowController.preset;
    if (sessionRouteActive() || !window || !preset) return null;
    return { window, preset };
  });

  const isDashboardOrSearch = createMemo(() => viewState().mode === "root" || search.searchMode);
  const scanStatusVisible = createMemo(
    () => appConfig.config != null && !hubEnabled() && (isDashboardOrSearch() || hasScanIssue()),
  );
  const pricingNoticeVisible = createMemo(
    () =>
      appConfig.config != null &&
      !pricingNoticeDismissed() &&
      (pricingAttentionCount() > 0 || pricingError()),
  );
  const sidebarPricingTab = createMemo<PricingDrawerTab>(() =>
    pricingUnmatchedError()
      ? "unmatched"
      : pricingOverridesError()
        ? "overrides"
        : (unmatchedModelCount() ?? 0) === 0 &&
            (officialAvailableCount() > 0 || pricingOverrides().length > 0)
          ? "overrides"
          : "unmatched",
  );
  const showSessionHeroSkeleton = createMemo(
    () => !routeHeader().hero && sessionRouteActive() && sessionPhase().kind === "loading",
  );
  const hasFloatingNotices = createMemo(() =>
    Boolean(
      scanStatusVisible() ||
      pricingNoticeVisible() ||
      hubEnabled() ||
      sessionLoadNotice() ||
      liveSync.liveNotice,
    ),
  );

  const mobileSessionBack = createMemo(() => {
    if (!sessionRouteActive()) return null;
    const breadcrumbs = routeHeader().breadcrumbs;
    const parentBreadcrumb = breadcrumbs.length >= 2 ? breadcrumbs[breadcrumbs.length - 2] : null;
    if (parentBreadcrumb?.to) {
      return {
        to: parentBreadcrumb.to,
        label: parentBreadcrumb.label,
        mono: parentBreadcrumb.mono,
      };
    }
    const back = sessionBack();
    if (back) return { to: back.to, label: back.label, mono: false };
    return null;
  });

  const mobileScrollReady = createMemo(() => {
    if (loading()) return false;
    const mode = viewState().mode;
    if (mode === "session") return sessionPhase().kind !== "loading";
    if (mode === "projects") return !sessionStore.projectsLoading;
    return true;
  });
  const isRestoringSavedScroll = useMobileScrollRestoration(mobileScrollReady);

  const mobileSessionDockValue: MobileSessionDockContextValue = {
    setSessionDock,
    setOpenReceipt,
    toggleQuickNav,
    get quickNavOpen() {
      return quickNavOpen();
    },
    closeQuickNav,
    isRestoringSavedScroll,
    get isMobileViewport() {
      return isMobileViewport();
    },
  };

  const sidebarModel: AppSidebarViewModel = {
    get sidebarCollapsed() {
      return uiPrefs.sidebarCollapsed;
    },
    get viewState() {
      return viewState();
    },
    get agentCatalog() {
      return sessionStore.agentCatalog;
    },
    get projects() {
      return resolvedProjects();
    },
    get projectCount() {
      return sessionStore.projectPage.summary.projects;
    },
    get projectsError() {
      return sessionStore.projectsError;
    },
    get projectsLoading() {
      return sessionStore.projectsLoading;
    },
    get selectedProjectNavigationId() {
      return selectedProjectNavigationId();
    },
    get bookmarkedSessions() {
      return bookmarks.bookmarkedSessions;
    },
    get bookmarksError() {
      return bookmarks.error;
    },
    get bookmarksLoading() {
      return bookmarks.loading;
    },
    get sidebarSessions() {
      return sidebar.sidebarSessions;
    },
    get sidebarSessionLookup() {
      return sidebar.sidebarSessionLookup;
    },
    get bookmarkedSidebarSessionReferences() {
      return sidebar.bookmarkedSidebarSessionReferences;
    },
    get sourceNodes() {
      return sourceNodes.data?.nodes;
    },
    get isSearchMode() {
      return search.searchMode;
    },
    get shortcutHelpOpen() {
      return shortcutHelpOpen();
    },
    get commandPaletteOpen() {
      return commandPaletteOpen();
    },
    get hubEnabled() {
      return hubEnabled();
    },
    get sessionCount() {
      return sessionStore.sessionCount;
    },
    get pricingAttentionCount() {
      return pricingPending() ? null : pricingAttentionCount();
    },
    get pricingError() {
      return pricingError();
    },
    get theme() {
      return uiPrefs.theme;
    },
    get soundEnabled() {
      return uiPrefs.soundEnabled;
    },
    get singleKeyShortcutsEnabled() {
      return uiPrefs.singleKeyShortcutsEnabled;
    },
  };

  const sidebarActions: AppSidebarActions = {
    onCollapse: () => {
      uiPrefs.setSidebarCollapsed(true);
      playSound("toggle.off");
    },
    onToggleBookmark: handleToggleBookmarkWithUndo,
    onSelectFlatSidebarSession: handleSelectFlatSidebarSession,
    onCopySessionAsMarkdown: handleCopySessionAsMarkdown,
    onToggleSidebarSessionBookmark: handleToggleSidebarSessionBookmark,
    onRenameSession: sessionAliases.openSession,
    onRenameBookmarkedSession: sessionAliases.openBookmark,
    onRetryProjects: () => void sessionStore.retryProjects(),
    onRetryBookmarks: () => void bookmarks.refresh(),
    onOpenSearch: openCommandPalette,
    onOpenPricing: () => openPricingDrawer(sidebarPricingTab()),
    onManageNodes: () => setNodesPanelOpen(true),
    onChangeTheme: uiPrefs.setTheme,
    onChangeSoundEnabled: uiPrefs.setSoundEnabled,
    onShowShortcuts: showShortcutHelp,
  };

  const mobileBottomNavModel: MobileBottomNavModel = {
    get viewState() {
      return viewState();
    },
    get isSearchMode() {
      return search.searchMode;
    },
    get projects() {
      return resolvedProjects();
    },
    get projectCount() {
      return sessionStore.projectPage.summary.projects;
    },
    get projectsLoading() {
      return sessionStore.projectsLoading;
    },
    get projectsError() {
      return sessionStore.projectsError;
    },
    get selectedProjectNavigationId() {
      return selectedProjectNavigationId();
    },
    get bookmarkedSessions() {
      return bookmarks.bookmarkedSessions;
    },
    get bookmarksLoading() {
      return bookmarks.loading;
    },
    get bookmarksError() {
      return bookmarks.error;
    },
    get agentCatalog() {
      return sessionStore.agentCatalog;
    },
  };

  const mobileBottomNavActions: MobileBottomNavActions = {
    onOpenSearch: openSearchAndFocus,
    onCloseSearch: search.closeSearch,
    onRetryProjects: () => void sessionStore.retryProjects(),
    onRetryBookmarks: () => void bookmarks.refresh(),
    onToggleBookmark: handleToggleBookmarkWithUndo,
    onCopySessionAsMarkdown: (sessionHead) => void copyMarkdown.copySessionAsMarkdown(sessionHead),
    onRenameBookmarkedSession: sessionAliases.openBookmark,
  };

  const renderSearchExitButton = () => (
    <Show when={search.searchMode}>
      <button
        type="button"
        onClick={() => search.closeSearch()}
        class="inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-sidebar-accent)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        <kbd
          aria-hidden="true"
          class="hidden h-[18px] items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)] sm:inline-flex"
        >
          Esc
        </kbd>
        {t("Exit search")}
      </button>
    </Show>
  );

  return (
    <ResolvedThemeContext value={resolvedTheme}>
      <MobileSessionDockContext value={mobileSessionDockValue}>
        <div class="console-ui relative flex min-h-dvh flex-col bg-[var(--console-bg)] text-[var(--console-text)] min-[1025px]:h-dvh min-[1025px]:flex-row min-[1025px]:overflow-hidden min-[1025px]:bg-[var(--console-sidebar-bg)]">
          <a
            href="#main"
            class="sr-only rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-3 py-1.5 text-xs text-[var(--console-text)] focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-[60] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none"
          >
            {t("Skip to content")}
          </a>
          <ScanStatusAnnouncement
            visible={scanStatusVisible()}
            issuesOnly={!isDashboardOrSearch()}
          />
          <AppSidebar model={sidebarModel} actions={sidebarActions} />

          <main
            id="main"
            tabindex={-1}
            class={cn(
              "flex min-w-0 flex-1 flex-col bg-[var(--console-bg)] outline-none min-[1025px]:my-2 min-[1025px]:mr-2 min-[1025px]:ml-2 min-[1025px]:overflow-hidden min-[1025px]:rounded-lg min-[1025px]:border min-[1025px]:border-[var(--console-border)]",
              !uiPrefs.sidebarCollapsed && "min-[1025px]:ml-0",
            )}
          >
            <AppPageHeader
              route={routeHeader()}
              sidebarCollapsed={uiPrefs.sidebarCollapsed}
              onExpandSidebar={() => {
                uiPrefs.setSidebarCollapsed(false);
                playSound("toggle.on");
              }}
              mobileLeft={
                <Show when={mobileSessionBack()}>
                  {(back) => (
                    <Link
                      to={back().to}
                      class="inline-flex min-w-0 items-center gap-1 rounded-md py-1 pr-1.5 pl-0.5 text-[13px] font-medium text-[var(--console-text)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                    >
                      <ChevronLeft
                        aria-hidden="true"
                        class="size-4 shrink-0 text-[var(--console-muted)]"
                      />
                      <span class={back().mono ? "console-mono truncate" : "truncate"}>
                        {back().label}
                      </span>
                    </Link>
                  )}
                </Show>
              }
              actions={
                <Switch fallback={renderSearchExitButton()}>
                  <Match when={activeSessionHeader()}>
                    {(header) => (
                      <SessionHeaderActions
                        back={sessionBack()}
                        bookmarked={bookmarks.isSessionBookmarked(
                          header().agentKey,
                          header().session.reference.sessionId,
                          header().session.reference.sourceNodeId,
                        )}
                        onToggleBookmark={() =>
                          handleToggleSessionBookmarkWithUndo(header().session, header().agentKey)
                        }
                        onRename={() => sessionAliases.openSession(header().session)}
                        onCopyAsMarkdown={() =>
                          void copyMarkdown.copySessionAsMarkdown(header().session)
                        }
                        onOpenReceipt={openSessionReceipt()}
                        resume={header().resume}
                        resumeDescriptionId={resumeDescriptionId}
                      />
                    )}
                  </Match>
                  <Match when={activeTimeRangeHeader()}>
                    {(range) => (
                      <>
                        {renderSearchExitButton()}
                        <TimeRangeControl
                          window={range().window}
                          preset={range().preset}
                          customFrom={timeWindowController.customFrom}
                          customTo={timeWindowController.customTo}
                          onSelectPreset={timeWindowController.selectPreset}
                          onSelectCustom={timeWindowController.selectCustom}
                        />
                        <Show when={viewState().mode === "root" && !search.searchMode}>
                          <button
                            type="button"
                            onClick={showShortcutHelp}
                            class="hidden h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-sidebar-accent)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none sm:inline-flex"
                          >
                            <Show when={uiPrefs.singleKeyShortcutsEnabled}>
                              <kbd class="inline-flex h-[18px] items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)]">
                                ?
                              </kbd>
                            </Show>
                            {t("Shortcuts")}
                          </button>
                        </Show>
                      </>
                    )}
                  </Match>
                </Switch>
              }
              mobileUtility={
                <Show when={!sessionRouteActive() && isMobileViewport()}>
                  <Loading fallback={<div aria-hidden="true" class="size-8 shrink-0" />}>
                    <MobileUtilityMenu
                      hubEnabled={hubEnabled()}
                      sessionCount={sessionStore.sessionCount}
                      pricingAttentionCount={pricingPending() ? null : pricingAttentionCount()}
                      pricingError={pricingError()}
                      onOpenPricing={() => openPricingDrawer(sidebarPricingTab())}
                      onManageNodes={() => setNodesPanelOpen(true)}
                      theme={uiPrefs.theme}
                      onChangeTheme={uiPrefs.setTheme}
                      soundEnabled={uiPrefs.soundEnabled}
                      onChangeSoundEnabled={uiPrefs.setSoundEnabled}
                    />
                  </Loading>
                </Show>
              }
            />
            <AppMainContent
              locationPath={location.pathname}
              mode={viewState().mode}
              searchActive={search.searchMode}
              sessionCount={sessionStore.sessionCount}
              intro={
                <Switch>
                  <Match when={routeHeader().hero}>
                    {(hero) => (
                      <AppPageHero hero={hero()}>
                        <Show when={sessionSourceNodeId()}>
                          {(sourceNodeId) => (
                            <Loading fallback={<div aria-hidden="true" class="mt-2 h-16" />}>
                              <SessionSourceDetails
                                sourceNodeId={sourceNodeId()}
                                canResume={Boolean(resumeSession()?.resumeCommandPrefix)}
                                resumeDescriptionId={resumeDescriptionId}
                              />
                            </Loading>
                          )}
                        </Show>
                      </AppPageHero>
                    )}
                  </Match>
                  <Match when={showSessionHeroSkeleton()}>
                    <div aria-hidden="true" class="space-y-2 pb-1">
                      <div class="skeleton-shimmer h-3 w-36 rounded-sm" />
                      <div class="skeleton-shimmer h-7 w-72 max-w-full rounded-sm" />
                      <div class="skeleton-shimmer h-3.5 w-64 max-w-full rounded-sm" />
                    </div>
                  </Match>
                </Switch>
              }
            >
              <AppRouteContent
                load={routeLoadModel}
                route={routeContent()}
                search={routeSearchModel}
              />
            </AppMainContent>
            <AppToasts
              messages={[copyMarkdown.sessionCopyNotice]}
              toasts={actionToasts()}
              notices={
                <Show when={hasFloatingNotices()}>
                  <>
                    <Show when={liveSync.liveNotice}>
                      {(notice) => (
                        <div
                          role="status"
                          class="inline-flex max-w-full flex-wrap items-center gap-2 rounded-[10px] border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2 text-xs font-medium text-[var(--console-text-secondary)] shadow-[var(--shadow-overlay)]"
                        >
                          <span>{notice()}</span>
                        </div>
                      )}
                    </Show>
                    <Show when={scanStatusVisible()}>
                      <Loading fallback={null}>
                        <ScanStatusNotice visible issuesOnly={!isDashboardOrSearch()} />
                      </Loading>
                    </Show>
                    <Show when={pricingNoticeVisible()}>
                      <PricingNotice
                        visible
                        attentionCount={pricingAttentionCount()}
                        unmatchedCount={unmatchedModelCount() ?? 0}
                        officialAvailableCount={officialAvailableCount()}
                        unmatchedError={pricingUnmatchedError()}
                        overridesError={pricingOverridesError()}
                        onRetry={retryPricing}
                        onOpenPricing={openPricingDrawer}
                        onDismiss={() => setPricingNoticeDismissed(true)}
                      />
                    </Show>
                    <Show when={hubEnabled()}>
                      <HubStatusNotice
                        sidebarCollapsed={uiPrefs.sidebarCollapsed}
                        onManage={() => setNodesPanelOpen(true)}
                      />
                    </Show>
                    <Show when={sessionLoadNotice()}>
                      {(notice) => (
                        <div
                          role={notice().status === "failed" ? "alert" : "status"}
                          class="flex max-w-full flex-wrap items-center gap-2 rounded-[10px] border border-[var(--console-warning-border)] bg-[var(--console-warning-bg)] px-3 py-2 text-xs text-[var(--console-warning)] shadow-[var(--shadow-overlay)]"
                        >
                          <span>
                            {sessionsError() ??
                              t("Loading sessions… Results are not yet complete.")}
                          </span>
                          <Show when={failedSessionLoadNotice()}>
                            {(failedNotice) => (
                              <button
                                type="button"
                                disabled={failedNotice().retrying}
                                onClick={() => void sessionStore.retrySessions()}
                                class="rounded-md border border-current px-2 py-0.5 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
                              >
                                {t("Retry session load")}
                              </button>
                            )}
                          </Show>
                        </div>
                      )}
                    </Show>
                  </>
                </Show>
              }
            />
          </main>
          <Show when={isMobileViewport()}>
            <Loading fallback={null}>
              <MobileBottomNav
                model={mobileBottomNavModel}
                actions={mobileBottomNavActions}
                sessionDock={sessionRouteActive() ? sessionDock() : null}
                quickNavOpen={quickNavOpen()}
                onCloseQuickNav={closeQuickNav}
              />
            </Loading>
          </Show>
          <Show when={nodesPanelOpen()}>
            <Loading fallback={null}>
              <NodePanel onClose={() => setNodesPanelOpen(false)} />
            </Loading>
          </Show>
          <Show when={pricingDrawerMounted()}>
            <Loading fallback={null}>
              <PricingDrawer
                open={pricingDrawerOpen()}
                onOpenChange={(open) => setPricingDrawerOpen(open)}
                initialTab={pricingDrawerTab()}
                agentCatalog={sessionStore.agentCatalog}
                pricing={modelPricing}
                scopeLabel={formatTimeWindowLabel(timeWindowController.timeWindow)}
                sessionCount={sessionStore.sessionCount}
              />
            </Loading>
          </Show>
          <Show when={commandPaletteMounted()}>
            <Loading fallback={null}>
              <CommandPalette
                open={commandPaletteOpen()}
                onClose={closeCommandPalette}
                onOpenFullSearch={openFullSearchFromPalette}
                agentCatalog={sessionStore.agentCatalog}
                projectDisplayNames={sessionIndexes().projectDisplayNames}
                recentSessions={recentPaletteSessions()}
                bookmarkedSessions={bookmarks.bookmarkedSessions}
                timeWindow={sessionStore.window}
              />
            </Loading>
          </Show>
          <Show when={shortcutHelpOpen()}>
            <Loading fallback={null}>
              <ShortcutHelpDialog
                open={shortcutHelpOpen()}
                onClose={() => setShortcutHelpOpen(false)}
                singleKeyShortcutsEnabled={uiPrefs.singleKeyShortcutsEnabled}
                onChangeSingleKeyShortcutsEnabled={uiPrefs.setSingleKeyShortcutsEnabled}
              />
            </Loading>
          </Show>
          <Show when={sessionAliases.target}>
            {(target) => (
              <Loading fallback={null}>
                <SessionAliasDialog
                  target={target()}
                  onClose={sessionAliases.close}
                  onSave={sessionAliases.save}
                  onRemove={sessionAliases.remove}
                />
              </Loading>
            )}
          </Show>
        </div>
      </MobileSessionDockContext>
    </ResolvedThemeContext>
  );
}
