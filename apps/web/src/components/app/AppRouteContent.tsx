import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import {
  lazy,
  Suspense,
  useCallback,
  useId,
  useMemo,
  useState,
  type ReactNode,
  type RefObject,
  type SetStateAction,
} from "react";
import { Link, useLocation } from "react-router-dom";
import type { SessionDetailPhase } from "../../hooks/useSessionDetail";
import type { SearchSelectionStore } from "../../hooks/useSessionSearch";
import type { AgentCatalog } from "../../lib/agents";
import type { DashboardFilters } from "../../lib/api";
import type {
  AgentInfo,
  AppConfig,
  ApiProjectGroup,
  SearchResult,
  SessionHead,
  SmartTag,
} from "@codesesh/contract";
import { getSessionReferenceKey, type IndexedSession } from "../../lib/session-indexes";
import type { TimeWindowPreset } from "../../lib/time-window";
import type { ViewState } from "../../lib/view-state";
import type { LandingAgentItem } from "../DetailLanding";
import { ErrorBoundary } from "../ErrorBoundary";
import { OverviewSkeleton } from "../overview/OverviewSkeleton";
import { RenderProfiler } from "../RenderProfiler";
import { SessionDetailSkeleton } from "../SessionDetailSkeleton";
import type { SearchFilterState, SearchLoadState, SearchProjectOption } from "./types";
import { SearchControls, type SearchControlsHandle } from "./SearchControls";
import { BUTTON_PRIMARY_CLASS } from "../ui/dialog-styles";
import { EmptyState } from "../ui/empty-state";
import { Funnel, RefreshCw, XCircle } from "../ui/icons";

const loadDetailLanding = () => import("../DetailLanding");
const loadOverviewScreen = () => import("../overview/OverviewScreen");
const loadProjects = () => import("../Projects");
const loadSessionDetail = () => import("../SessionDetail");
const loadSearchResultsPanel = () => import("./SearchResultsPanel");

export function preloadRouteChunk(pathname: string): void {
  if (pathname === "/" || pathname === "") {
    void loadOverviewScreen();
  } else if (pathname.startsWith("/projects")) {
    void loadProjects();
  } else {
    const segments = pathname.split("/").filter(Boolean);
    if (segments.length >= 2) {
      void loadSessionDetail();
    } else if (segments.length === 1) {
      void loadDetailLanding();
    }
  }
}

const DetailLanding = lazy(() =>
  loadDetailLanding().then((module) => ({ default: module.DetailLanding })),
);
const OverviewScreen = lazy(() =>
  loadOverviewScreen().then((module) => ({ default: module.OverviewScreen })),
);
const ProjectsOverview = lazy(() =>
  loadProjects().then((module) => ({ default: module.ProjectsOverview })),
);
const ProjectDashboardView = lazy(() =>
  loadProjects().then((module) => ({ default: module.ProjectDashboardView })),
);
const SessionDetailView = lazy(() =>
  loadSessionDetail().then((module) => ({ default: module.SessionDetailRoute })),
);
const SearchResultsPanel = lazy(() =>
  loadSearchResultsPanel().then((module) => ({ default: module.SearchResultsPanel })),
);

function LazySurface({
  fallback = <OverviewSkeleton />,
  children,
}: {
  fallback?: ReactNode;
  children: ReactNode;
}) {
  useLocale();

  const location = useLocation();
  return (
    <ErrorBoundary key={location.pathname}>
      <Suspense fallback={fallback}>{children}</Suspense>
    </ErrorBoundary>
  );
}

interface LoadModel {
  loading: boolean;
  error: string | null;
  retry: () => void;
}

interface SessionDetailModel {
  phase: SessionDetailPhase;
  retry: () => void;
}

interface OverviewModel {
  window: AppConfig["window"] | null;
  rangePreset: TimeWindowPreset;
  unmatchedModelCount?: number;
  onOpenPricing?: () => void;
}

interface ProjectAgentFilterModel {
  selectedAgent?: string;
  onChangeAgent: (agent?: string) => void;
}

