import {
  For,
  Loading,
  Match,
  Repeat,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  lazy,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import type { BookmarkView, ApiProjectGroup, SessionHead, SourceNode } from "@codesesh/contract";
import { useFluidHover } from "../../hooks/useFluidHover";
import { useScanStatus } from "../../hooks/useScanStatus";
import { useSidebarKeyboardNavigation } from "../../hooks/useSidebarKeyboardNavigation";
import type { Theme } from "../../hooks/useUiPreferences";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import {
  buildProjectDisplayNameMap,
  getProjectGroupIdentity,
  getProjectIdentityKey,
  getProjectPath,
} from "../../lib/projects";
import { Link } from "../../lib/router-link";
import {
  getSessionReferenceKey,
  getSessionRoutePath,
  type SidebarSessionLookup,
} from "../../lib/session-indexes";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { cn } from "../../lib/utils";
import type { ViewState } from "../../lib/view-state";
import { AgentIcon } from "../AgentIcon";
import { sourceName } from "../nodes/SourceBadge";
import { RenderProfiler } from "../RenderProfiler";
import { ResourceLoadFailure } from "../ResourceLoadFailure";
import { SessionActionsMenu } from "../SessionActionsMenu";
import { EmptyState } from "../ui/empty-state";
import { Bookmark, Folder, LayoutDashboard, PanelLeftClose, Search } from "../ui/icons";
import { Kbd } from "../ui/kbd";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { ScrollArea } from "../ui/scroll-area";
import { SidebarFooter } from "./SidebarFooter";

declare const __APP_VERSION__: string;

const SessionTreeSidebar = lazy(() => import("../SessionTreeSidebar"), {
  export: "SessionTreeSidebar",
});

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

function NavCount(props: { value: number }): JSX.Element {
  return (
    <span class="console-mono ml-auto inline-flex h-[18px] min-w-[18px] shrink-0 items-center justify-center rounded-full bg-[var(--console-sidebar-accent)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)]">
      {props.value}
    </span>
  );
}

function BookmarkCount(props: { value: number }): JSX.Element {
  const [popSeq, setPopSeq] = createSignal(0);

  createEffect(
    () => props.value,
    (value, prev) => {
      if (prev !== undefined && value > prev) {
        setPopSeq((seq) => seq + 1);
      }
    },
  );

  createEffect(
    () => popSeq(),
    (seq) => {
      if (seq === 0) return;
      const timer = window.setTimeout(() => setPopSeq(0), 460);
      return () => window.clearTimeout(timer);
    },
  );

  return (
    <Show
      when={popSeq() > 0 ? popSeq() : false}
      keyed
      fallback={<span class="console-mono">{props.value}</span>}
    >
      <span class="console-mono nt-pop-count">{props.value}</span>
    </Show>
  );
}

function NavLabel(props: { children: JSX.Element }): JSX.Element {
  return (
    <div class="flex items-center justify-between gap-2 px-3 pt-2.5 pb-1 text-[11px] text-[var(--console-muted)]">
      {props.children}
    </div>
  );
}

function ScanAwareEmptyState(props: { scanning: string; empty: string }): JSX.Element {
  const scanStatus = useScanStatus();
  return (
    <span class="block px-3 py-1.5 text-xs text-[var(--console-muted)]">
      {scanStatus()?.active ? props.scanning : props.empty}
    </span>
  );
}

function ProjectNavList(props: {
  projects: ApiProjectGroup[];
  selectedProjectNavigationId: string | null;
}): JSX.Element {
  const visibleProjects = createMemo(() => {
    const list = props.projects.slice(0, SIDEBAR_PROJECT_LIMIT);
    const selectedId = props.selectedProjectNavigationId;
    const selectedProject = selectedId
      ? props.projects.find((project) => {
          const identity = getProjectGroupIdentity(project);
          return getProjectIdentityKey(identity) === selectedId;
        })
      : undefined;
    if (selectedProject && !list.includes(selectedProject)) {
      list.push(selectedProject);
    }
    return list;
  });

  return (
    <OverflowTooltipGroup>
      <For each={visibleProjects()}>
        {(project) => {
          const projectIdentity = getProjectGroupIdentity(project);
          const identityKey = getProjectIdentityKey(projectIdentity);
          const isSelected = () => props.selectedProjectNavigationId === identityKey;
          return (
            <li>
              <Link
                data-fluid-item=""
                to={getProjectPath(projectIdentity)}
                data-active={isSelected() ? "true" : undefined}
                aria-current={isSelected() ? "page" : undefined}
                class={cn("min-w-0", navItemClass(isSelected(), "sm"))}
              >
                <Folder
                  aria-hidden="true"
                  class="size-[18px] shrink-0 text-[var(--console-text-secondary)]"
                />
                <OverflowTooltip text={project.displayName} class="min-w-0 flex-1">
                  <span class="console-mono min-w-0 flex-1 truncate">{project.displayName}</span>
                </OverflowTooltip>
                <NavCount value={project.sessionCount} />
              </Link>
            </li>
          );
        }}
      </For>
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

function SidebarFrame(props: { collapsed: boolean; children: JSX.Element }): JSX.Element {
  return (
    <aside
      aria-label={t("Primary navigation")}
      class={`w-60 shrink-0 flex-col pb-2 pl-2 ${props.collapsed ? "hidden" : "hidden min-[1025px]:flex"}`}
    >
      {props.children}
    </aside>
  );
}

export function AppSidebar(props: {
  model: AppSidebarViewModel;
  actions: AppSidebarActions;
}): JSX.Element {
  const hoverRef = useFluidHover<HTMLUListElement>();

  const singleKeyShortcutsEnabled = () => props.model.singleKeyShortcutsEnabled ?? true;
  const activeSessionReference = createMemo(() => {
    const viewState = props.model.viewState;
    return viewState.mode === "session"
      ? getSessionReferenceKey({
          agentName: viewState.activeAgentKey,
          sessionId: viewState.activeSessionId,
          sourceNodeId: viewState.sourceNodeId,
        })
      : null;
  });
  const isOverviewSelected = () => props.model.viewState.mode === "root";
  const isProjectsSelected = () => props.model.viewState.mode === "projects";
  const multipleSources = createMemo(() => {
    const sessions = props.model.sidebarSessions;
    const firstSession = sessions[0];
    if (!firstSession) return false;
    const firstSource = firstSession.reference.sourceNodeId ?? "local";
    for (let index = 1; index < sessions.length; index += 1) {
      const session = sessions[index];
      if (session && (session.reference.sourceNodeId ?? "local") !== firstSource) {
        return true;
      }
    }
    return false;
  });
  const sourceNodes = createMemo(() => props.model.sourceNodes);
  const projects = createMemo(() => props.model.projects);
  const sessionSourceLabel = createMemo(() => {
    if (!multipleSources()) return undefined;
    const nodes = sourceNodes();
    return (session: SessionHead) => sourceName(session.reference.sourceNodeId ?? "local", nodes);
  });
  const projectDisplayNames = createMemo(() => buildProjectDisplayNameMap(projects()), {
    equals: (prev, next) => {
      if (prev === next) return true;
      if (prev.size !== next.size) return false;
      for (const [key, value] of prev) {
        if (next.get(key) !== value) return false;
      }
      return true;
    },
  });
  const keyboardNav = useSidebarKeyboardNavigation({
    get viewState() {
      return props.model.viewState;
    },
    get sessions() {
      return props.model.sidebarSessions;
    },
    get sessionLookup() {
      return props.model.sidebarSessionLookup;
    },
    get isSearchMode() {
      return props.model.isSearchMode;
    },
    get shortcutHelpOpen() {
      return props.model.shortcutHelpOpen || Boolean(props.model.commandPaletteOpen);
    },
    get singleKeyShortcutsEnabled() {
      return singleKeyShortcutsEnabled();
    },
    onOpenSession: (session) => props.actions.onSelectFlatSidebarSession(session),
  });
  const handleSelectSession = (session: SessionHead) => {
    keyboardNav.selectSession(session);
    props.actions.onSelectFlatSidebarSession(session);
  };

  return (
    <SidebarFrame collapsed={props.model.sidebarCollapsed}>
      <div class="flex h-11 shrink-0 items-center justify-between gap-2 pr-3 pl-3">
        <div class="inline-flex min-w-0 items-center gap-2">
          <Link
            to="/"
            aria-label={t("CodeSesh overview")}
            class="inline-flex min-w-0 items-center gap-2 rounded-sm text-[15px] font-bold text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <img src="/logo.svg?v=3" alt="" class="size-[22px] rounded-sm" />
            <span class="console-display">CodeSesh</span>
          </Link>
          <small class="console-mono text-[10px] font-medium text-[var(--console-muted)]">
            v{__APP_VERSION__}
          </small>
        </div>
        <button
          type="button"
          aria-expanded="true"
          aria-label={t("Collapse sidebar")}
          title={t("Collapse sidebar")}
          onClick={() => props.actions.onCollapse()}
          class="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <PanelLeftClose class="size-4" />
        </button>
      </div>
      <button
        type="button"
        onClick={() => props.actions.onOpenSearch()}
        class="mr-2 mb-1 flex h-[34px] shrink-0 items-center gap-2 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)]/60 pr-2 pl-2.5 text-xs text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        <Search aria-hidden="true" class="size-3.5" />
        <span class="flex-1 text-left">{t("Search Sessions")}</span>
        <Kbd>⌘K</Kbd>
      </button>

      <ScrollArea class="min-h-0 flex-1" viewportClassName="space-y-1.5 overflow-y-auto pr-3.5">
        <nav aria-label={t("Navigation")} class="flex flex-col gap-0.5">
          <Link
            to="/"
            aria-current={isOverviewSelected() ? "page" : undefined}
            class={navItemClass(isOverviewSelected())}
          >
            <LayoutDashboard
              aria-hidden="true"
              class="size-[18px] shrink-0 text-[var(--console-text-secondary)]"
            />
            <span class="min-w-0 flex-1 truncate">{t("Dashboard")}</span>
          </Link>
          <Link
            to="/projects"
            aria-current={isProjectsSelected() ? "page" : undefined}
            class={navItemClass(isProjectsSelected())}
          >
            <Folder
              aria-hidden="true"
              class="size-[18px] shrink-0 text-[var(--console-text-secondary)]"
            />
            <span class="min-w-0 flex-1 truncate">{t("All projects")}</span>
            <NavCount value={props.model.projectCount} />
          </Link>
        </nav>

        <section aria-labelledby="sidebar-recent-projects">
          <NavLabel>
            <h3 id="sidebar-recent-projects" class="font-normal">
              {t("Recent projects")}
            </h3>
            <span class="console-mono">{t("Sessions")}</span>
          </NavLabel>
          <ul ref={hoverRef} data-fluid-hover="y" class="flex flex-col gap-0.5">
            <ProjectNavList
              projects={props.model.projects}
              selectedProjectNavigationId={props.model.selectedProjectNavigationId}
            />
            <Switch>
              <Match when={props.model.projectsError}>
                {(projectsError) => (
                  <li>
                    <ResourceLoadFailure
                      title={t("Couldn't load projects.")}
                      message={projectsError()}
                      onRetry={props.actions.onRetryProjects}
                      class="px-3 py-2"
                    />
                  </li>
                )}
              </Match>
              <Match when={props.model.projects.length === 0 && props.model.projectsLoading}>
                <Repeat count={5}>
                  {() => (
                    <li aria-hidden="true" class="flex h-8 items-center gap-2.5 px-2">
                      <span class="skeleton-shimmer size-4 shrink-0 rounded-sm" />
                      <span class="skeleton-shimmer h-3 flex-1 rounded-sm" />
                      <span class="skeleton-shimmer h-4 w-6 shrink-0 rounded-full" />
                    </li>
                  )}
                </Repeat>
              </Match>
              <Match when={props.model.projects.length === 0 && !props.model.projectsLoading}>
                <li>
                  <ScanAwareEmptyState
                    scanning={t("Scanning projects...")}
                    empty={t("No projects found")}
                  />
                </li>
              </Match>
            </Switch>
          </ul>
        </section>

        <section aria-labelledby="sidebar-bookmarks">
          <NavLabel>
            <h3 id="sidebar-bookmarks" class="font-normal">
              {t("Bookmarks")}
            </h3>
            <Show when={props.model.bookmarkedSessions.length > 0}>
              <BookmarkCount value={props.model.bookmarkedSessions.length} />
            </Show>
          </NavLabel>
          <Show when={props.model.bookmarksError}>
            {(bookmarksError) => (
              <ResourceLoadFailure
                title={t("Couldn't load bookmarks.")}
                message={bookmarksError()}
                onRetry={props.actions.onRetryBookmarks}
                class="mb-2 px-3 py-2"
              />
            )}
          </Show>
          <Switch
            fallback={
              <OverflowTooltipGroup>
                <ul class="flex flex-col gap-0.5">
                  <For each={props.model.bookmarkedSessions}>
                    {(bookmark) => {
                      const { reference } = bookmark;
                      const isActive = () => {
                        const viewState = props.model.viewState;
                        return (
                          viewState.mode === "session" &&
                          viewState.activeAgentKey === reference.agentName &&
                          viewState.activeSessionId === reference.sessionId &&
                          (viewState.sourceNodeId ?? "local") ===
                            (reference.sourceNodeId ?? "local")
                        );
                      };
                      const agent = createMemo(() =>
                        findAgent(props.model.agentCatalog, reference.agentName),
                      );
                      const available = bookmark.availability === "available";
                      const unavailableTitle = available ? undefined : bookmark.display_title;
                      const availabilityLabel = () =>
                        bookmark.availability === "agent-unavailable"
                          ? t("Agent unavailable")
                          : t("Session unavailable");
                      const title = () =>
                        available
                          ? getSessionDisplayTitle(bookmark.session)
                          : (unavailableTitle ?? reference.sessionId);
                      const detailText = () => {
                        const agentName = agent()?.displayName ?? reference.agentName;
                        if (available) return agentName;
                        return unavailableTitle
                          ? `${agentName} · ${reference.sessionId} · ${availabilityLabel()}`
                          : `${agentName} · ${availabilityLabel()}`;
                      };
                      const renderLabel = () => (
                        <>
                          <Show
                            when={agent()?.icon}
                            fallback={<span aria-hidden="true" class="size-4 shrink-0" />}
                          >
                            {(icon) => (
                              <AgentIcon
                                icon={icon()}
                                iconColored={agent()?.iconColored}
                                alt=""
                                class="size-4 shrink-0 object-contain"
                              />
                            )}
                          </Show>
                          <span class="flex min-w-0 flex-1 flex-col">
                            <OverflowTooltip text={title()} class="block w-full">
                              <span class="block truncate text-xs">{title()}</span>
                            </OverflowTooltip>
                            <OverflowTooltip
                              text={detailText()}
                              bindFocusOwner={false}
                              class="block w-full"
                            >
                              <span class="block truncate text-[10px] leading-tight text-[var(--console-muted)]">
                                {detailText()}
                              </span>
                            </OverflowTooltip>
                          </span>
                        </>
                      );
                      return (
                        <li>
                          <div
                            data-active={isActive() ? "true" : undefined}
                            class={cn(
                              "flex min-h-10 items-center gap-1 rounded-lg pr-1 pl-2 motion-hover",
                              isActive()
                                ? "bg-[var(--console-sidebar-accent)] font-medium text-[var(--console-text)]"
                                : "text-[var(--console-text)] hover:bg-[var(--console-sidebar-accent)]/60",
                              available ? undefined : "text-[var(--console-muted)]",
                            )}
                          >
                            {available ? (
                              <Link
                                to={getSessionRoutePath(bookmark.session)}
                                aria-current={isActive() ? "page" : undefined}
                                class="flex min-w-0 flex-1 items-center gap-2.5 rounded-sm py-1.5 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                              >
                                {renderLabel()}
                              </Link>
                            ) : (
                              <div
                                class="flex min-w-0 flex-1 items-center gap-2.5 py-1.5"
                                aria-disabled="true"
                              >
                                {renderLabel()}
                              </div>
                            )}
                            <SessionActionsMenu
                              bookmarked
                              onCopyAsMarkdown={
                                available
                                  ? () => props.actions.onCopySessionAsMarkdown(bookmark.session)
                                  : undefined
                              }
                              onRename={() => props.actions.onRenameBookmarkedSession(bookmark)}
                              onToggleBookmark={() => props.actions.onToggleBookmark(bookmark)}
                            />
                          </div>
                        </li>
                      );
                    }}
                  </For>
                </ul>
              </OverflowTooltipGroup>
            }
          >
            <Match
              when={props.model.bookmarkedSessions.length === 0 && props.model.bookmarksLoading}
            >
              <span class="block px-3 py-1.5 text-xs text-[var(--console-muted)]">
                {t("Loading bookmarks...")}
              </span>
            </Match>
            <Match
              when={props.model.bookmarkedSessions.length === 0 && !props.model.bookmarksError}
            >
              <EmptyState
                variant="mini"
                icon={<Bookmark aria-hidden="true" class="size-3.5" />}
                title={t("No bookmarks yet")}
                class="mx-2 my-1"
              />
            </Match>
          </Switch>
        </section>

        {/* Show sessions for the active project or agent route. */}
        <Show
          when={props.model.selectedProjectNavigationId || props.model.viewState.mode === "agent"}
        >
          <section aria-labelledby="sidebar-sessions">
            <NavLabel>
              <h3 id="sidebar-sessions" class="font-normal">
                {t("Sessions")}
              </h3>
              <Show when={props.model.sidebarSessions.length > 0 && singleKeyShortcutsEnabled()}>
                <span class="inline-flex items-center gap-1" title={t("Navigate j k · Open Enter")}>
                  <Kbd>J</Kbd>
                  <Kbd>K</Kbd>
                </span>
              </Show>
            </NavLabel>
            <Show
              when={props.model.sidebarSessions.length > 0}
              fallback={
                <ScanAwareEmptyState
                  scanning={t("Scanning sessions...")}
                  empty={t("No sessions yet")}
                />
              }
            >
              <RenderProfiler
                id="SessionTreeSidebar"
                detail={{ sessions: props.model.sidebarSessions.length }}
              >
                <Loading
                  fallback={
                    <div aria-hidden="true" class="h-56 space-y-1.5 px-2 py-1">
                      <Repeat count={6}>
                        {() => <div class="skeleton-shimmer h-7 w-full rounded-md" />}
                      </Repeat>
                    </div>
                  }
                >
                  <SessionTreeSidebar
                    sessions={props.model.sidebarSessions}
                    activeSessionReference={activeSessionReference()}
                    selection={keyboardNav.selection}
                    onSelectSession={handleSelectSession}
                    bookmarkedSessionReferences={props.model.bookmarkedSidebarSessionReferences}
                    onCopySessionAsMarkdown={props.actions.onCopySessionAsMarkdown}
                    onToggleBookmark={props.actions.onToggleSidebarSessionBookmark}
                    onRenameSession={props.actions.onRenameSession}
                    groupByProject={props.model.viewState.mode === "agent"}
                    projectDisplayNames={projectDisplayNames()}
                    sourceLabel={sessionSourceLabel()}
                  />
                </Loading>
              </RenderProfiler>
            </Show>
          </section>
        </Show>
      </ScrollArea>
      <SidebarFooter
        hubEnabled={props.model.hubEnabled}
        sessionCount={props.model.sessionCount}
        pricingAttentionCount={props.model.pricingAttentionCount}
        pricingError={props.model.pricingError}
        onOpenPricing={props.actions.onOpenPricing}
        onManageNodes={props.actions.onManageNodes}
        theme={props.model.theme}
        onChangeTheme={props.actions.onChangeTheme}
        soundEnabled={props.model.soundEnabled}
        onChangeSoundEnabled={props.actions.onChangeSoundEnabled}
        singleKeyShortcutsEnabled={singleKeyShortcutsEnabled()}
        onShowShortcuts={props.actions.onShowShortcuts}
      />
    </SidebarFrame>
  );
}
