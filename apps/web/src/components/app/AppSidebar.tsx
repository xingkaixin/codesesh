import { useFluidHover } from "../../hooks/useFluidHover";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { sourceName } from "../nodes/SourceBadge";
import type { BookmarkView, ApiProjectGroup, SessionHead, SourceNode } from "@codesesh/contract";
import { useScanStatus } from "../../hooks/useScanStatus";
import { useSidebarKeyboardNavigation } from "../../hooks/useSidebarKeyboardNavigation";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { getSessionBookmarkKey } from "../../lib/bookmarks";
import {
  getSessionReferenceKey,
  getSessionRoutePath,
  type SidebarSessionLookup,
} from "../../lib/session-indexes";
import { getSessionDisplayTitle } from "../../lib/session-title";
import {
  buildProjectDisplayNameMap,
  getProjectGroupIdentity,
  getProjectIdentityKey,
  getProjectPath,
} from "../../lib/projects";
import type { ViewState } from "../../lib/view-state";
import { AgentIcon } from "../AgentIcon";
import { RenderProfiler } from "../RenderProfiler";
import { ResourceLoadFailure } from "../ResourceLoadFailure";
import { SessionActionsMenu } from "../SessionActionsMenu";
import { Bookmark, Folder, LayoutDashboard, PanelLeftClose, Search } from "../ui/icons";
import { EmptyState } from "../ui/empty-state";
import { Kbd } from "../ui/kbd";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { ScrollArea } from "../ui/scroll-area";
import { Link } from "react-router-dom";
import type { Theme } from "../../hooks/useUiPreferences";
import { cn } from "../../lib/utils";
import { SidebarFooter } from "./SidebarFooter";

declare const __APP_VERSION__: string;

const SessionTreeSidebar = lazy(() =>
  import("../SessionTreeSidebar").then((module) => ({ default: module.SessionTreeSidebar })),
);

const SIDEBAR_PROJECT_LIMIT = 8;

function navItemClass(isSelected: boolean, size: "md" | "sm" = "md"): string {
  return cn(
    "flex w-full items-center gap-2.5 rounded-lg pr-2.5 pl-2 text-left text-[var(--console-text)] motion-hover focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
    size === "md" ? "h-9 text-[13px]" : "h-8 text-xs",
    isSelected
      ? "bg-[var(--console-sidebar-accent)] font-medium"
      : "hover:bg-[var(--console-sidebar-accent)]/60",
  );
}

function NavCount({ value }: { value: number }) {
  return (
    <span className="console-mono ml-auto inline-flex h-[18px] min-w-[18px] shrink-0 items-center justify-center rounded-full bg-[var(--console-sidebar-accent)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)]">
      {value}
    </span>
  );
}

function BookmarkCount({ value }: { value: number }) {
  const prevRef = useRef(value);
  const [popSeq, setPopSeq] = useState(0);

  useEffect(() => {
    const prev = prevRef.current;
    prevRef.current = value;
    if (value > prev) setPopSeq((seq) => seq + 1);
  }, [value]);

  useEffect(() => {
    if (popSeq === 0) return;
    const timer = window.setTimeout(() => setPopSeq(0), 460);
    return () => window.clearTimeout(timer);
  }, [popSeq]);

  return (
    <span
      key={popSeq > 0 ? `pop-${popSeq}` : "rest"}
      className={cn("console-mono", popSeq > 0 && "nt-pop-count")}
    >
      {value}
    </span>
  );
}

function NavLabel({ children }: { children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-2 px-3 pt-2.5 pb-1 text-[11px] text-[var(--console-muted)]">
      {children}
    </div>
  );
}

function ScanAwareEmptyState({ scanning, empty }: { scanning: string; empty: string }) {
  useLocale();

  const scanStatus = useScanStatus();
  return (
    <span className="block px-3 py-1.5 text-xs text-[var(--console-muted)]">
      {scanStatus?.active ? scanning : empty}
    </span>
  );
}