interface SearchContentModel {
  active: boolean;
  query: string;
  state: SearchLoadState;
  agentNameMap: ReadonlyMap<string, string>;
  agents: AgentInfo[];
  projectOptions: SearchProjectOption[];
  projectDisplayNames?: ReadonlyMap<string, string>;
  filters: SearchFilterState;
  onChangeFilters: (next: SetStateAction<SearchFilterState>, draftQuery?: string) => void;
  onClose: () => void;
  onRetry: () => void;
  selectedIndex: number;
  selectionStore?: SearchSelectionStore;
  onSelectIndex?: (index: number) => void;
  scrollResultIntoView?: (result: SearchResult | undefined) => void;
  registerResultRef: (key: string, node: HTMLAnchorElement | null) => void;
  controls: RefObject<SearchControlsHandle | null>;
  onSubmit: (query: string) => void;
  singleKeyShortcutsEnabled?: boolean;
}

interface BookmarkContentModel {
  isBookmarked: (agentKey: string, sessionId: string, sourceNodeId?: string) => boolean;
  toggleSessionBookmark: (session: SessionHead, agentKey: string) => void;
}

interface LandingRouteModel {
  agents: AgentInfo[];
  agentCatalog: AgentCatalog;
  sessions: IndexedSession[];
  bookmarks: BookmarkContentModel;
}

type RootRouteModel = Extract<ViewState, { mode: "root" }> & {
  agentCatalog: AgentCatalog;
  projectCount: number;
  overview: OverviewModel;
};

type ProjectsRouteModel = Extract<ViewState, { mode: "projects" }> & {
  agentCatalog: AgentCatalog;
  projectsLoad: LoadModel;
  window: AppConfig["window"] | null;
};

type ProjectRouteModel = Extract<ViewState, { mode: "project" }> & {
  agentCatalog: AgentCatalog;
  project: ApiProjectGroup | null;
  projectLoad: LoadModel;
  sessions: IndexedSession[];
  agentFilter: ProjectAgentFilterModel;
  overview: OverviewModel;
};

type AgentRouteModel = Extract<ViewState, { mode: "agent" }> & LandingRouteModel;

type SessionRouteModel = Extract<ViewState, { mode: "session" }> &
  LandingRouteModel & {
    detail: SessionDetailModel;
    detailHighlightQuery: string;
    onClearDetailHighlight?: () => void;
    childSessionsByParentRouteKey: ReadonlyMap<string, SessionHead[]>;
    singleKeyShortcutsEnabled?: boolean;
  };

type MissingAgentRouteModel = Extract<ViewState, { mode: "missingAgent" }> & LandingRouteModel;

export type AppRouteModel =
  | RootRouteModel
  | ProjectsRouteModel
  | ProjectRouteModel
  | AgentRouteModel
  | SessionRouteModel
  | MissingAgentRouteModel
  | Extract<ViewState, { mode: "invalidRoute" }>;

interface AppRouteContentProps {
  load: LoadModel;
  search: SearchContentModel;
  route: AppRouteModel;
}

function landingAgentItems(agents: AgentInfo[]): LandingAgentItem[] {
  return agents.map((agent) => ({
    key: agent.name.toLowerCase(),
    name: agent.displayName,
    icon: agent.icon,
    iconColored: agent.iconColored,
    count: agent.count,
  }));
}

