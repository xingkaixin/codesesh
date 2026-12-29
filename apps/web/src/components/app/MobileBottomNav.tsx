import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useLocation } from "@solidjs/router";
import type { ApiProjectGroup, BookmarkView, SessionHead } from "@codesesh/contract";
import { useMobileDockFold } from "../../hooks/useMobileDockFold";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { getSessionBookmarkKey } from "../../lib/bookmarks";
import { getProjectGroupIdentity, getProjectIdentityKey, getProjectPath } from "../../lib/projects";
import { Link } from "../../lib/router-link";
import { getSessionRoutePath } from "../../lib/session-indexes";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { cn } from "../../lib/utils";
import type { ViewState } from "../../lib/view-state";
import { AgentIcon } from "../AgentIcon";
import { ResourceLoadFailure } from "../ResourceLoadFailure";
import { SessionActionsMenu } from "../SessionActionsMenu";
import {
  Bookmark,
  Check,
  ChevronDown,
  ChevronUp,
  Folder,
  LayoutDashboard,
  Search,
} from "../ui/icons";
import { ScrollArea } from "../ui/scroll-area";
import { MobileDockTray } from "./MobileDockTray";
import type { SessionDockOverride } from "./MobileSessionDockContext";

const MOBILE_PROJECT_LIMIT = 8;

type OpenTray = "projects" | "bookmarks" | "quick-nav" | null;

function scrollPageToTop() {
  const reduced =
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  window.scrollTo({ top: 0, behavior: reduced ? "auto" : "smooth" });
}

export interface MobileBottomNavModel {
  viewState: ViewState;
  isSearchMode: boolean;
  projects: ApiProjectGroup[];
  projectCount: number;
  projectsLoading: boolean;
  projectsError: string | null;
  selectedProjectNavigationId: string | null;
  bookmarkedSessions: BookmarkView[];
  bookmarksLoading: boolean;
  bookmarksError: string | null;
  agentCatalog: AgentCatalog;
}

export interface MobileBottomNavActions {
  onOpenSearch: () => void;
  onCloseSearch: () => void;
  onRetryProjects: () => void;
  onRetryBookmarks: () => void;
  onToggleBookmark: (bookmark: BookmarkView) => void;
  onCopySessionAsMarkdown: (session: SessionHead) => void;
  onRenameBookmarkedSession: (bookmark: BookmarkView) => void;
}