function ProjectNavList({
  projects,
  selectedProjectNavigationId,
}: {
  projects: ApiProjectGroup[];
  selectedProjectNavigationId: string | null;
}) {
  useLocale();

  const visibleProjects = projects.slice(0, SIDEBAR_PROJECT_LIMIT);
  const selectedProject = selectedProjectNavigationId
    ? projects.find((project) => {
        const identity = getProjectGroupIdentity(project);
        return getProjectIdentityKey(identity) === selectedProjectNavigationId;
      })
    : undefined;
  if (selectedProject && !visibleProjects.includes(selectedProject)) {
    visibleProjects.push(selectedProject);
  }

  return (
    <OverflowTooltipGroup>
      {visibleProjects.map((project) => {
        const projectIdentity = getProjectGroupIdentity(project);
        const isSelected = selectedProjectNavigationId === getProjectIdentityKey(projectIdentity);
        return (
          <li key={`${project.identityKind}:${project.identityKey}`}>
            <Link
              data-fluid-item
              to={getProjectPath(projectIdentity)}
              data-active={isSelected ? "true" : undefined}
              aria-current={isSelected ? "page" : undefined}
              className={cn("min-w-0", navItemClass(isSelected, "sm"))}
            >
              <Folder
                aria-hidden="true"
                className="size-[18px] shrink-0 text-[var(--console-text-secondary)]"
              />
              <OverflowTooltip text={project.displayName} className="min-w-0 flex-1">
                <span className="console-mono min-w-0 flex-1 truncate">{project.displayName}</span>
              </OverflowTooltip>
              <NavCount value={project.sessionCount} />
            </Link>
          </li>
        );
      })}
    </OverflowTooltipGroup>
  );
}

export interface AppSidebarViewModel {
  sidebarCollapsed: boolean;
  viewState: ViewState;
  agentCatalog: AgentCatalog;
  projects: ApiProjectGroup[];
  projectCount: number;
  projectsError: string | null;
  projectsLoading: boolean;
  selectedProjectNavigationId: string | null;
  bookmarkedSessions: BookmarkView[];
  bookmarksError: string | null;
  bookmarksLoading: boolean;
  sidebarSessions: SessionHead[];
  sidebarSessionLookup: SidebarSessionLookup;
  bookmarkedSidebarSessionReferences: Set<string>;
  sourceNodes?: SourceNode[];
  isSearchMode: boolean;
  shortcutHelpOpen: boolean;
  commandPaletteOpen?: boolean;
  hubEnabled: boolean;
  sessionCount: number;
  /** `null` while unmatched models are still being counted. */
  pricingAttentionCount?: number | null;
  pricingError?: boolean;
  theme: Theme;
  soundEnabled?: boolean;
  singleKeyShortcutsEnabled?: boolean;
}

export interface AppSidebarActions {
  onCollapse: () => void;
  onToggleBookmark: (session: BookmarkView) => void;
  onSelectFlatSidebarSession: (session: SessionHead) => void;
  onCopySessionAsMarkdown: (session: SessionHead) => void;
  onToggleSidebarSessionBookmark: (session: SessionHead) => void;
  onRenameSession: (session: SessionHead) => void;
  onRenameBookmarkedSession: (session: BookmarkView) => void;
  onRetryProjects: () => void;
  onRetryBookmarks: () => void;
  onOpenSearch: () => void;
  onOpenPricing?: () => void;
  onManageNodes?: () => void;
  onChangeTheme: (theme: Theme) => void;
  onChangeSoundEnabled?: (enabled: boolean) => void;
  onShowShortcuts: () => void;
}

function SidebarFrame({ collapsed, children }: { collapsed: boolean; children: ReactNode }) {
  useLocale();

  return (
    <aside
      aria-label={t("Primary navigation")}
      className={`w-60 shrink-0 flex-col pb-2 pl-2 ${collapsed ? "hidden" : "hidden min-[1025px]:flex"}`}
    >
      {children}
    </aside>
  );
}