function SearchRouteContent({
  search,
  controlsRef,
}: {
  search: SearchContentModel;
  controlsRef: RefObject<SearchControlsHandle | null>;
}) {
  useLocale();

  const filtersId = useId();
  const activeFilters = Object.values(search.filters).filter(Boolean).length;
  const [filtersOpen, setFiltersOpen] = useState(activeFilters > 0);
  const [hadActiveFilters, setHadActiveFilters] = useState(activeFilters > 0);
  if (activeFilters > 0 && !hadActiveFilters) {
    setHadActiveFilters(true);
    setFiltersOpen(true);
  } else if (activeFilters === 0 && hadActiveFilters) {
    setHadActiveFilters(false);
  }
  const onChangeFilters = search.onChangeFilters;
  const handleChangeFilters = useCallback(
    (next: SetStateAction<SearchFilterState>) => {
      const draftQuery = controlsRef.current?.getValue();
      onChangeFilters(next, draftQuery);
    },
    [controlsRef, onChangeFilters],
  );
  const resultCount = search.state.status === "loaded" ? search.state.results.length : 0;
  return (
    <RenderProfiler
      id="SearchResultsPanel"
      detail={{ results: resultCount, loading: search.state.status === "loading" }}
    >
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <SearchControls
          ref={controlsRef}
          onSubmit={search.onSubmit}
          initialQuery={search.query}
          autoFocus
        />
        <button
          type="button"
          aria-expanded={filtersOpen}
          aria-controls={filtersOpen ? filtersId : undefined}
          onClick={() => setFiltersOpen((open) => !open)}
          className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-3 text-xs font-medium text-[var(--console-text)] shadow-[var(--shadow-raised)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <Funnel aria-hidden="true" className="size-3.5 text-[var(--console-muted)]" />
          {t("Filters")}
          <span
            aria-hidden={activeFilters === 0 || undefined}
            className={
              activeFilters > 0
                ? "console-mono inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-[var(--brand-soft)] px-1 text-[10px] text-[var(--brand)]"
                : "console-mono pointer-events-none invisible inline-flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[10px] select-none"
            }
          >
            {activeFilters > 0 ? activeFilters : 0}
          </span>
        </button>
      </div>
      <LazySurface>
        <SearchResultsPanel
          query={search.query}
          state={search.state}
          filtersOpen={filtersOpen}
          filtersId={filtersId}
          agentNameMap={search.agentNameMap}
          agents={search.agents}
          projects={search.projectOptions}
          projectDisplayNames={search.projectDisplayNames}
          filters={search.filters}
          onChangeFilters={handleChangeFilters}
          onRetry={search.onRetry}
          selectedIndex={search.selectedIndex}
          selectionStore={search.selectionStore}
          onSelectIndex={search.onSelectIndex}
          scrollResultIntoView={search.scrollResultIntoView}
          registerResultRef={search.registerResultRef}
          singleKeyShortcutsEnabled={search.singleKeyShortcutsEnabled}
        />
      </LazySurface>
    </RenderProfiler>
  );
}

function LoadError({ load }: { load: LoadModel }) {
  useLocale();

  return (
    <EmptyState
      role="alert"
      tone="error"
      icon={<XCircle className="size-4" />}
      title={load.error}
      className="mx-auto max-w-4xl"
    >
      <button type="button" onClick={load.retry} className={`${BUTTON_PRIMARY_CLASS} mt-1.5`}>
        <RefreshCw aria-hidden="true" className="size-3.5" />
        {t("Retry")}
      </button>
    </EmptyState>
  );
}

function RootRouteContent({
  route,
  onSelectModel,
  onSelectTag,
}: {
  route: RootRouteModel;
  onSelectModel: (model: string, scope: DashboardFilters) => void;
  onSelectTag: (tag: SmartTag, scope: DashboardFilters) => void;
}) {
  useLocale();

  return (
    <RenderProfiler id="OverviewScreen" detail={{ projects: route.projectCount }}>
      <LazySurface>
        <OverviewScreen
          window={route.overview.window}
          agentCatalog={route.agentCatalog}
          rangePreset={route.overview.rangePreset}
          unmatchedModelCount={route.overview.unmatchedModelCount}
          onOpenPricing={route.overview.onOpenPricing}
          onSelectModel={onSelectModel}
          onSelectTag={onSelectTag}
        />
      </LazySurface>
    </RenderProfiler>
  );
}

function ProjectsRouteContent({ route }: { route: ProjectsRouteModel }) {
  useLocale();

  return (
    <LazySurface>
      <ProjectsOverview
        window={route.window}
        agentCatalog={route.agentCatalog}
        loading={route.projectsLoad.loading}
        error={route.projectsLoad.error}
        onRetry={route.projectsLoad.retry}
      />
    </LazySurface>
  );
}

function ProjectRouteContent({
  route,
  onSelectModel,
}: {
  route: ProjectRouteModel;
  onSelectModel: (model: string, scope: DashboardFilters) => void;
}) {
  useLocale();

  return (
    <LazySurface>
      <ProjectDashboardView
        project={route.project}
        loading={route.projectLoad.loading}
        error={route.projectLoad.error}
        onRetry={route.projectLoad.retry}
        agentCatalog={route.agentCatalog}
        projectKey={route.activeProjectKey}
        sessions={route.sessions}
        activeAgent={route.agentFilter.selectedAgent}
        onChangeAgent={route.agentFilter.onChangeAgent}
        onSelectModel={onSelectModel}
        timeWindow={route.overview.window}
        rangePreset={route.overview.rangePreset}
      />
    </LazySurface>
  );
}

function AgentRouteContent({ route }: { route: AgentRouteModel }) {
  useLocale();

  const agentItems = useMemo(() => landingAgentItems(route.agents), [route.agents]);
  const toggleSessionBookmark = route.bookmarks.toggleSessionBookmark;
  const toggleBookmark = useCallback(
    (session: IndexedSession) => toggleSessionBookmark(session, session.reference.agentName),
    [toggleSessionBookmark],
  );
  return (
    <LazySurface>
      <DetailLanding
        type="agent"
        agentCatalog={route.agentCatalog}
        sessions={route.sessions}
        agentItems={agentItems}
        activeAgentKey={route.activeAgentKey}
        isBookmarked={route.bookmarks.isBookmarked}
        onToggleBookmark={toggleBookmark}
      />
    </LazySurface>
  );
}

function SessionRouteContent({ route }: { route: SessionRouteModel }) {
  useLocale();

  const agentItems = useMemo(() => landingAgentItems(route.agents), [route.agents]);
  const { phase } = route.detail;
  const currentSession = phase.kind === "ready" ? phase.session : null;
  const currentSessionAgentName = currentSession?.reference.agentName;
  const currentSessionId = currentSession?.reference.sessionId;
  const currentSessionSourceNodeId = currentSession?.reference.sourceNodeId;
  const childSessions = useMemo(() => {
    if (!currentSessionAgentName || !currentSessionId) return [];
    return (
      route.childSessionsByParentRouteKey.get(
        getSessionReferenceKey({
          agentName: currentSessionAgentName,
          sessionId: currentSessionId,
          sourceNodeId: currentSessionSourceNodeId,
        }),
      ) ?? []
    );
  }, [
    route.childSessionsByParentRouteKey,
    currentSessionAgentName,
    currentSessionId,
    currentSessionSourceNodeId,
  ]);
  const toggleSessionBookmark = route.bookmarks.toggleSessionBookmark;
  const toggleBookmark = useCallback(
    (session: IndexedSession) => toggleSessionBookmark(session, session.reference.agentName),
    [toggleSessionBookmark],
  );

  if (phase.kind === "loading") return <SessionDetailSkeleton />;
  if (phase.kind === "missing") {
    return (
      <LazySurface>
        <DetailLanding
          type="missing-session"
          agentCatalog={route.agentCatalog}
          sessions={route.sessions}
          agentItems={agentItems}
          activeAgentKey={route.activeAgentKey}
          attemptedSessionId={route.activeSessionId}
          isBookmarked={route.bookmarks.isBookmarked}
          onToggleBookmark={toggleBookmark}
        />
      </LazySurface>
    );
  }
  if (phase.kind === "load-failed") {
    return (
      <LazySurface>
        <DetailLanding
          type="load-failed"
          agentCatalog={route.agentCatalog}
          sessions={route.sessions}
          agentItems={agentItems}
          loadFailureMessage={phase.message}
          isBookmarked={route.bookmarks.isBookmarked}
          onToggleBookmark={toggleBookmark}
          onRetry={route.detail.retry}
        />
      </LazySurface>
    );
  }
  return (
    <RenderProfiler
      id="SessionDetail"
      detail={{
        messages: phase.session.messages.length,
        session: phase.session.reference.sessionId,
      }}
    >
      <LazySurface fallback={<SessionDetailSkeleton />}>
        <SessionDetailView
          key={getSessionReferenceKey(phase.session.reference)}
          session={phase.session}
          messagePaging={phase.messagePaging}
          agentCatalog={route.agentCatalog}
          highlightQuery={route.detailHighlightQuery}
          onClearHighlight={route.onClearDetailHighlight}
          childSessions={childSessions}
          singleKeyShortcutsEnabled={route.singleKeyShortcutsEnabled}
        />
      </LazySurface>
    </RenderProfiler>
  );
}

function MissingAgentRouteContent({ route }: { route: MissingAgentRouteModel }) {
  useLocale();

  const agentItems = useMemo(() => landingAgentItems(route.agents), [route.agents]);
  return (
    <LazySurface>
      <DetailLanding
        type="missing-agent"
        agentCatalog={route.agentCatalog}
        sessions={route.sessions}
        agentItems={agentItems}
        attemptedAgentKey={route.attemptedKey}
        isBookmarked={route.bookmarks.isBookmarked}
        onToggleBookmark={(session) =>
          route.bookmarks.toggleSessionBookmark(session, session.reference.agentName)
        }
      />
    </LazySurface>
  );
}

function InvalidRouteContent() {
  useLocale();

  return (
    <div
      role="alert"
      className="rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] p-6"
    >
      <h3 className="console-mono mb-2 text-sm font-semibold text-[var(--console-text)]">
        {t("Page not found")}
      </h3>
      <p className="console-mono mb-3 text-xs text-[var(--console-text-secondary)]">
        {t("This address does not match any dashboard, agent, or session route.")}
      </p>
      <Link
        to="/"
        className="console-mono text-xs text-[var(--console-accent)] underline underline-offset-2"
      >
        {t("Back to dashboard")}
      </Link>
    </div>
  );
}

function RouteContent({
  route,
  onSelectModel,
  onSelectTag,
}: {
  route: AppRouteModel;
  onSelectModel: (model: string, scope: DashboardFilters) => void;
  onSelectTag: (tag: SmartTag, scope: DashboardFilters) => void;
}) {
  useLocale();

  switch (route.mode) {
    case "root":
      return (
        <RootRouteContent route={route} onSelectModel={onSelectModel} onSelectTag={onSelectTag} />
      );
    case "projects":
      return <ProjectsRouteContent route={route} />;
    case "project":
      return <ProjectRouteContent route={route} onSelectModel={onSelectModel} />;
    case "agent":
      return <AgentRouteContent route={route} />;
    case "session":
      return <SessionRouteContent route={route} />;
    case "missingAgent":
      return <MissingAgentRouteContent route={route} />;
    case "invalidRoute":
      return <InvalidRouteContent />;
  }
}

export function AppRouteContent({ load, search, route }: AppRouteContentProps) {
  useLocale();

  const { onChangeFilters } = search;
  const handleSelectModel = useCallback(
    (model: string, scope: DashboardFilters) => {
      onChangeFilters(
        {
          ...(scope.project ? { project: scope.project } : {}),
          ...(scope.agent ? { agent: scope.agent } : {}),
          ...(scope.sourceNodeId ? { sourceNodeId: scope.sourceNodeId } : {}),
        },
        `model:"${model}"`,
      );
    },
    [onChangeFilters],
  );

  const handleSelectTag = useCallback(
    (tag: SmartTag, scope: DashboardFilters) => {
      onChangeFilters(
        {
          ...(scope.agent ? { agent: scope.agent } : {}),
          ...(scope.sourceNodeId ? { sourceNodeId: scope.sourceNodeId } : {}),
          tag,
        },
        "",
      );
    },
    [onChangeFilters],
  );

  if (load.loading) {
    return route.mode === "session" ? <SessionDetailSkeleton /> : <OverviewSkeleton />;
  }
  if (search.active) return <SearchRouteContent search={search} controlsRef={search.controls} />;
  if (load.error) return <LoadError load={load} />;
  return (
    <RouteContent route={route} onSelectModel={handleSelectModel} onSelectTag={handleSelectTag} />
  );
}
