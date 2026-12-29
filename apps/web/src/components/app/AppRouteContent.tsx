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
} from "solid-js";
import type { JSX } from "@solidjs/web";
import { useLocation } from "@solidjs/router";
import type {
  AgentInfo,
  AppConfig,
  ApiProjectGroup,
  SearchResult,
  SessionHead,
  SmartTag,
} from "@codesesh/contract";
import type { SessionDetailPhase } from "../../hooks/useSessionDetail";
import type { SearchSelectionStore, SearchStateUpdater } from "../../hooks/useSessionSearch";
import { t } from "../../i18n/translate";
import type { AgentCatalog } from "../../lib/agents";
import type { DashboardFilters } from "../../lib/api";
import { Link } from "../../lib/router-link";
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

const DetailLanding = lazy(loadDetailLanding, { export: "DetailLanding" });
const OverviewScreen = lazy(loadOverviewScreen, { export: "OverviewScreen" });
const ProjectsOverview = lazy(loadProjects, { export: "ProjectsOverview" });
const ProjectDashboardView = lazy(loadProjects, { export: "ProjectDashboardView" });
const SessionDetailView = lazy(loadSessionDetail, { export: "SessionDetailRoute" });
const SearchResultsPanel = lazy(loadSearchResultsPanel, { export: "SearchResultsPanel" });

export function preloadRouteChunk(pathname: string): void {
  if (pathname === "/" || pathname === "") {
    void OverviewScreen.preload();
  } else if (pathname.startsWith("/projects")) {
    void ProjectsOverview.preload();
    void ProjectDashboardView.preload();
  } else {
    const segments = pathname.split("/").filter(Boolean);
    if (segments.length >= 2) {
      void SessionDetailView.preload();
    } else if (segments.length === 1) {
      void DetailLanding.preload();
    }
  }
}