export function MobileBottomNav(props: {
  model: MobileBottomNavModel;
  actions: MobileBottomNavActions;
  sessionDock?: SessionDockOverride | null;
  quickNavOpen?: boolean;
  onCloseQuickNav?: () => void;
}): JSX.Element {
  const location = useLocation();
  const routeKey = createMemo(() => `${location.pathname}?${location.search}`);
  const useSessionBar = createMemo(() => Boolean(props.sessionDock) && !props.model.isSearchMode);
  const trayScopeKey = createMemo(() => `${routeKey()}:${props.model.isSearchMode ? "1" : "0"}`);
  const quickNavOpen = () => props.quickNavOpen ?? false;

  const [openTray, setOpenTray] = createSignal<OpenTray>(() => {
    trayScopeKey();
    quickNavOpen();
    return null;
  });

  let navEl: HTMLElement | undefined;
  const projectsTriggerRef: { current: HTMLButtonElement | null } = { current: null };
  const bookmarksTriggerRef: { current: HTMLButtonElement | null } = { current: null };

  const isKeyboardOrInputFocused = () => {
    const active = document.activeElement;
    if (!navEl || !(active instanceof HTMLElement) || !navEl.contains(active)) return false;
    return active.matches(":focus-visible, input, textarea, select");
  };

  const activeProject = createMemo(() => {
    const selectedId = props.model.selectedProjectNavigationId;
    if (!selectedId) return undefined;
    return props.model.projects.find((project) => {
      const identity = getProjectGroupIdentity(project);
      return getProjectIdentityKey(identity) === selectedId;
    });
  });

  const visibleProjects = createMemo(() => {
    const list = props.model.projects.slice(0, MOBILE_PROJECT_LIMIT);
    const active = activeProject();
    if (active && !list.includes(active)) {
      list.push(active);
    }
    return list;
  });

  const effectiveTray = createMemo<OpenTray>(() =>
    useSessionBar()
      ? quickNavOpen()
        ? openTray() === "bookmarks"
          ? "bookmarks"
          : "quick-nav"
        : null
      : openTray(),
  );
  const anyTrayOpen = createMemo(() =>
    useSessionBar() ? Boolean(props.sessionDock?.trayOpen) || quickNavOpen() : openTray() !== null,
  );
  const foldDisabled = createMemo(
    () => anyTrayOpen() || Boolean(useSessionBar() && props.sessionDock?.disableFold),
  );
  const dockFold = useMobileDockFold(foldDisabled, routeKey, isKeyboardOrInputFocused);

  const isDashboardActive = createMemo(
    () => !props.model.isSearchMode && props.model.viewState.mode === "root",
  );
  const isAllProjectsActive = createMemo(
    () => !props.model.isSearchMode && props.model.viewState.mode === "projects",
  );
  const isProjectViewActive = createMemo(
    () =>
      !props.model.isSearchMode &&
      (props.model.viewState.mode === "projects" || Boolean(activeProject())),
  );

  const projectTabLabel = createMemo(() => {
    const active = activeProject();
    if (active) return active.displayName;
    return isAllProjectsActive() ? t("All projects") : t("Projects");
  });

  const foldedLabel = createMemo(() => {
    if (useSessionBar() && props.sessionDock) return props.sessionDock.foldedLabel;
    if (props.model.isSearchMode) return t("Search");
    if (isProjectViewActive()) return projectTabLabel();
    return t("Dashboard");
  });

  return (
    <div class="min-[1025px]:hidden">
      {/* Document-flow scrim instead of fixed inset-0 to prevent iOS 26 Safari bottom-toolbar grey strips. */}
      <Show when={anyTrayOpen()}>
        <div
          aria-hidden="true"
          onClick={() => {
            if (useSessionBar()) {
              props.sessionDock?.onCloseTray();
              props.onCloseQuickNav?.();
            }
            setOpenTray(null);
          }}
          class="absolute inset-0 z-30 bg-[var(--scrim)]"
        />
      </Show>

      <Show when={useSessionBar() ? props.sessionDock : null}>
        {(dock) => <>{dock().tray()}</>}
      </Show>

      <MobileDockTray
        open={effectiveTray() === "projects" || effectiveTray() === "quick-nav"}
        onOpenChange={(nextOpen) => {
          if (!nextOpen) {
            setOpenTray(null);
            props.onCloseQuickNav?.();
          }
        }}
        title={effectiveTray() === "quick-nav" ? t("Navigation") : t("Switch project")}
        finalFocusRef={useSessionBar() ? props.sessionDock?.quickNavTriggerRef : projectsTriggerRef}
      >
        <Show when={effectiveTray() === "quick-nav"}>
          <div class="grid grid-cols-3 gap-1.5 border-b border-[var(--console-border)] bg-[var(--console-surface-muted)]/50 p-2.5">
            <button
              type="button"
              onClick={() => {
                setOpenTray(null);
                props.onCloseQuickNav?.();
                props.actions.onOpenSearch();
              }}
              class="flex h-9 items-center justify-center gap-1.5 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-xs font-medium text-[var(--console-text)] motion-press"
            >
              <Search aria-hidden="true" class="size-3.5 text-[var(--console-muted)]" />
              <span>{t("Search")}</span>
            </button>
            <Link
              to="/"
              onClick={() => {
                setOpenTray(null);
                props.onCloseQuickNav?.();
              }}
              class="flex h-9 items-center justify-center gap-1.5 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-xs font-medium text-[var(--console-text)] motion-press"
            >
              <LayoutDashboard aria-hidden="true" class="size-3.5 text-[var(--console-muted)]" />
              <span>{t("Dashboard")}</span>
            </Link>
            <button
              type="button"
              onClick={() => setOpenTray("bookmarks")}
              class="flex h-9 items-center justify-center gap-1.5 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-xs font-medium text-[var(--console-text)] motion-press"
            >
              <Bookmark aria-hidden="true" class="size-3.5 text-[var(--console-muted)]" />
              <span>{t("Bookmarks")}</span>
              <Show when={props.model.bookmarkedSessions.length > 0}>
                <span class="console-mono text-[10px] text-[var(--brand-ink)]">
                  {props.model.bookmarkedSessions.length}
                </span>
              </Show>
            </button>
          </div>
        </Show>

        <ScrollArea
          capThumb
          class="min-h-0 flex-1"
          viewportClassName="overflow-y-auto overscroll-contain"
        >
          <Link
            to="/projects"
            onClick={() => {
              if (props.model.isSearchMode) props.actions.onCloseSearch();
              setOpenTray(null);
              props.onCloseQuickNav?.();
            }}
            aria-current={isAllProjectsActive() ? "page" : undefined}
            class={cn(
              "flex items-center gap-2.5 border-b border-[var(--console-border)] px-3.5 py-2.5 text-[13px] motion-press",
              isAllProjectsActive()
                ? "bg-[var(--brand-soft)] font-semibold text-[var(--brand-ink)]"
                : "bg-[var(--console-surface-muted)]/60 font-medium text-[var(--console-text)]",
            )}
          >
            <Show
              when={isAllProjectsActive()}
              fallback={<Folder aria-hidden="true" class="size-4 shrink-0" />}
            >
              <Check aria-hidden="true" class="size-4 shrink-0" />
            </Show>
            <span class="min-w-0 flex-1 truncate">{t("All projects")}</span>
            <span class="console-mono inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--console-surface)] px-1.5 text-[10.5px] font-semibold text-[var(--console-muted)]">
              {props.model.projectCount}
            </span>
          </Link>

          <div class="flex items-center justify-between px-3.5 pt-2.5 pb-1 text-[10.5px] font-semibold tracking-wider text-[var(--console-muted)] uppercase">
            <span>{t("Recent projects")}</span>
            <span class="console-mono">{t("Sessions")}</span>
          </div>

          <Switch
            fallback={
              <ul class="divide-y divide-[var(--console-border)]/60 pb-1">
                <For
                  each={visibleProjects()}
                  keyed={(project) => `${project.identityKind}:${project.identityKey}`}
                >
                  {(project) => {
                    const identity = () => getProjectGroupIdentity(project());
                    const isSelected = () =>
                      props.model.selectedProjectNavigationId === getProjectIdentityKey(identity());
                    return (
                      <li>
                        <Link
                          to={getProjectPath(identity())}
                          onClick={() => {
                            if (props.model.isSearchMode) props.actions.onCloseSearch();
                            setOpenTray(null);
                            props.onCloseQuickNav?.();
                          }}
                          aria-current={isSelected() ? "page" : undefined}
                          class={cn(
                            "flex items-center gap-2.5 px-3.5 py-2.5 text-[13px] motion-press",
                            isSelected()
                              ? "bg-[var(--brand-soft)] font-semibold text-[var(--brand-ink)]"
                              : "text-[var(--console-text)]",
                          )}
                        >
                          <Show
                            when={isSelected()}
                            fallback={
                              <Folder
                                aria-hidden="true"
                                class="size-4 shrink-0 text-[var(--console-muted)]"
                              />
                            }
                          >
                            <Check aria-hidden="true" class="size-4 shrink-0" />
                          </Show>
                          <span class="console-mono min-w-0 flex-1 truncate text-[12.5px]">
                            {project().displayName}
                          </span>
                          <span
                            class={cn(
                              "console-mono inline-flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-1.5 text-[10.5px] font-semibold",
                              isSelected()
                                ? "bg-[var(--console-surface)] text-[var(--brand-ink)]"
                                : "bg-[var(--console-surface-muted)] text-[var(--console-muted)]",
                            )}
                          >
                            {project().sessionCount}
                          </span>
                        </Link>
                      </li>
                    );
                  }}
                </For>
              </ul>
            }
          >
            <Match when={props.model.projectsError}>
              {(error) => (
                <ResourceLoadFailure
                  title={t("Couldn't load projects.")}
                  message={error()}
                  onRetry={() => props.actions.onRetryProjects()}
                  class="px-3.5 py-2.5"
                />
              )}
            </Match>
            <Match when={visibleProjects().length === 0 && !props.model.projectsLoading}>
              <p class="px-3.5 py-3 text-xs text-[var(--console-muted)]">
                {t("No projects found")}
              </p>
            </Match>
          </Switch>
        </ScrollArea>
      </MobileDockTray>

      <MobileDockTray
        open={effectiveTray() === "bookmarks"}
        onOpenChange={(nextOpen) => {
          if (!nextOpen) {
            setOpenTray(null);
            props.onCloseQuickNav?.();
          }
        }}
        title={t("Bookmarks")}
        titleBadge={
          <Show when={props.model.bookmarkedSessions.length > 0}>
            <span class="console-mono inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--console-surface-muted)] px-1.5 text-[10.5px] font-semibold text-[var(--console-muted)]">
              {props.model.bookmarkedSessions.length}
            </span>
          </Show>
        }
        finalFocusRef={
          useSessionBar() ? props.sessionDock?.quickNavTriggerRef : bookmarksTriggerRef
        }
        class="max-h-[min(62dvh,460px)]"
      >
        <ScrollArea
          capThumb
          class="min-h-0 flex-1"
          viewportClassName="overflow-y-auto overscroll-contain"
        >
          <Switch
            fallback={
              <ul class="divide-y divide-[var(--console-border)]/60">
                <For
                  each={props.model.bookmarkedSessions}
                  keyed={(bookmark) => getSessionBookmarkKey(bookmark.reference)}
                >
                  {(bookmark) => {
                    const agent = () =>
                      findAgent(props.model.agentCatalog, bookmark().reference.agentName);
                    const availableSession = () => {
                      const current = bookmark();
                      return current.availability === "available" ? current.session : null;
                    };
                    const availabilityLabel = () =>
                      bookmark().availability === "agent-unavailable"
                        ? t("Agent unavailable")
                        : t("Session unavailable");
                    const title = () => {
                      const current = bookmark();
                      return current.availability === "available"
                        ? getSessionDisplayTitle(current.session)
                        : (current.display_title ?? current.reference.sessionId);
                    };
                    const subtitle = () => {
                      const current = bookmark();
                      const label = agent()?.displayName ?? current.reference.agentName;
                      return current.availability === "available"
                        ? label
                        : `${label} · ${availabilityLabel()}`;
                    };

                    return (
                      <li class="flex min-h-12 items-center gap-1 pr-2 pl-3.5">
                        <Show
                          when={availableSession()}
                          fallback={
                            <div class="flex min-w-0 flex-1 items-center gap-2.5 py-2.5 text-[var(--console-muted)]">
                              <span class="flex min-w-0 flex-1 flex-col">
                                <span class="truncate text-[13px]">{title()}</span>
                                <span class="truncate text-[11px]">{subtitle()}</span>
                              </span>
                            </div>
                          }
                        >
                          {(session) => (
                            <Link
                              to={getSessionRoutePath(session())}
                              onClick={() => {
                                setOpenTray(null);
                                props.onCloseQuickNav?.();
                              }}
                              class="flex min-w-0 flex-1 items-center gap-2.5 py-2.5 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                            >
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
                                <span class="truncate text-[13px] font-medium text-[var(--console-text)]">
                                  {title()}
                                </span>
                                <span class="truncate text-[11px] text-[var(--console-muted)]">
                                  {subtitle()}
                                </span>
                              </span>
                            </Link>
                          )}
                        </Show>
                        <SessionActionsMenu
                          bookmarked
                          onCopyAsMarkdown={
                            availableSession()
                              ? () => {
                                  const session = availableSession();
                                  if (session) props.actions.onCopySessionAsMarkdown(session);
                                }
                              : undefined
                          }
                          onRename={() => {
                            setOpenTray(null);
                            props.onCloseQuickNav?.();
                            props.actions.onRenameBookmarkedSession(bookmark());
                          }}
                          onToggleBookmark={() => props.actions.onToggleBookmark(bookmark())}
                        />
                      </li>
                    );
                  }}
                </For>
              </ul>
            }
          >
            <Match when={props.model.bookmarksError}>
              {(error) => (
                <ResourceLoadFailure
                  title={t("Couldn't load bookmarks.")}
                  message={error()}
                  onRetry={() => props.actions.onRetryBookmarks()}
                  class="px-3.5 py-2.5"
                />
              )}
            </Match>
            <Match
              when={props.model.bookmarkedSessions.length === 0 && props.model.bookmarksLoading}
            >
              <p class="px-3.5 py-3 text-xs text-[var(--console-muted)]">
                {t("Loading bookmarks...")}
              </p>
            </Match>
            <Match when={props.model.bookmarkedSessions.length === 0}>
              <p class="px-3.5 py-4 text-center text-xs text-[var(--console-muted)]">
                {t("No bookmarks yet")}
              </p>
            </Match>
          </Switch>
        </ScrollArea>
      </MobileDockTray>

      <nav
        ref={(el) => {
          navEl = el;
        }}
        aria-label={t("Navigation")}
        onFocusIn={(event) => {
          if (
            event.target instanceof HTMLElement &&
            event.target.matches(":focus-visible, input, textarea, select")
          ) {
            dockFold.unfold();
          }
        }}
        class="mobile-dock-inset pointer-events-none fixed z-40 flex justify-center"
      >
        <Switch
          fallback={
            <div class="mobile-dock-surface mobile-dock-bar pointer-events-auto grid w-full grid-cols-4 items-center rounded-full p-1">
              <button
                type="button"
                aria-pressed={props.model.isSearchMode ? "true" : "false"}
                onClick={() => {
                  setOpenTray(null);
                  props.actions.onOpenSearch();
                }}
                class={cn(
                  "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                  props.model.isSearchMode
                    ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                    : "text-[var(--console-muted)]",
                )}
              >
                <Search aria-hidden="true" class="size-[19px] shrink-0" />
                <span class="max-w-full truncate text-[10.5px] leading-[13px]">{t("Search")}</span>
              </button>

              <Link
                to="/"
                aria-current={isDashboardActive() ? "page" : undefined}
                onClick={(event) => {
                  setOpenTray(null);
                  if (props.model.isSearchMode) {
                    props.actions.onCloseSearch();
                    return;
                  }
                  if (isDashboardActive()) {
                    event.preventDefault();
                    scrollPageToTop();
                  }
                }}
                class={cn(
                  "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                  isDashboardActive() && openTray() === null
                    ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                    : "text-[var(--console-muted)]",
                )}
              >
                <LayoutDashboard aria-hidden="true" class="size-[19px] shrink-0" />
                <span class="max-w-full truncate text-[10.5px] leading-[13px]">
                  {t("Dashboard")}
                </span>
              </Link>

              <button
                ref={(el) => {
                  projectsTriggerRef.current = el;
                }}
                type="button"
                aria-expanded={openTray() === "projects" ? "true" : "false"}
                aria-haspopup="dialog"
                onClick={() => setOpenTray((cur) => (cur === "projects" ? null : "projects"))}
                class={cn(
                  "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1.5 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                  openTray() === "projects" || (isProjectViewActive() && openTray() === null)
                    ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                    : "text-[var(--console-muted)]",
                )}
              >
                <Folder aria-hidden="true" class="size-[19px] shrink-0" />
                <span class="flex max-w-full items-center justify-center gap-0.5 text-[10.5px] leading-[13px]">
                  <span class={cn("truncate", activeProject() && "console-mono text-[10px]")}>
                    {projectTabLabel()}
                  </span>
                  <Show
                    when={openTray() === "projects"}
                    fallback={<ChevronUp aria-hidden="true" class="size-3 shrink-0" />}
                  >
                    <ChevronDown aria-hidden="true" class="size-3 shrink-0" />
                  </Show>
                </span>
              </button>

              <button
                ref={(el) => {
                  bookmarksTriggerRef.current = el;
                }}
                type="button"
                aria-expanded={openTray() === "bookmarks" ? "true" : "false"}
                aria-haspopup="dialog"
                onClick={() => setOpenTray((cur) => (cur === "bookmarks" ? null : "bookmarks"))}
                class={cn(
                  "relative flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                  openTray() === "bookmarks"
                    ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                    : "text-[var(--console-muted)]",
                )}
              >
                <Bookmark aria-hidden="true" class="size-[19px] shrink-0" />
                <span class="max-w-full truncate text-[10.5px] leading-[13px]">
                  {t("Bookmarks")}
                </span>
                <Show when={props.model.bookmarkedSessions.length > 0}>
                  <span class="console-mono absolute top-1 right-3.5 inline-flex h-[15px] min-w-[15px] items-center justify-center rounded-full bg-[var(--brand)] px-1 text-[9px] font-bold text-[var(--brand-fg)]">
                    {props.model.bookmarkedSessions.length}
                  </span>
                </Show>
              </button>
            </div>
          }
        >
          <Match when={dockFold.folded}>
            <button
              type="button"
              onClick={() => dockFold.unfold()}
              aria-expanded="false"
              aria-label={t("{0}, expand navigation", [foldedLabel()])}
              class="mobile-dock-surface mobile-dock-folded pointer-events-auto inline-flex max-w-[220px] min-w-[110px] items-center justify-center gap-2 rounded-full px-4 text-xs font-semibold text-[var(--brand-ink)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              <Switch fallback={<LayoutDashboard aria-hidden="true" class="size-4" />}>
                <Match when={useSessionBar() ? props.sessionDock : null}>
                  {(dock) => <>{dock().foldedIcon()}</>}
                </Match>
                <Match when={props.model.isSearchMode}>
                  <Search aria-hidden="true" class="size-4" />
                </Match>
                <Match when={isProjectViewActive()}>
                  <Folder aria-hidden="true" class="size-4" />
                </Match>
              </Switch>
              <span class="truncate">{foldedLabel()}</span>
            </button>
          </Match>

          <Match when={useSessionBar() ? props.sessionDock : null}>
            {(dock) => (
              <div class="mobile-dock-surface mobile-dock-bar pointer-events-auto w-full rounded-full p-1">
                {dock().bar()}
              </div>
            )}
          </Match>
        </Switch>
      </nav>
    </div>
  );
}
