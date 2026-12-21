import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useLocation } from "react-router-dom";
import type { ApiProjectGroup, BookmarkView, SessionHead } from "@codesesh/contract";
import { useLocale } from "../../hooks/useLocale";
import { useMobileDockFold } from "../../hooks/useMobileDockFold";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { getSessionBookmarkKey } from "../../lib/bookmarks";
import { getProjectGroupIdentity, getProjectIdentityKey, getProjectPath } from "../../lib/projects";
import { getSessionRoutePath } from "../../lib/session-indexes";
import { getSessionDisplayTitle } from "../../lib/session-title";
import type { ViewState } from "../../lib/view-state";
import { cn } from "../../lib/utils";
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
  X,
} from "../ui/icons";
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
  onManageBookmarkedSessionTags?: (bookmark: BookmarkView) => void;
}

export function MobileBottomNav({
  model,
  actions,
  sessionDock,
  quickNavOpen = false,
  onCloseQuickNav,
}: {
  model: MobileBottomNavModel;
  actions: MobileBottomNavActions;
  sessionDock?: SessionDockOverride | null;
  quickNavOpen?: boolean;
  onCloseQuickNav?: () => void;
}) {
  useLocale();
  const location = useLocation();
  const routeKey = `${location.pathname}?${location.search}`;
  const trayScopeKey = `${routeKey}:${model.isSearchMode ? "1" : "0"}`;
  const [trayState, setTrayState] = useState<{
    scope: string;
    tray: Exclude<OpenTray, null>;
  } | null>(null);
  const openTray: OpenTray = trayState?.scope === trayScopeKey ? trayState.tray : null;
  const setOpenTray = (next: OpenTray | ((current: OpenTray) => OpenTray)) => {
    setTrayState((prev) => {
      const current: OpenTray = prev?.scope === trayScopeKey ? prev.tray : null;
      const resolved = typeof next === "function" ? next(current) : next;
      return resolved ? { scope: trayScopeKey, tray: resolved } : null;
    });
  };
  const navRef = useRef<HTMLElement>(null);
  const isKeyboardOrInputFocused = useCallback(() => {
    const navEl = navRef.current;
    const active = document.activeElement;
    if (!navEl || !(active instanceof HTMLElement) || !navEl.contains(active)) return false;
    return active.matches(":focus-visible, input, textarea, select");
  }, []);

  useEffect(() => {
    if (!openTray) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setTrayState(null);
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [openTray]);

  const activeProject = useMemo(() => {
    if (!model.selectedProjectNavigationId) return undefined;
    return model.projects.find((project) => {
      const identity = getProjectGroupIdentity(project);
      return getProjectIdentityKey(identity) === model.selectedProjectNavigationId;
    });
  }, [model.projects, model.selectedProjectNavigationId]);

  const visibleProjects = useMemo(() => {
    const list = model.projects.slice(0, MOBILE_PROJECT_LIMIT);
    if (activeProject && !list.includes(activeProject)) {
      list.push(activeProject);
    }
    return list;
  }, [model.projects, activeProject]);

  const useSessionBar = Boolean(sessionDock) && !model.isSearchMode;
  const effectiveTray: OpenTray =
    useSessionBar && quickNavOpen
      ? openTray === "bookmarks"
        ? "bookmarks"
        : "quick-nav"
      : openTray;
  const anyTrayOpen = useSessionBar
    ? Boolean(sessionDock?.trayOpen) || quickNavOpen
    : openTray !== null;
  const foldDisabled = anyTrayOpen || Boolean(useSessionBar && sessionDock?.disableFold);
  const { folded, unfold } = useMobileDockFold(foldDisabled, routeKey, isKeyboardOrInputFocused);

  useEffect(() => {
    if (!quickNavOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setTrayState(null);
        onCloseQuickNav?.();
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [quickNavOpen, onCloseQuickNav]);

  const isDashboardActive = !model.isSearchMode && model.viewState.mode === "root";
  const isAllProjectsActive = !model.isSearchMode && model.viewState.mode === "projects";
  const isProjectViewActive =
    !model.isSearchMode && (model.viewState.mode === "projects" || Boolean(activeProject));

  const projectTabLabel = activeProject
    ? activeProject.displayName
    : isAllProjectsActive
      ? t("All projects")
      : t("Projects");

  const foldedSummary = useMemo(() => {
    if (useSessionBar && sessionDock) {
      return { icon: sessionDock.foldedIcon, label: sessionDock.foldedLabel };
    }
    if (model.isSearchMode) {
      return { icon: <Search aria-hidden="true" className="size-4" />, label: t("Search") };
    }
    if (isProjectViewActive) {
      return {
        icon: <Folder aria-hidden="true" className="size-4" />,
        label: projectTabLabel,
      };
    }
    return {
      icon: <LayoutDashboard aria-hidden="true" className="size-4" />,
      label: t("Dashboard"),
    };
  }, [useSessionBar, sessionDock, model.isSearchMode, isProjectViewActive, projectTabLabel]);

  return (
    <div className="min-[1025px]:hidden">
      {/* Document-flow scrim instead of fixed inset-0 to prevent iOS 26 Safari bottom-toolbar grey strips. */}
      {anyTrayOpen ? (
        <div
          aria-hidden="true"
          onClick={() => {
            if (useSessionBar) {
              sessionDock?.onCloseTray();
              onCloseQuickNav?.();
            }
            setOpenTray(null);
          }}
          className="absolute inset-0 z-30 bg-[var(--scrim)]"
        />
      ) : null}

      {useSessionBar && !quickNavOpen ? (
        sessionDock?.tray
      ) : effectiveTray === "projects" || effectiveTray === "quick-nav" ? (
        <section
          aria-label={effectiveTray === "quick-nav" ? t("Navigation") : t("Switch project")}
          className="mobile-dock-tray-offset motion-menu fixed z-40 flex max-h-[min(64dvh,480px)] flex-col overflow-hidden rounded-2xl border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-overlay)]"
        >
          <div className="flex items-center justify-between border-b border-[var(--console-border)] px-3.5 py-2.5">
            <span className="text-[13px] font-semibold text-[var(--console-text)]">
              {effectiveTray === "quick-nav" ? t("Navigation") : t("Switch project")}
            </span>
            <button
              type="button"
              aria-label={t("Close")}
              onClick={() => {
                setOpenTray(null);
                onCloseQuickNav?.();
              }}
              className="inline-flex size-7 items-center justify-center rounded-md text-[var(--console-muted)] motion-press hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)]"
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          </div>

          {effectiveTray === "quick-nav" ? (
            <div className="grid grid-cols-3 gap-1.5 border-b border-[var(--console-border)] bg-[var(--console-surface-muted)]/50 p-2.5">
              <button
                type="button"
                onClick={() => {
                  setOpenTray(null);
                  onCloseQuickNav?.();
                  actions.onOpenSearch();
                }}
                className="flex h-9 items-center justify-center gap-1.5 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-xs font-medium text-[var(--console-text)] motion-press"
              >
                <Search aria-hidden="true" className="size-3.5 text-[var(--console-muted)]" />
                <span>{t("Search")}</span>
              </button>
              <Link
                to="/"
                onClick={() => {
                  setOpenTray(null);
                  onCloseQuickNav?.();
                }}
                className="flex h-9 items-center justify-center gap-1.5 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-xs font-medium text-[var(--console-text)] motion-press"
              >
                <LayoutDashboard
                  aria-hidden="true"
                  className="size-3.5 text-[var(--console-muted)]"
                />
                <span>{t("Dashboard")}</span>
              </Link>
              <button
                type="button"
                onClick={() => setOpenTray("bookmarks")}
                className="flex h-9 items-center justify-center gap-1.5 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-xs font-medium text-[var(--console-text)] motion-press"
              >
                <Bookmark aria-hidden="true" className="size-3.5 text-[var(--console-muted)]" />
                <span>{t("Bookmarks")}</span>
                {model.bookmarkedSessions.length > 0 ? (
                  <span className="console-mono text-[10px] text-[var(--brand-ink)]">
                    {model.bookmarkedSessions.length}
                  </span>
                ) : null}
              </button>
            </div>
          ) : null}

          <div className="console-scrollbar overflow-y-auto overscroll-contain">
            <Link
              to="/projects"
              onClick={() => {
                if (model.isSearchMode) actions.onCloseSearch();
                setOpenTray(null);
                onCloseQuickNav?.();
              }}
              aria-current={isAllProjectsActive ? "page" : undefined}
              className={cn(
                "flex items-center gap-2.5 border-b border-[var(--console-border)] px-3.5 py-2.5 text-[13px] motion-press",
                isAllProjectsActive
                  ? "bg-[var(--brand-soft)] font-semibold text-[var(--brand-ink)]"
                  : "bg-[var(--console-surface-muted)]/60 font-medium text-[var(--console-text)]",
              )}
            >
              {isAllProjectsActive ? (
                <Check aria-hidden="true" className="size-4 shrink-0" />
              ) : (
                <Folder aria-hidden="true" className="size-4 shrink-0" />
              )}
              <span className="min-w-0 flex-1 truncate">{t("All projects")}</span>
              <span className="console-mono inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--console-surface)] px-1.5 text-[10.5px] font-semibold text-[var(--console-muted)]">
                {model.projectCount}
              </span>
            </Link>

            <div className="flex items-center justify-between px-3.5 pt-2.5 pb-1 text-[10.5px] font-semibold tracking-wider text-[var(--console-muted)] uppercase">
              <span>{t("Recent projects")}</span>
              <span className="console-mono">{t("Sessions")}</span>
            </div>

            {model.projectsError ? (
              <ResourceLoadFailure
                title={t("Couldn't load projects.")}
                message={model.projectsError}
                onRetry={actions.onRetryProjects}
                className="px-3.5 py-2.5"
              />
            ) : visibleProjects.length === 0 && !model.projectsLoading ? (
              <p className="px-3.5 py-3 text-xs text-[var(--console-muted)]">
                {t("No projects found")}
              </p>
            ) : (
              <ul className="divide-y divide-[var(--console-border)]/60 pb-1">
                {visibleProjects.map((project) => {
                  const identity = getProjectGroupIdentity(project);
                  const isSelected =
                    model.selectedProjectNavigationId === getProjectIdentityKey(identity);
                  return (
                    <li key={`${project.identityKind}:${project.identityKey}`}>
                      <Link
                        to={getProjectPath(identity)}
                        onClick={() => {
                          if (model.isSearchMode) actions.onCloseSearch();
                          setOpenTray(null);
                          onCloseQuickNav?.();
                        }}
                        aria-current={isSelected ? "page" : undefined}
                        className={cn(
                          "flex items-center gap-2.5 px-3.5 py-2.5 text-[13px] motion-press",
                          isSelected
                            ? "bg-[var(--brand-soft)] font-semibold text-[var(--brand-ink)]"
                            : "text-[var(--console-text)]",
                        )}
                      >
                        {isSelected ? (
                          <Check aria-hidden="true" className="size-4 shrink-0" />
                        ) : (
                          <Folder
                            aria-hidden="true"
                            className="size-4 shrink-0 text-[var(--console-muted)]"
                          />
                        )}
                        <span className="console-mono min-w-0 flex-1 truncate text-[12.5px]">
                          {project.displayName}
                        </span>
                        <span
                          className={cn(
                            "console-mono inline-flex h-5 min-w-5 shrink-0 items-center justify-center rounded-full px-1.5 text-[10.5px] font-semibold",
                            isSelected
                              ? "bg-[var(--console-surface)] text-[var(--brand-ink)]"
                              : "bg-[var(--console-surface-muted)] text-[var(--console-muted)]",
                          )}
                        >
                          {project.sessionCount}
                        </span>
                      </Link>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        </section>
      ) : effectiveTray === "bookmarks" ? (
        <section
          aria-label={t("Bookmarks")}
          className="mobile-dock-tray-offset motion-menu fixed z-40 flex max-h-[min(62dvh,460px)] flex-col overflow-hidden rounded-2xl border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-overlay)]"
        >
          <div className="flex items-center justify-between border-b border-[var(--console-border)] px-3.5 py-2.5">
            <div className="flex items-center gap-2">
              <span className="text-[13px] font-semibold text-[var(--console-text)]">
                {t("Bookmarks")}
              </span>
              {model.bookmarkedSessions.length > 0 ? (
                <span className="console-mono inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--console-surface-muted)] px-1.5 text-[10.5px] font-semibold text-[var(--console-muted)]">
                  {model.bookmarkedSessions.length}
                </span>
              ) : null}
            </div>
            <button
              type="button"
              aria-label={t("Close")}
              onClick={() => {
                setOpenTray(null);
                onCloseQuickNav?.();
              }}
              className="inline-flex size-7 items-center justify-center rounded-md text-[var(--console-muted)] motion-press hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)]"
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          </div>

          <div className="console-scrollbar overflow-y-auto overscroll-contain">
            {model.bookmarksError ? (
              <ResourceLoadFailure
                title={t("Couldn't load bookmarks.")}
                message={model.bookmarksError}
                onRetry={actions.onRetryBookmarks}
                className="px-3.5 py-2.5"
              />
            ) : model.bookmarkedSessions.length === 0 && model.bookmarksLoading ? (
              <p className="px-3.5 py-3 text-xs text-[var(--console-muted)]">
                {t("Loading bookmarks...")}
              </p>
            ) : model.bookmarkedSessions.length === 0 ? (
              <p className="px-3.5 py-4 text-center text-xs text-[var(--console-muted)]">
                {t("No bookmarks yet")}
              </p>
            ) : (
              <ul className="divide-y divide-[var(--console-border)]/60">
                {model.bookmarkedSessions.map((bookmark) => {
                  const { reference } = bookmark;
                  const agent = findAgent(model.agentCatalog, reference.agentName);
                  const available = bookmark.availability === "available";
                  const availabilityLabel =
                    bookmark.availability === "agent-unavailable"
                      ? t("Agent unavailable")
                      : t("Session unavailable");
                  const title = available
                    ? getSessionDisplayTitle(bookmark.session)
                    : (bookmark.display_title ?? reference.sessionId);
                  const subtitle = available
                    ? (agent?.displayName ?? reference.agentName)
                    : `${agent?.displayName ?? reference.agentName} · ${availabilityLabel}`;
                  return (
                    <li
                      key={getSessionBookmarkKey(reference)}
                      className="flex min-h-12 items-center gap-1 pr-2 pl-3.5"
                    >
                      {available ? (
                        <Link
                          to={getSessionRoutePath(bookmark.session)}
                          onClick={() => {
                            setOpenTray(null);
                            onCloseQuickNav?.();
                          }}
                          className="flex min-w-0 flex-1 items-center gap-2.5 py-2.5 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                        >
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
                            <span className="truncate text-[13px] font-medium text-[var(--console-text)]">
                              {title}
                            </span>
                            <span className="truncate text-[11px] text-[var(--console-muted)]">
                              {subtitle}
                            </span>
                          </span>
                        </Link>
                      ) : (
                        <div className="flex min-w-0 flex-1 items-center gap-2.5 py-2.5 text-[var(--console-muted)]">
                          <span className="flex min-w-0 flex-1 flex-col">
                            <span className="truncate text-[13px]">{title}</span>
                            <span className="truncate text-[11px]">{subtitle}</span>
                          </span>
                        </div>
                      )}
                      <SessionActionsMenu
                        bookmarked
                        onCopyAsMarkdown={
                          available
                            ? () => actions.onCopySessionAsMarkdown(bookmark.session)
                            : undefined
                        }
                        onManageTags={
                          actions.onManageBookmarkedSessionTags
                            ? () => {
                                setOpenTray(null);
                                actions.onManageBookmarkedSessionTags?.(bookmark);
                              }
                            : undefined
                        }
                        onRename={() => {
                          setOpenTray(null);
                          actions.onRenameBookmarkedSession(bookmark);
                        }}
                        onToggleBookmark={() => actions.onToggleBookmark(bookmark)}
                      />
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        </section>
      ) : null}

      <nav
        ref={navRef}
        aria-label={t("Navigation")}
        onFocus={(event) => {
          if (
            event.target instanceof HTMLElement &&
            event.target.matches(":focus-visible, input, textarea, select")
          ) {
            unfold();
          }
        }}
        className="mobile-dock-inset pointer-events-none fixed z-40 flex justify-center"
      >
        {folded ? (
          <button
            type="button"
            onClick={unfold}
            aria-label={t("Expand navigation")}
            className="mobile-dock-surface mobile-dock-folded pointer-events-auto inline-flex max-w-[220px] min-w-[110px] items-center justify-center gap-2 rounded-full px-4 text-xs font-semibold text-[var(--brand-ink)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            {foldedSummary.icon}
            <span className="truncate">{foldedSummary.label}</span>
          </button>
        ) : useSessionBar && sessionDock ? (
          <div className="mobile-dock-surface mobile-dock-bar pointer-events-auto w-full rounded-full p-1">
            {sessionDock.bar}
          </div>
        ) : (
          <div className="mobile-dock-surface mobile-dock-bar pointer-events-auto grid w-full grid-cols-4 items-center rounded-full p-1">
            <button
              type="button"
              aria-pressed={model.isSearchMode}
              onClick={() => {
                setOpenTray(null);
                actions.onOpenSearch();
              }}
              className={cn(
                "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                model.isSearchMode
                  ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                  : "text-[var(--console-muted)]",
              )}
            >
              <Search aria-hidden="true" className="size-[19px] shrink-0" />
              <span className="max-w-full truncate text-[10.5px] leading-[13px]">
                {t("Search")}
              </span>
            </button>

            <Link
              to="/"
              aria-current={isDashboardActive ? "page" : undefined}
              onClick={(event) => {
                setOpenTray(null);
                if (model.isSearchMode) {
                  actions.onCloseSearch();
                  return;
                }
                if (isDashboardActive) {
                  event.preventDefault();
                  scrollPageToTop();
                }
              }}
              className={cn(
                "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                isDashboardActive && openTray === null
                  ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                  : "text-[var(--console-muted)]",
              )}
            >
              <LayoutDashboard aria-hidden="true" className="size-[19px] shrink-0" />
              <span className="max-w-full truncate text-[10.5px] leading-[13px]">
                {t("Dashboard")}
              </span>
            </Link>

            <button
              type="button"
              aria-expanded={openTray === "projects"}
              aria-haspopup="dialog"
              onClick={() => setOpenTray((cur) => (cur === "projects" ? null : "projects"))}
              className={cn(
                "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1.5 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                openTray === "projects" || (isProjectViewActive && openTray === null)
                  ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                  : "text-[var(--console-muted)]",
              )}
            >
              <Folder aria-hidden="true" className="size-[19px] shrink-0" />
              <span className="flex max-w-full items-center justify-center gap-0.5 text-[10.5px] leading-[13px]">
                <span className={cn("truncate", activeProject && "console-mono text-[10px]")}>
                  {projectTabLabel}
                </span>
                {openTray === "projects" ? (
                  <ChevronDown aria-hidden="true" className="size-3 shrink-0" />
                ) : (
                  <ChevronUp aria-hidden="true" className="size-3 shrink-0" />
                )}
              </span>
            </button>

            <button
              type="button"
              aria-expanded={openTray === "bookmarks"}
              aria-haspopup="dialog"
              onClick={() => setOpenTray((cur) => (cur === "bookmarks" ? null : "bookmarks"))}
              className={cn(
                "relative flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                openTray === "bookmarks"
                  ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                  : "text-[var(--console-muted)]",
              )}
            >
              <Bookmark aria-hidden="true" className="size-[19px] shrink-0" />
              <span className="max-w-full truncate text-[10.5px] leading-[13px]">
                {t("Bookmarks")}
              </span>
              {model.bookmarkedSessions.length > 0 ? (
                <span className="console-mono absolute top-1 right-3.5 inline-flex h-[15px] min-w-[15px] items-center justify-center rounded-full bg-[var(--brand)] px-1 text-[9px] font-bold text-[var(--brand-fg)]">
                  {model.bookmarkedSessions.length}
                </span>
              ) : null}
            </button>
          </div>
        )}
      </nav>
    </div>
  );
}