function LazySurface(props: { fallback?: JSX.Element; children: JSX.Element }): JSX.Element {
  const location = useLocation();
  return (
    <ErrorBoundary resetKey={location.pathname}>
      <Loading fallback={props.fallback ?? <OverviewSkeleton />}>{props.children}</Loading>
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
  onChangeFilters: (next: SearchStateUpdater<SearchFilterState>, draftQuery?: string) => void;
  onClose: () => void;
  onRetry: () => void;
  selectedIndex: number;
  selectionStore?: SearchSelectionStore;
  onSelectIndex?: (index: number) => void;
  scrollResultIntoView?: (result: SearchResult | undefined) => void;
  registerResultRef: (key: string, node: HTMLAnchorElement | null) => void;
  controls: { current: SearchControlsHandle | null };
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

function SearchRouteContent(props: {
  search: SearchContentModel;
  controlsRef: { current: SearchControlsHandle | null };
}): JSX.Element {
  const filtersId = createUniqueId();
  const activeFilters = createMemo(
    () => Object.values(props.search.filters).filter(Boolean).length,
  );
  const hasActiveFilters = createMemo(() => activeFilters() > 0);
  const [filtersOpen, setFiltersOpen] = createSignal<boolean | null>(null);

  createEffect(
    () => hasActiveFilters(),
    (hasActive, prev) => {
      if (hasActive) {
        if (!prev) setFiltersOpen(true);
      } else if (prev === true) {
        // Keep the filter bar open after clearing filters unless the user explicitly collapsed it.
        setFiltersOpen((current) => current ?? true);
      }
    },
  );

  const isFiltersOpen = () => filtersOpen() ?? hasActiveFilters();
  const handleChangeFilters = (next: SearchStateUpdater<SearchFilterState>) => {
    const draftQuery = props.controlsRef.current?.getValue();
    props.search.onChangeFilters(next, draftQuery);
  };
  const resultCount = () =>
    props.search.state.status === "loaded" ? props.search.state.results.length : 0;

  return (
    <RenderProfiler
      id="SearchResultsPanel"
      detail={{ results: resultCount(), loading: props.search.state.status === "loading" }}
    >
      <div class="mb-2 flex flex-wrap items-center gap-2">
        <SearchControls
          handleRef={props.controlsRef}
          onSubmit={(query) => props.search.onSubmit(query)}
          initialQuery={props.search.query}
          autoFocus
        />
        <button
          type="button"
          aria-expanded={isFiltersOpen() ? "true" : "false"}
          aria-controls={isFiltersOpen() ? filtersId : undefined}
          onClick={() => setFiltersOpen(!isFiltersOpen())}
          class="inline-flex h-9 items-center gap-1.5 rounded-lg border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-3 text-xs font-medium text-[var(--console-text)] shadow-[var(--shadow-raised)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <Funnel aria-hidden="true" class="size-3.5 text-[var(--console-muted)]" />
          {t("Filters")}
          <span
            aria-hidden={activeFilters() === 0 ? "true" : undefined}
            class={
              activeFilters() > 0
                ? "console-mono inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-[var(--brand-soft)] px-1 text-[10px] text-[var(--brand)]"
                : "console-mono pointer-events-none invisible inline-flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[10px] select-none"
            }
          >
            {activeFilters() > 0 ? activeFilters() : 0}
          </span>
        </button>
      </div>
      <LazySurface>
        <SearchResultsPanel
          query={props.search.query}
          state={props.search.state}
          filtersOpen={isFiltersOpen()}
          filtersId={filtersId}
          agentNameMap={props.search.agentNameMap}
          agents={props.search.agents}
          projects={props.search.projectOptions}
          projectDisplayNames={props.search.projectDisplayNames}
          filters={props.search.filters}
          onChangeFilters={handleChangeFilters}
          onRetry={props.search.onRetry}
          selectedIndex={props.search.selectedIndex}
          selectionStore={props.search.selectionStore}
          onSelectIndex={props.search.onSelectIndex}
          scrollResultIntoView={props.search.scrollResultIntoView}
          registerResultRef={props.search.registerResultRef}
          singleKeyShortcutsEnabled={props.search.singleKeyShortcutsEnabled}
        />
      </LazySurface>
    </RenderProfiler>
  );
}

function LoadError(props: { load: LoadModel }): JSX.Element {
  return (
    <EmptyState
      role="alert"
      tone="error"
      icon={<XCircle class="size-4" />}
      title={props.load.error}
      class="mx-auto max-w-4xl"
    >
      <button
        type="button"
        onClick={() => props.load.retry()}
        class={`${BUTTON_PRIMARY_CLASS} mt-1.5`}
      >
        <RefreshCw aria-hidden="true" class="size-3.5" />
        {t("Retry")}
      </button>
    </EmptyState>
  );
}

function RootRouteContent(props: {
  route: RootRouteModel;
  onSelectModel: (model: string, scope: DashboardFilters) => void;
  onSelectTag: (tag: SmartTag, scope: DashboardFilters) => void;
}): JSX.Element {
  return (
    <RenderProfiler id="OverviewScreen" detail={{ projects: props.route.projectCount }}>
      <LazySurface>
        <OverviewScreen
          window={props.route.overview.window}
          agentCatalog={props.route.agentCatalog}
          rangePreset={props.route.overview.rangePreset}
          unmatchedModelCount={props.route.overview.unmatchedModelCount}
          onOpenPricing={props.route.overview.onOpenPricing}
          onSelectModel={props.onSelectModel}
          onSelectTag={props.onSelectTag}
        />
      </LazySurface>
    </RenderProfiler>
  );
}

function ProjectsRouteContent(props: { route: ProjectsRouteModel }): JSX.Element {
  return (
    <LazySurface>
      <ProjectsOverview
        window={props.route.window}
        agentCatalog={props.route.agentCatalog}
        loading={props.route.projectsLoad.loading}
        error={props.route.projectsLoad.error}
        onRetry={props.route.projectsLoad.retry}
      />
    </LazySurface>
  );
}

function ProjectRouteContent(props: {
  route: ProjectRouteModel;
  onSelectModel: (model: string, scope: DashboardFilters) => void;
}): JSX.Element {
  return (
    <LazySurface>
      <ProjectDashboardView
        project={props.route.project}
        loading={props.route.projectLoad.loading}
        error={props.route.projectLoad.error}
        onRetry={props.route.projectLoad.retry}
        agentCatalog={props.route.agentCatalog}
        projectKey={props.route.activeProjectKey}
        sessions={props.route.sessions}
        activeAgent={props.route.agentFilter.selectedAgent}
        onChangeAgent={props.route.agentFilter.onChangeAgent}
        onSelectModel={props.onSelectModel}
        timeWindow={props.route.overview.window}
        rangePreset={props.route.overview.rangePreset}
      />
    </LazySurface>
  );
}

function AgentRouteContent(props: { route: AgentRouteModel }): JSX.Element {
  const agentItems = createMemo(() => landingAgentItems(props.route.agents));
  const toggleBookmark = (session: IndexedSession) =>
    props.route.bookmarks.toggleSessionBookmark(session, session.reference.agentName);

  return (
    <LazySurface>
      <DetailLanding
        type="agent"
        agentCatalog={props.route.agentCatalog}
        sessions={props.route.sessions}
        agentItems={agentItems()}
        activeAgentKey={props.route.activeAgentKey}
        isBookmarked={props.route.bookmarks.isBookmarked}
        onToggleBookmark={toggleBookmark}
      />
    </LazySurface>
  );
}

function SessionRouteContent(props: { route: SessionRouteModel }): JSX.Element {
  const agentItems = createMemo(() => landingAgentItems(props.route.agents));
  const readyPhase = createMemo(() => {
    const phase = props.route.detail.phase;
    return phase.kind === "ready" ? phase : null;
  });
  const loadFailedPhase = createMemo(() => {
    const phase = props.route.detail.phase;
    return phase.kind === "load-failed" ? phase : null;
  });
  const readySession = createMemo(() => readyPhase()?.session ?? null);
  const readySessionKey = createMemo(() => {
    const session = readySession();
    return session ? getSessionReferenceKey(session.reference) : null;
  });
  const childSessions = createMemo(() => {
    const session = readySession();
    if (!session) return [];
    return (
      props.route.childSessionsByParentRouteKey.get(
        getSessionReferenceKey({
          agentName: session.reference.agentName,
          sessionId: session.reference.sessionId,
          sourceNodeId: session.reference.sourceNodeId,
        }),
      ) ?? []
    );
  });
  const toggleBookmark = (session: IndexedSession) =>
    props.route.bookmarks.toggleSessionBookmark(session, session.reference.agentName);

  return (
    <Switch>
      <Match when={props.route.detail.phase.kind === "loading"}>
        <SessionDetailSkeleton />
      </Match>
      <Match when={props.route.detail.phase.kind === "missing"}>
        <LazySurface>
          <DetailLanding
            type="missing-session"
            agentCatalog={props.route.agentCatalog}
            sessions={props.route.sessions}
            agentItems={agentItems()}
            activeAgentKey={props.route.activeAgentKey}
            attemptedSessionId={props.route.activeSessionId}
            isBookmarked={props.route.bookmarks.isBookmarked}
            onToggleBookmark={toggleBookmark}
          />
        </LazySurface>
      </Match>
      <Match when={loadFailedPhase()}>
        {(failed) => (
          <LazySurface>
            <DetailLanding
              type="load-failed"
              agentCatalog={props.route.agentCatalog}
              sessions={props.route.sessions}
              agentItems={agentItems()}
              loadFailureMessage={failed().message}
              isBookmarked={props.route.bookmarks.isBookmarked}
              onToggleBookmark={toggleBookmark}
              onRetry={props.route.detail.retry}
            />
          </LazySurface>
        )}
      </Match>
      <Match when={readyPhase()}>
        {(ready) => (
          <Show when={readySessionKey()} keyed>
            <RenderProfiler
              id="SessionDetail"
              detail={{
                messages: readySession()!.messages.length,
                session: readySession()!.reference.sessionId,
              }}
            >
              <LazySurface fallback={<SessionDetailSkeleton />}>
                <SessionDetailView
                  session={readySession()!}
                  messagePaging={ready().messagePaging}
                  agentCatalog={props.route.agentCatalog}
                  highlightQuery={props.route.detailHighlightQuery}
                  onClearHighlight={props.route.onClearDetailHighlight}
                  childSessions={childSessions()}
                  singleKeyShortcutsEnabled={props.route.singleKeyShortcutsEnabled}
                />
              </LazySurface>
            </RenderProfiler>
          </Show>
        )}
      </Match>
    </Switch>
  );
}

function MissingAgentRouteContent(props: { route: MissingAgentRouteModel }): JSX.Element {
  const agentItems = createMemo(() => landingAgentItems(props.route.agents));
  return (
    <LazySurface>
      <DetailLanding
        type="missing-agent"
        agentCatalog={props.route.agentCatalog}
        sessions={props.route.sessions}
        agentItems={agentItems()}
        attemptedAgentKey={props.route.attemptedKey}
        isBookmarked={props.route.bookmarks.isBookmarked}
        onToggleBookmark={(session) =>
          props.route.bookmarks.toggleSessionBookmark(session, session.reference.agentName)
        }
      />
    </LazySurface>
  );
}

function InvalidRouteContent(): JSX.Element {
  return (
    <div
      role="alert"
      class="rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] p-6"
    >
      <h3 class="console-mono mb-2 text-sm font-semibold text-[var(--console-text)]">
        {t("Page not found")}
      </h3>
      <p class="console-mono mb-3 text-xs text-[var(--console-text-secondary)]">
        {t("This address does not match any dashboard, agent, or session route.")}
      </p>
      <Link
        to="/"
        class="console-mono text-xs text-[var(--console-accent)] underline underline-offset-2"
      >
        {t("Back to dashboard")}
      </Link>
    </div>
  );
}

function RouteContent(props: {
  route: AppRouteModel;
  onSelectModel: (model: string, scope: DashboardFilters) => void;
  onSelectTag: (tag: SmartTag, scope: DashboardFilters) => void;
}): JSX.Element {
  return (
    <Switch>
      <Match when={props.route.mode === "root" ? props.route : false}>
        {(route) => (
          <RootRouteContent
            route={route()}
            onSelectModel={props.onSelectModel}
            onSelectTag={props.onSelectTag}
          />
        )}
      </Match>
      <Match when={props.route.mode === "projects" ? props.route : false}>
        {(route) => <ProjectsRouteContent route={route()} />}
      </Match>
      <Match when={props.route.mode === "project" ? props.route : false}>
        {(route) => <ProjectRouteContent route={route()} onSelectModel={props.onSelectModel} />}
      </Match>
      <Match when={props.route.mode === "agent" ? props.route : false}>
        {(route) => <AgentRouteContent route={route()} />}
      </Match>
      <Match when={props.route.mode === "session" ? props.route : false}>
        {(route) => <SessionRouteContent route={route()} />}
      </Match>
      <Match when={props.route.mode === "missingAgent" ? props.route : false}>
        {(route) => <MissingAgentRouteContent route={route()} />}
      </Match>
      <Match when={props.route.mode === "invalidRoute"}>
        <InvalidRouteContent />
      </Match>
    </Switch>
  );
}

export function AppRouteContent(props: AppRouteContentProps): JSX.Element {
  const handleSelectModel = (model: string, scope: DashboardFilters) => {
    props.search.onChangeFilters(
      {
        ...(scope.project ? { project: scope.project } : {}),
        ...(scope.agent ? { agent: scope.agent } : {}),
        ...(scope.sourceNodeId ? { sourceNodeId: scope.sourceNodeId } : {}),
      },
      `model:"${model}"`,
    );
  };

  const handleSelectTag = (tag: SmartTag, scope: DashboardFilters) => {
    props.search.onChangeFilters(
      {
        ...(scope.agent ? { agent: scope.agent } : {}),
        ...(scope.sourceNodeId ? { sourceNodeId: scope.sourceNodeId } : {}),
        tag,
      },
      "",
    );
  };

  return (
    <Switch
      fallback={
        <RouteContent
          route={props.route}
          onSelectModel={handleSelectModel}
          onSelectTag={handleSelectTag}
        />
      }
    >
      <Match when={props.load.loading}>
        <Show when={props.route.mode === "session"} fallback={<OverviewSkeleton />}>
          <SessionDetailSkeleton />
        </Show>
      </Match>
      <Match when={props.search.active}>
        <SearchRouteContent search={props.search} controlsRef={props.search.controls} />
      </Match>
      <Match when={props.load.error}>
        <LoadError load={props.load} />
      </Match>
    </Switch>
  );
}