export function AppSidebar({
  model: {
    sidebarCollapsed,
    viewState,
    agentCatalog,
    projects,
    projectCount,
    projectsError,
    projectsLoading,
    selectedProjectNavigationId,
    bookmarkedSessions,
    bookmarksError,
    bookmarksLoading,
    sidebarSessions,
    sidebarSessionLookup,
    bookmarkedSidebarSessionReferences,
    sourceNodes,
    isSearchMode,
    shortcutHelpOpen,
    commandPaletteOpen = false,
    hubEnabled,
    sessionCount,
    pricingAttentionCount,
    pricingError,
    theme,
    soundEnabled,
    singleKeyShortcutsEnabled = true,
  },
  actions: {
    onCollapse,
    onToggleBookmark,
    onSelectFlatSidebarSession,
    onCopySessionAsMarkdown,
    onToggleSidebarSessionBookmark,
    onRenameSession,
    onRenameBookmarkedSession,
    onRetryProjects,
    onRetryBookmarks,
    onOpenSearch,
    onOpenPricing,
    onManageNodes,
    onChangeTheme,
    onChangeSoundEnabled,
    onShowShortcuts,
  },
}: {
  model: AppSidebarViewModel;
  actions: AppSidebarActions;
}) {
  useLocale();
  const hoverRef = useFluidHover<HTMLUListElement>();

  const activeSessionReference =
    viewState.mode === "session"
      ? getSessionReferenceKey({
          agentName: viewState.activeAgentKey,
          sessionId: viewState.activeSessionId,
          sourceNodeId: viewState.sourceNodeId,
        })
      : null;
  const isOverviewSelected = viewState.mode === "root";
  const isProjectsSelected = viewState.mode === "projects";
  const multipleSources = useMemo(() => {
    const firstSession = sidebarSessions[0];
    if (!firstSession) return false;
    const firstSource = firstSession.reference.sourceNodeId ?? "local";
    for (let index = 1; index < sidebarSessions.length; index += 1) {
      const session = sidebarSessions[index];
      if (session && (session.reference.sourceNodeId ?? "local") !== firstSource) {
        return true;
      }
    }
    return false;
  }, [sidebarSessions]);
  const sessionSourceLabel = useMemo(
    () =>
      multipleSources
        ? (session: SessionHead) =>
            sourceName(session.reference.sourceNodeId ?? "local", sourceNodes)
        : undefined,
    [multipleSources, sourceNodes],
  );
  const projectDisplayNames = useMemo(() => buildProjectDisplayNameMap(projects), [projects]);
  const { selection, selectSession } = useSidebarKeyboardNavigation({
    viewState,
    sessions: sidebarSessions,
    sessionLookup: sidebarSessionLookup,
    isSearchMode,
    shortcutHelpOpen: shortcutHelpOpen || commandPaletteOpen,
    singleKeyShortcutsEnabled,
    onOpenSession: onSelectFlatSidebarSession,
  });
  const handleSelectSession = useCallback(
    (session: SessionHead) => {
      selectSession(session);
      onSelectFlatSidebarSession(session);
    },
    [onSelectFlatSidebarSession, selectSession],
  );

  return (
    <SidebarFrame collapsed={sidebarCollapsed}>
      <div className="flex h-11 shrink-0 items-center justify-between gap-2 pr-3 pl-3">
        <div className="inline-flex min-w-0 items-center gap-2">
          <Link
            to="/"
            aria-label={t("CodeSesh overview")}
            className="inline-flex min-w-0 items-center gap-2 rounded-sm text-[15px] font-bold text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <img src="/logo.svg?v=3" alt="" className="size-[22px] rounded-sm" />
            <span className="console-display">CodeSesh</span>
          </Link>
          <small className="console-mono text-[10px] font-medium text-[var(--console-muted)]">
            v{__APP_VERSION__}
          </small>
        </div>
        <button
          type="button"
          aria-expanded="true"
          aria-label={t("Collapse sidebar")}
          title={t("Collapse sidebar")}
          onClick={onCollapse}
          className="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <PanelLeftClose className="size-4" />
        </button>
      </div>
      <button
        type="button"
        onClick={onOpenSearch}
        className="mr-2 mb-1 flex h-[34px] shrink-0 items-center gap-2 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)]/60 pr-2 pl-2.5 text-xs text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        <Search aria-hidden="true" className="size-3.5" />
        <span className="flex-1 text-left">{t("Search Sessions")}</span>
        <Kbd>⌘K</Kbd>
      </button>

      <ScrollArea className="min-h-0 flex-1" viewportClassName="space-y-1.5 overflow-y-auto pr-3.5">
        <nav aria-label={t("Navigation")} className="flex flex-col gap-0.5">
          <Link
            to="/"
            aria-current={isOverviewSelected ? "page" : undefined}
            className={navItemClass(isOverviewSelected)}
          >
            <LayoutDashboard
              aria-hidden="true"
              className="size-[18px] shrink-0 text-[var(--console-text-secondary)]"
            />
            <span className="min-w-0 flex-1 truncate">{t("Dashboard")}</span>
          </Link>
          <Link
            to="/projects"
            aria-current={isProjectsSelected ? "page" : undefined}
            className={navItemClass(isProjectsSelected)}
          >
            <Folder
              aria-hidden="true"
              className="size-[18px] shrink-0 text-[var(--console-text-secondary)]"
            />
            <span className="min-w-0 flex-1 truncate">{t("All projects")}</span>
            <NavCount value={projectCount} />
          </Link>
        </nav>

        <section aria-labelledby="sidebar-recent-projects">
          <NavLabel>
            <h3 id="sidebar-recent-projects" className="font-normal">
              {t("Recent projects")}
            </h3>
            <span className="console-mono">{t("Sessions")}</span>
          </NavLabel>
          <ul ref={hoverRef} data-fluid-hover="y" className="flex flex-col gap-0.5">
            <ProjectNavList
              projects={projects}
              selectedProjectNavigationId={selectedProjectNavigationId}
            />
            {projectsError ? (
              <li>
                <ResourceLoadFailure
                  title={t("Couldn't load projects.")}
                  message={projectsError}
                  onRetry={onRetryProjects}
                  className="px-3 py-2"
                />
              </li>
            ) : projects.length === 0 && projectsLoading ? (
              Array.from({ length: 5 }, (_, index) => (
                <li key={index} aria-hidden="true" className="flex h-8 items-center gap-2.5 px-2">
                  <span className="skeleton-shimmer size-4 shrink-0 rounded-sm" />
                  <span className="skeleton-shimmer h-3 flex-1 rounded-sm" />
                  <span className="skeleton-shimmer h-4 w-6 shrink-0 rounded-full" />
                </li>
              ))
            ) : projects.length === 0 && !projectsLoading ? (
              <li>
                <ScanAwareEmptyState
                  scanning={t("Scanning projects...")}
                  empty={t("No projects found")}
                />
              </li>
            ) : null}
          </ul>
        </section>

        <section aria-labelledby="sidebar-bookmarks">
          <NavLabel>
            <h3 id="sidebar-bookmarks" className="font-normal">
              {t("Bookmarks")}
            </h3>
            {bookmarkedSessions.length > 0 ? (
              <BookmarkCount value={bookmarkedSessions.length} />
            ) : null}
          </NavLabel>
          {bookmarksError ? (
            <ResourceLoadFailure
              title={t("Couldn't load bookmarks.")}
              message={bookmarksError}
              onRetry={onRetryBookmarks}
              className="mb-2 px-3 py-2"
            />
          ) : null}
          {bookmarkedSessions.length === 0 && bookmarksLoading ? (
            <span className="block px-3 py-1.5 text-xs text-[var(--console-muted)]">
              {t("Loading bookmarks...")}
            </span>
          ) : bookmarkedSessions.length === 0 && !bookmarksError ? (
            <EmptyState
              variant="mini"
              icon={<Bookmark aria-hidden="true" className="size-3.5" />}
              title={t("No bookmarks yet")}
              className="mx-2 my-1"
            />
          ) : (
            <OverflowTooltipGroup>
              <ul className="flex flex-col gap-0.5">
                {bookmarkedSessions.map((bookmark) => {
                  const { reference } = bookmark;
                  const isActive =
                    viewState.mode === "session" &&
                    viewState.activeAgentKey === reference.agentName &&
                    viewState.activeSessionId === reference.sessionId &&
                    (viewState.sourceNodeId ?? "local") === (reference.sourceNodeId ?? "local");
                  const agent = findAgent(agentCatalog, reference.agentName);
                  const available = bookmark.availability === "available";
                  const unavailableTitle = available ? undefined : bookmark.display_title;
                  const availabilityLabel =
                    bookmark.availability === "agent-unavailable"
                      ? t("Agent unavailable")
                      : t("Session unavailable");
                  const title = available
                    ? getSessionDisplayTitle(bookmark.session)
                    : (unavailableTitle ?? reference.sessionId);
                  const unavailableDetail = unavailableTitle
                    ? `${agent?.displayName ?? reference.agentName} · ${reference.sessionId} · ${availabilityLabel}`
                    : `${agent?.displayName ?? reference.agentName} · ${availabilityLabel}`;
                  const detailText = available
                    ? (agent?.displayName ?? reference.agentName)
                    : unavailableDetail;
                  const label = (
                    <>
                      {agent?.icon ? (
                        <AgentIcon
                          icon={agent.icon}
                          iconColored={agent.iconColored}
                          alt=""
                          className="size-4 shrink-0 object-contain"
                        />
                      ) : (
                        <span aria-hidden="true" className="size-4 shrink-0" />
                      )}
                      <span className="flex min-w-0 flex-1 flex-col">
                        <OverflowTooltip text={title} className="block w-full">
                          <span className="block truncate text-xs">{title}</span>
                        </OverflowTooltip>
                        <OverflowTooltip
                          text={detailText}
                          bindFocusOwner={false}
                          className="block w-full"
                        >
                          <span className="block truncate text-[10px] leading-tight text-[var(--console-muted)]">
                            {detailText}
                          </span>
                        </OverflowTooltip>
                      </span>
                    </>
                  );
                  return (
                    <li key={getSessionBookmarkKey(reference)}>
                      <div
                        data-active={isActive ? "true" : undefined}
                        className={cn(
                          "flex min-h-10 items-center gap-1 rounded-lg pr-1 pl-2 motion-hover",
                          isActive
                            ? "bg-[var(--console-sidebar-accent)] font-medium text-[var(--console-text)]"
                            : "text-[var(--console-text)] hover:bg-[var(--console-sidebar-accent)]/60",
                          available ? undefined : "text-[var(--console-muted)]",
                        )}
                      >
                        {available ? (
                          <Link
                            to={getSessionRoutePath(bookmark.session)}
                            aria-current={isActive ? "page" : undefined}
                            className="flex min-w-0 flex-1 items-center gap-2.5 rounded-sm py-1.5 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                          >
                            {label}
                          </Link>
                        ) : (
                          <div
                            className="flex min-w-0 flex-1 items-center gap-2.5 py-1.5"
                            aria-disabled="true"
                          >
                            {label}
                          </div>
                        )}
                        <SessionActionsMenu
                          bookmarked
                          onCopyAsMarkdown={
                            available ? () => onCopySessionAsMarkdown(bookmark.session) : undefined
                          }
                          onRename={() => onRenameBookmarkedSession(bookmark)}
                          onToggleBookmark={() => onToggleBookmark(bookmark)}
                        />
                      </div>
                    </li>
                  );
                })}
              </ul>
            </OverflowTooltipGroup>
          )}
        </section>

        {/* Show sessions for the active project or agent route. */}
        {selectedProjectNavigationId || viewState.mode === "agent" ? (
          <section aria-labelledby="sidebar-sessions">
            <NavLabel>
              <h3 id="sidebar-sessions" className="font-normal">
                {t("Sessions")}
              </h3>
              {sidebarSessions.length > 0 && singleKeyShortcutsEnabled ? (
                <span
                  className="inline-flex items-center gap-1"
                  title={t("Navigate j k · Open Enter")}
                >
                  <Kbd>J</Kbd>
                  <Kbd>K</Kbd>
                </span>
              ) : null}
            </NavLabel>
            {sidebarSessions.length === 0 ? (
              <ScanAwareEmptyState
                scanning={t("Scanning sessions...")}
                empty={t("No sessions yet")}
              />
            ) : (
              <RenderProfiler id="SessionTreeSidebar" detail={{ sessions: sidebarSessions.length }}>
                <Suspense
                  fallback={
                    <div aria-hidden="true" className="h-56 space-y-1.5 px-2 py-1">
                      {Array.from({ length: 6 }, (_, index) => (
                        <div key={index} className="skeleton-shimmer h-7 w-full rounded-md" />
                      ))}
                    </div>
                  }
                >
                  <SessionTreeSidebar
                    sessions={sidebarSessions}
                    activeSessionReference={activeSessionReference}
                    selection={selection}
                    onSelectSession={handleSelectSession}
                    bookmarkedSessionReferences={bookmarkedSidebarSessionReferences}
                    onCopySessionAsMarkdown={onCopySessionAsMarkdown}
                    onToggleBookmark={onToggleSidebarSessionBookmark}
                    onRenameSession={onRenameSession}
                    groupByProject={viewState.mode === "agent"}
                    projectDisplayNames={projectDisplayNames}
                    sourceLabel={sessionSourceLabel}
                  />
                </Suspense>
              </RenderProfiler>
            )}
          </section>
        ) : null}
      </ScrollArea>
      <SidebarFooter
        hubEnabled={hubEnabled}
        sessionCount={sessionCount}
        pricingAttentionCount={pricingAttentionCount}
        pricingError={pricingError}
        onOpenPricing={onOpenPricing}
        onManageNodes={onManageNodes}
        theme={theme}
        onChangeTheme={onChangeTheme}
        soundEnabled={soundEnabled}
        onChangeSoundEnabled={onChangeSoundEnabled}
        singleKeyShortcutsEnabled={singleKeyShortcutsEnabled}
        onShowShortcuts={onShowShortcuts}
      />
    </SidebarFrame>
  );
}
