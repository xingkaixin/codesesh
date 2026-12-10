import { Dialog } from "@base-ui/react/dialog";
import {
  getSessionReferenceKey,
  type AppConfig,
  type BookmarkView,
  type SearchResult,
} from "@codesesh/contract";
import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { useNavigate } from "react-router-dom";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { fetchSearchResults } from "../../lib/api";
import { buildResumeCommand } from "../../lib/build-resume-command";
import { writeToClipboard } from "../../lib/clipboard";
import { formatCompact, formatInt, formatRelativeTime, formatUsd } from "../../lib/format";
import { resolveProjectDisplayName } from "../../lib/projects";
import { searchResultPath } from "../../lib/search";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { cn } from "../../lib/utils";
import { AgentIcon } from "../AgentIcon";
import { SmartTagChips } from "../SmartTagChips";
import { BUTTON_OUTLINE_CLASS, BUTTON_PRIMARY_CLASS } from "../ui/dialog-styles";
import {
  ArrowUpRight,
  Bookmark,
  Check,
  Copy,
  Folder,
  LayoutDashboard,
  LoaderCircle,
  RefreshCw,
  Search,
  X,
  XCircle,
} from "../ui/icons";
import { Kbd } from "../ui/kbd";
import { MONO_MATCH_TYPES, SEARCH_MATCH_LABELS, renderHighlightedSnippet } from "./SearchMatch";

const SEARCH_DEBOUNCE_MS = 150;
const PALETTE_RECENT_LIMIT = 8;
const PALETTE_BOOKMARK_LIMIT = 5;
const PALETTE_RESULT_LIMIT = 20;

export interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  onOpenFullSearch: (query: string) => void;
  agentCatalog: AgentCatalog;
  projectDisplayNames?: ReadonlyMap<string, string>;
  recentSessions: SearchResult[];
  bookmarkedSessions: BookmarkView[];
  timeWindow?: AppConfig["window"] | null;
}

type PaletteSectionId = "results" | "recent" | "bookmarks" | "navigation";

type PaletteNavTarget = "dashboard" | "projects" | "full-search";

type PaletteItem =
  | {
      kind: "session";
      id: string;
      section: "results" | "recent" | "bookmarks";
      result: SearchResult;
      searchQuery: string;
    }
  | {
      kind: "nav";
      id: string;
      section: "navigation";
      title: string;
      description: string;
      icon: "dashboard" | "projects" | "search";
      target: PaletteNavTarget;
    };

interface RemoteSearchState {
  query: string;
  status: "loading" | "loaded" | "failed";
  results: SearchResult[];
  error?: string;
}

interface RemoteRecentState {
  fetchKey: string;
  status: "loaded" | "failed";
  results: SearchResult[];
  error?: string;
}

const SECTION_LABELS: Record<PaletteSectionId, string> = {
  results: "Search results",
  recent: "Recent Sessions",
  bookmarks: "Bookmarks",
  navigation: "Quick navigation",
};

function NavItemIcon({
  icon,
  className,
}: {
  icon: "dashboard" | "projects" | "search";
  className?: string;
}) {
  if (icon === "dashboard") return <LayoutDashboard aria-hidden="true" className={className} />;
  if (icon === "projects") return <Folder aria-hidden="true" className={className} />;
  return <Search aria-hidden="true" className={className} />;
}

export function CommandPalette({
  open,
  onClose,
  onOpenFullSearch,
  agentCatalog,
  projectDisplayNames,
  recentSessions,
  bookmarkedSessions,
  timeWindow = null,
}: CommandPaletteProps) {
  useLocale();

  const navigate = useNavigate();
  const listboxId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const itemRefs = useRef(new Map<string, HTMLElement>());
  const shouldScrollSelectedRef = useRef(false);
  // Skip restoring focus to the background trigger when closing due to navigation
  // or escalating to full-page search, so the destination view keeps focus.
  const suppressFinalFocusRef = useRef(false);

  const [wasOpen, setWasOpen] = useState(open);
  const [openCount, setOpenCount] = useState(open ? 1 : 0);
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [remoteSearch, setRemoteSearch] = useState<RemoteSearchState | null>(null);
  const [remoteRecent, setRemoteRecent] = useState<RemoteRecentState | null>(null);
  const [searchRetryNonce, setSearchRetryNonce] = useState(0);
  const [copiedResultKey, setCopiedResultKey] = useState<string | null>(null);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setOpenCount((count) => count + 1);
      setQuery("");
      setSelectedIndex(0);
      setRemoteSearch(null);
      setCopiedResultKey(null);
    }
  }

  useEffect(() => {
    if (open) {
      suppressFinalFocusRef.current = false;
    }
  }, [open]);

  useEffect(() => {
    if (!copiedResultKey) return;
    const timerId = window.setTimeout(() => setCopiedResultKey(null), 1500);
    return () => window.clearTimeout(timerId);
  }, [copiedResultKey]);

  const trimmedQuery = query.trim();
  const windowFrom = timeWindow?.from;
  const windowTo = timeWindow?.to;
  const recentFetchKey = `${openCount}:${windowFrom ?? ""}:${windowTo ?? ""}`;

  // When opened on a route that hasn't loaded the full session projection (e.g.
  // Dashboard or Projects), fetch recent sessions via the search API with empty query.
  useEffect(() => {
    if (!open || trimmedQuery.length > 0 || recentSessions.length > 0) return;
    const controller = new AbortController();
    void fetchSearchResults("", { from: windowFrom, to: windowTo }, { signal: controller.signal })
      .then((data) => {
        if (controller.signal.aborted) return;
        setRemoteRecent({
          fetchKey: recentFetchKey,
          status: "loaded",
          results: data.results.slice(0, PALETTE_RECENT_LIMIT),
        });
      })
      .catch((error: unknown) => {
        if (controller.signal.aborted) return;
        setRemoteRecent({
          fetchKey: recentFetchKey,
          status: "failed",
          results: [],
          error: error instanceof Error ? error.message : t("Search request failed"),
        });
      });
    return () => controller.abort();
  }, [open, recentFetchKey, recentSessions.length, trimmedQuery.length, windowFrom, windowTo]);

  // Debounced instant search against the existing search API, cancelling any
  // in-flight request whenever input changes or the palette closes.
  useEffect(() => {
    if (!open || trimmedQuery.length === 0) return;
    const controller = new AbortController();
    const timerId = window.setTimeout(() => {
      void fetchSearchResults(
        trimmedQuery,
        { from: windowFrom, to: windowTo },
        { signal: controller.signal },
      )
        .then((data) => {
          if (controller.signal.aborted) return;
          setRemoteSearch({
            query: trimmedQuery,
            status: "loaded",
            results: data.results.slice(0, PALETTE_RESULT_LIMIT),
          });
          setSelectedIndex(0);
        })
        .catch((error: unknown) => {
          if (controller.signal.aborted) return;
          setRemoteSearch({
            query: trimmedQuery,
            status: "failed",
            results: [],
            error: error instanceof Error ? error.message : t("Search request failed"),
          });
        });
    }, SEARCH_DEBOUNCE_MS);
    return () => {
      window.clearTimeout(timerId);
      controller.abort();
    };
  }, [open, searchRetryNonce, trimmedQuery, windowFrom, windowTo]);

  const closeWithNavigation = useCallback(
    (action: () => void) => {
      suppressFinalFocusRef.current = true;
      onClose();
      action();
    },
    [onClose],
  );

  const escalateToFullSearch = useCallback(
    (nextQuery: string) => {
      closeWithNavigation(() => onOpenFullSearch(nextQuery));
    },
    [closeWithNavigation, onOpenFullSearch],
  );

  const openSessionResult = useCallback(
    (result: SearchResult, searchQuery: string) => {
      closeWithNavigation(() => {
        navigate(searchResultPath(result), searchQuery ? { state: { searchQuery } } : undefined);
      });
    },
    [closeWithNavigation, navigate],
  );

  const isSearchMode = trimmedQuery.length > 0;
  const searchMatchesCurrentQuery = remoteSearch?.query === trimmedQuery;
  const searchPending =
    isSearchMode && (!searchMatchesCurrentQuery || remoteSearch.status === "loading");
  const searchFailed =
    isSearchMode && searchMatchesCurrentQuery && remoteSearch.status === "failed";
  const recentLoading =
    open &&
    !isSearchMode &&
    recentSessions.length === 0 &&
    remoteRecent?.fetchKey !== recentFetchKey;

  const displayedRecentSessions = useMemo(
    () =>
      recentSessions.length > 0
        ? recentSessions.slice(0, PALETTE_RECENT_LIMIT)
        : remoteRecent?.fetchKey === recentFetchKey
          ? remoteRecent.results
          : [],
    [recentFetchKey, recentSessions, remoteRecent],
  );

  const items = useMemo<PaletteItem[]>(() => {
    if (isSearchMode) {
      const results = searchMatchesCurrentQuery
        ? remoteSearch.results
        : (remoteSearch?.results ?? []);
      return results.map((result) => ({
        kind: "session",
        id: `result:${getSessionReferenceKey(result.reference)}`,
        section: "results",
        result,
        searchQuery: trimmedQuery,
      }));
    }

    const nextItems: PaletteItem[] = [];
    for (const result of displayedRecentSessions) {
      nextItems.push({
        kind: "session",
        id: `recent:${getSessionReferenceKey(result.reference)}`,
        section: "recent",
        result,
        searchQuery: "",
      });
    }

    let bookmarkCount = 0;
    for (const bookmark of bookmarkedSessions) {
      if (bookmark.availability !== "available") continue;
      nextItems.push({
        kind: "session",
        id: `bookmark:${getSessionReferenceKey(bookmark.reference)}`,
        section: "bookmarks",
        result: {
          reference: bookmark.reference,
          session: bookmark.session,
          snippet: "",
          snippetHighlights: [],
          matchType: "recent",
        },
        searchQuery: "",
      });
      bookmarkCount += 1;
      if (bookmarkCount >= PALETTE_BOOKMARK_LIMIT) break;
    }

    nextItems.push(
      {
        kind: "nav",
        id: "nav:dashboard",
        section: "navigation",
        title: t("Dashboard"),
        description: t("View usage overview and activity"),
        icon: "dashboard",
        target: "dashboard",
      },
      {
        kind: "nav",
        id: "nav:projects",
        section: "navigation",
        title: t("All projects"),
        description: t("Browse sessions grouped by project"),
        icon: "projects",
        target: "projects",
      },
      {
        kind: "nav",
        id: "nav:full-search",
        section: "navigation",
        title: t("Open full search"),
        description: t("Filter by agent, project, tag, tool, or cost"),
        icon: "search",
        target: "full-search",
      },
    );

    return nextItems;
  }, [
    bookmarkedSessions,
    displayedRecentSessions,
    isSearchMode,
    remoteSearch,
    searchMatchesCurrentQuery,
    trimmedQuery,
  ]);

  const sections = useMemo(() => {
    const grouped: Array<{ id: PaletteSectionId; startIndex: number; items: PaletteItem[] }> = [];
    for (let index = 0; index < items.length; index += 1) {
      const item = items[index]!;
      const last = grouped.at(-1);
      if (last && last.id === item.section) {
        last.items.push(item);
      } else {
        grouped.push({ id: item.section, startIndex: index, items: [item] });
      }
    }
    return grouped;
  }, [items]);

  const boundedSelectedIndex = items.length > 0 ? Math.min(selectedIndex, items.length - 1) : 0;
  const selectedItem = items[boundedSelectedIndex] ?? null;
  const activeOptionId = selectedItem ? `${listboxId}-option-${boundedSelectedIndex}` : undefined;

  useEffect(() => {
    if (!open || !shouldScrollSelectedRef.current || !selectedItem) return;
    shouldScrollSelectedRef.current = false;
    const node = itemRefs.current.get(selectedItem.id);
    if (typeof node?.scrollIntoView === "function") {
      node.scrollIntoView({ block: "nearest" });
    }
  }, [boundedSelectedIndex, open, selectedItem]);

  const moveSelection = useCallback(
    (delta: number) => {
      if (items.length === 0) return;
      shouldScrollSelectedRef.current = true;
      setSelectedIndex((current) => {
        const clamped = Math.min(current, items.length - 1);
        return (clamped + delta + items.length) % items.length;
      });
    },
    [items.length],
  );

  const activateNavTarget = useCallback(
    (target: PaletteNavTarget) => {
      if (target === "dashboard") {
        closeWithNavigation(() => navigate("/"));
      } else if (target === "projects") {
        closeWithNavigation(() => navigate("/projects"));
      } else {
        escalateToFullSearch("");
      }
    },
    [closeWithNavigation, escalateToFullSearch, navigate],
  );

  const activateItem = useCallback(
    (item: PaletteItem) => {
      if (item.kind === "session") {
        openSessionResult(item.result, item.searchQuery);
      } else {
        activateNavTarget(item.target);
      }
    },
    [activateNavTarget, openSessionResult],
  );

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.nativeEvent.isComposing || event.keyCode === 229) return;

    if (
      event.key === "ArrowDown" ||
      (event.ctrlKey && !event.metaKey && !event.altKey && event.key.toLowerCase() === "n")
    ) {
      event.preventDefault();
      moveSelection(1);
      return;
    }

    if (
      event.key === "ArrowUp" ||
      (event.ctrlKey && !event.metaKey && !event.altKey && event.key.toLowerCase() === "p")
    ) {
      event.preventDefault();
      moveSelection(-1);
      return;
    }

    if (event.key === "Enter") {
      if (event.shiftKey) {
        event.preventDefault();
        escalateToFullSearch(trimmedQuery);
        return;
      }

      if (event.target instanceof HTMLButtonElement || event.target instanceof HTMLAnchorElement) {
        return;
      }

      event.preventDefault();
      if (searchPending || !selectedItem) return;
      activateItem(selectedItem);
    }
  };

  const selectedSession = selectedItem?.kind === "session" ? selectedItem.result : null;
  const selectedAgent = selectedSession
    ? findAgent(agentCatalog, selectedSession.reference.agentName)
    : undefined;
  const selectedAgentLabel = selectedSession
    ? (selectedAgent?.displayName ?? selectedSession.reference.agentName)
    : "";
  const selectedResultKey = selectedSession
    ? getSessionReferenceKey(selectedSession.reference)
    : null;
  const selectedResumeCommand = selectedSession
    ? buildResumeCommand({
        resumeCommandPrefix: selectedAgent?.resumeCommandPrefix ?? null,
        sessionId: selectedSession.reference.sessionId,
        directory: selectedSession.session.directory,
      })
    : null;
  const resumeCopied = Boolean(selectedResultKey && copiedResultKey === selectedResultKey);

  return (
    <Dialog.Root open={open} onOpenChange={(next) => (!next ? onClose() : undefined)}>
      <Dialog.Portal>
        <Dialog.Backdrop className="motion-backdrop fixed inset-0 z-50 bg-[var(--scrim)]" />
        <Dialog.Popup
          initialFocus={inputRef}
          finalFocus={() => !suppressFinalFocusRef.current}
          onKeyDown={handleKeyDown}
          className="motion-modal fixed top-[min(12dvh,96px)] left-1/2 z-50 flex max-h-[min(78dvh,600px)] w-[calc(100%-2rem)] max-w-[820px] -translate-x-1/2 flex-col overflow-hidden rounded-[16px] border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-overlay)] outline-none"
        >
          <Dialog.Title className="sr-only">{t("Search Sessions")}</Dialog.Title>

          <div className="flex h-13 shrink-0 items-center gap-2.5 border-b border-[var(--console-border)] bg-[var(--console-surface)] px-4">
            {searchPending ? (
              <LoaderCircle
                aria-hidden="true"
                className="size-4 shrink-0 animate-spin text-[var(--brand)]"
              />
            ) : (
              <Search aria-hidden="true" className="size-4 shrink-0 text-[var(--console-muted)]" />
            )}
            <input
              ref={inputRef}
              type="search"
              role="combobox"
              aria-autocomplete="list"
              aria-expanded={true}
              aria-controls={listboxId}
              aria-activedescendant={activeOptionId}
              aria-label={t("Search Sessions")}
              autoComplete="off"
              spellCheck={false}
              value={query}
              onChange={(event) => {
                setQuery(event.target.value);
                setSelectedIndex(0);
              }}
              placeholder={t("Search sessions, messages, or jump to…")}
              className="w-full min-w-0 bg-transparent text-sm text-[var(--console-text)] outline-none placeholder:text-[var(--console-muted)]"
            />
            {query.length > 0 ? (
              <button
                type="button"
                aria-label={t("Clear search")}
                onClick={() => {
                  setQuery("");
                  setSelectedIndex(0);
                  inputRef.current?.focus();
                }}
                className="inline-flex size-6 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                <X aria-hidden="true" className="size-3.5" />
              </button>
            ) : null}
            <Dialog.Close
              aria-label={t("Close")}
              className="hidden shrink-0 items-center rounded-md px-1 py-0.5 text-[var(--console-muted)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none sm:inline-flex"
            >
              <Kbd>Esc</Kbd>
            </Dialog.Close>
          </div>

          <div className="flex min-h-0 flex-1 overflow-hidden">
            <div
              id={listboxId}
              role="listbox"
              aria-label={t("Search results")}
              className="console-scrollbar flex min-h-[260px] min-w-0 flex-1 flex-col overflow-y-auto bg-[var(--console-surface)] py-2"
            >
              {searchFailed ? (
                <div
                  role="alert"
                  className="flex flex-1 flex-col items-center justify-center gap-2.5 px-6 py-10 text-center"
                >
                  <XCircle aria-hidden="true" className="size-5 text-[var(--console-error)]" />
                  <p className="text-sm font-medium text-[var(--console-text)]">
                    {t("Search Failed")}
                  </p>
                  <p className="max-w-xs text-xs text-[var(--console-muted)]">
                    {remoteSearch.error}
                  </p>
                  <button
                    type="button"
                    onClick={() => setSearchRetryNonce((count) => count + 1)}
                    className={`${BUTTON_OUTLINE_CLASS} mt-1`}
                  >
                    <RefreshCw aria-hidden="true" className="size-3.5" />
                    {t("Retry Search")}
                  </button>
                </div>
              ) : (searchPending && items.length === 0) || recentLoading ? (
                <div className="space-y-1 px-2 py-1" aria-busy="true">
                  <p className="sr-only" aria-live="polite">
                    {t("Searching…")}
                  </p>
                  {Array.from({ length: 5 }, (_, index) => (
                    <div
                      key={index}
                      data-testid="palette-skeleton"
                      className="flex items-center gap-3 rounded-lg px-3 py-2.5"
                    >
                      <div className="skeleton-shimmer size-6 shrink-0 rounded-md" />
                      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                        <div className="skeleton-shimmer h-3.5 w-3/5 rounded-sm" />
                        <div className="skeleton-shimmer h-3 w-2/5 rounded-sm" />
                      </div>
                    </div>
                  ))}
                </div>
              ) : isSearchMode && !searchPending && items.length === 0 ? (
                <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 py-10 text-center">
                  <Search aria-hidden="true" className="size-5 text-[var(--console-muted)]" />
                  <p className="text-sm font-medium text-[var(--console-text)]">
                    {t("No matches")}
                  </p>
                  <p className="max-w-xs text-xs text-[var(--console-muted)]">
                    {t("Press Shift+Enter to search with filters or change the time range.")}
                  </p>
                  <button
                    type="button"
                    onClick={() => escalateToFullSearch(trimmedQuery)}
                    className={`${BUTTON_OUTLINE_CLASS} mt-1`}
                  >
                    {t("Open full search")}
                    <Kbd>⇧↵</Kbd>
                  </button>
                </div>
              ) : (
                <div className={cn("flex flex-col gap-2", searchPending && "opacity-60")}>
                  {sections.map((section) => (
                    <div key={section.id} role="group" aria-label={t(SECTION_LABELS[section.id])}>
                      <div className="flex items-center justify-between px-4 pt-1.5 pb-1 text-[11px] font-medium text-[var(--console-muted)]">
                        <span>{t(SECTION_LABELS[section.id])}</span>
                        {section.id === "results" ? (
                          <span className="console-mono text-[10px] tabular-nums">
                            {section.items.length}
                          </span>
                        ) : null}
                      </div>
                      <div className="px-2">
                        {section.items.map((item, offset) => {
                          const itemIndex = section.startIndex + offset;
                          const isSelected = itemIndex === boundedSelectedIndex;
                          const optionId = `${listboxId}-option-${itemIndex}`;

                          if (item.kind === "nav") {
                            return (
                              <div
                                key={item.id}
                                id={optionId}
                                role="option"
                                aria-selected={isSelected}
                                ref={(node) => {
                                  if (node) itemRefs.current.set(item.id, node);
                                  else itemRefs.current.delete(item.id);
                                }}
                                onPointerEnter={(event) => {
                                  if (event.pointerType === "mouse") setSelectedIndex(itemIndex);
                                }}
                                onClick={() => activateNavTarget(item.target)}
                                className={cn(
                                  "flex cursor-pointer items-center gap-3 rounded-lg px-2.5 py-2 text-left motion-hover",
                                  isSelected
                                    ? "bg-[var(--brand-soft)] shadow-[inset_2px_0_0_var(--brand)]"
                                    : "hover:bg-[var(--console-surface-muted)]",
                                )}
                              >
                                <span className="inline-flex size-6 shrink-0 items-center justify-center rounded-md bg-[var(--console-surface-muted)] text-[var(--console-text-secondary)]">
                                  <NavItemIcon icon={item.icon} className="size-3.5" />
                                </span>
                                <div className="min-w-0 flex-1">
                                  <div className="truncate text-[13px] font-medium text-[var(--console-text)]">
                                    {item.title}
                                  </div>
                                  <div className="truncate text-[11px] text-[var(--console-muted)]">
                                    {item.description}
                                  </div>
                                </div>
                                <ArrowUpRight
                                  aria-hidden="true"
                                  className="size-3.5 shrink-0 text-[var(--console-muted)]"
                                />
                              </div>
                            );
                          }

                          const { result } = item;
                          const agent = findAgent(agentCatalog, result.reference.agentName);
                          const agentLabel = agent?.displayName ?? result.reference.agentName;
                          const projectLabel =
                            resolveProjectDisplayName(
                              result.session.project_identity,
                              projectDisplayNames,
                            ) ?? result.session.directory;
                          const showSnippet =
                            result.matchType !== "recent" && Boolean(result.snippet);

                          return (
                            <div
                              key={item.id}
                              id={optionId}
                              role="option"
                              aria-selected={isSelected}
                              ref={(node) => {
                                if (node) itemRefs.current.set(item.id, node);
                                else itemRefs.current.delete(item.id);
                              }}
                              onPointerEnter={(event) => {
                                if (event.pointerType === "mouse") setSelectedIndex(itemIndex);
                              }}
                              onClick={() => openSessionResult(result, item.searchQuery)}
                              className={cn(
                                "flex cursor-pointer items-start gap-2.5 rounded-lg px-2.5 py-2 text-left motion-hover",
                                isSelected
                                  ? "bg-[var(--brand-soft)] shadow-[inset_2px_0_0_var(--brand)]"
                                  : "hover:bg-[var(--console-surface-muted)]",
                              )}
                            >
                              <span className="mt-0.5 inline-flex size-6 shrink-0 items-center justify-center rounded-md bg-[var(--console-surface)] shadow-[0_0_0_1px_var(--console-border)]">
                                {agent?.icon ? (
                                  <AgentIcon
                                    icon={agent.icon}
                                    iconColored={agent.iconColored}
                                    alt=""
                                    className="size-3.5 object-contain"
                                  />
                                ) : item.section === "bookmarks" ? (
                                  <Bookmark
                                    aria-hidden="true"
                                    className="size-3.5 text-[var(--brand)]"
                                  />
                                ) : null}
                              </span>
                              <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                                <div className="flex items-center gap-1.5">
                                  {item.section === "bookmarks" ? (
                                    <Bookmark
                                      aria-hidden="true"
                                      className="size-3 shrink-0 text-[var(--brand)]"
                                      fill="currentColor"
                                    />
                                  ) : null}
                                  <span className="min-w-0 flex-1 truncate text-[13px] font-medium text-[var(--console-text)]">
                                    {getSessionDisplayTitle(result.session)}
                                  </span>
                                  <span className="console-mono shrink-0 text-[10.5px] text-[var(--console-muted)]">
                                    {formatRelativeTime(
                                      result.session.time_updated ?? result.session.time_created,
                                    )}
                                  </span>
                                </div>
                                {showSnippet ? (
                                  <p
                                    className={cn(
                                      "line-clamp-1 break-words text-[var(--console-text-secondary)]",
                                      MONO_MATCH_TYPES.has(result.matchType)
                                        ? "console-mono text-[11px]"
                                        : "text-xs",
                                    )}
                                  >
                                    {renderHighlightedSnippet(
                                      result.snippet,
                                      result.snippetHighlights,
                                    )}
                                  </p>
                                ) : null}
                                <div className="flex items-center gap-1.5 text-[11px] text-[var(--console-muted)]">
                                  <span className="shrink-0">{agentLabel}</span>
                                  {projectLabel ? (
                                    <>
                                      <span aria-hidden="true">·</span>
                                      <span className="console-mono min-w-0 truncate">
                                        {projectLabel}
                                      </span>
                                    </>
                                  ) : null}
                                </div>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <aside
              aria-label={t("Result preview")}
              className="hidden w-[320px] shrink-0 flex-col border-l border-[var(--console-border)] bg-[var(--console-bg)] md:flex"
            >
              {selectedSession ? (
                <>
                  <div className="console-scrollbar flex min-h-0 flex-1 flex-col gap-3.5 overflow-y-auto p-4">
                    <div className="flex items-center gap-2 text-[11px] text-[var(--console-muted)]">
                      {selectedAgent?.icon ? (
                        <AgentIcon
                          icon={selectedAgent.icon}
                          iconColored={selectedAgent.iconColored}
                          alt=""
                          className="size-3.5 shrink-0 object-contain"
                        />
                      ) : null}
                      <span className="truncate font-medium text-[var(--console-text-secondary)]">
                        {selectedAgentLabel}
                      </span>
                      <span aria-hidden="true">·</span>
                      <span className="console-mono shrink-0">
                        #{selectedSession.reference.sessionId.slice(0, 8)}
                      </span>
                    </div>

                    <div>
                      <h3 className="text-sm leading-snug font-semibold break-words text-[var(--console-text)]">
                        {getSessionDisplayTitle(selectedSession.session)}
                      </h3>
                      <p className="mt-1 text-xs text-[var(--console-muted)]">
                        {formatRelativeTime(
                          selectedSession.session.time_updated ??
                            selectedSession.session.time_created,
                        )}{" "}
                        ·{" "}
                        {t("{0} messages", [
                          formatInt(selectedSession.session.stats.message_count),
                        ])}{" "}
                        · {formatUsd(selectedSession.session.stats.total_cost)}
                      </p>
                    </div>

                    {selectedSession.matchType !== "recent" && selectedSession.snippet ? (
                      <section className="flex flex-col gap-1.5">
                        <span className="console-mono text-[11px] text-[var(--console-muted)]">
                          {t(SEARCH_MATCH_LABELS[selectedSession.matchType])}
                        </span>
                        <div className="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2.5">
                          <p
                            className={cn(
                              "line-clamp-5 leading-[1.6] break-words text-[var(--console-text-secondary)]",
                              MONO_MATCH_TYPES.has(selectedSession.matchType)
                                ? "console-mono text-[11px]"
                                : "text-xs",
                            )}
                          >
                            {renderHighlightedSnippet(
                              selectedSession.snippet,
                              selectedSession.snippetHighlights,
                            )}
                          </p>
                        </div>
                      </section>
                    ) : null}

                    <dl className="grid grid-cols-[60px_minmax(0,1fr)] gap-x-2.5 gap-y-1.5 border-t border-[var(--console-border)] pt-3 text-xs">
                      <dt className="text-[var(--console-muted)]">{t("Project")}</dt>
                      <dd className="console-mono truncate text-[var(--console-text)]">
                        {resolveProjectDisplayName(
                          selectedSession.session.project_identity,
                          projectDisplayNames,
                        ) ?? selectedSession.session.directory}
                      </dd>
                      <dt className="text-[var(--console-muted)]">{t("Tokens")}</dt>
                      <dd className="console-mono text-[var(--console-text)]">
                        {formatCompact(
                          selectedSession.session.stats.total_tokens ??
                            selectedSession.session.stats.total_input_tokens +
                              selectedSession.session.stats.total_output_tokens,
                        )}
                      </dd>
                    </dl>

                    <SmartTagChips tags={selectedSession.session.smart_tags} limit={6} />
                  </div>

                  <div className="flex shrink-0 flex-col gap-2 border-t border-[var(--console-border)] bg-[var(--console-surface)] p-3.5">
                    <button
                      type="button"
                      onClick={() =>
                        openSessionResult(
                          selectedSession,
                          selectedItem?.kind === "session" ? selectedItem.searchQuery : "",
                        )
                      }
                      className={`${BUTTON_PRIMARY_CLASS} h-9 w-full justify-between px-3 text-[13px]`}
                    >
                      <span>{t("Open session")}</span>
                      <kbd
                        aria-hidden="true"
                        className="inline-flex h-[18px] items-center rounded-[4px] border border-current/30 bg-current/15 px-[5px] text-[10px] font-semibold"
                      >
                        Enter
                      </kbd>
                    </button>
                    {selectedResumeCommand && selectedResultKey ? (
                      <button
                        type="button"
                        onClick={() => {
                          void writeToClipboard(selectedResumeCommand).then((ok) => {
                            if (ok) setCopiedResultKey(selectedResultKey);
                          });
                        }}
                        aria-label={
                          resumeCopied
                            ? t("Resume command copied: {0}", [selectedResumeCommand])
                            : t("Copy resume command: {0}", [selectedResumeCommand])
                        }
                        className={cn(
                          "inline-flex h-8 w-full items-center justify-center gap-1.5 rounded-lg border px-3 text-xs font-medium motion-hover focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                          resumeCopied
                            ? "border-[var(--positive)] bg-[var(--positive-soft)] text-[var(--positive)]"
                            : "border-[var(--console-border-strong)] bg-[var(--console-surface)] text-[var(--console-text)] hover:bg-[var(--console-surface-muted)]",
                        )}
                      >
                        {resumeCopied ? (
                          <Check aria-hidden="true" className="size-3.5 shrink-0" />
                        ) : (
                          <Copy aria-hidden="true" className="size-3.5 shrink-0" />
                        )}
                        <span>{resumeCopied ? t("Copied") : t("Copy resume command")}</span>
                        <span className="sr-only" aria-live="polite">
                          {resumeCopied ? t("Resume command copied") : ""}
                        </span>
                      </button>
                    ) : null}
                  </div>
                </>
              ) : selectedItem?.kind === "nav" ? (
                <div className="flex flex-1 flex-col justify-between p-4">
                  <div className="flex flex-col gap-2">
                    <span className="inline-flex size-8 items-center justify-center rounded-lg bg-[var(--console-surface)] text-[var(--console-text-secondary)] shadow-[0_0_0_1px_var(--console-border)]">
                      <NavItemIcon icon={selectedItem.icon} className="size-4" />
                    </span>
                    <h3 className="text-sm font-semibold text-[var(--console-text)]">
                      {selectedItem.title}
                    </h3>
                    <p className="text-xs leading-relaxed text-[var(--console-muted)]">
                      {selectedItem.description}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => activateNavTarget(selectedItem.target)}
                    className={`${BUTTON_PRIMARY_CLASS} h-9 w-full justify-between px-3 text-[13px]`}
                  >
                    <span>{selectedItem.title}</span>
                    <kbd
                      aria-hidden="true"
                      className="inline-flex h-[18px] items-center rounded-[4px] border border-current/30 bg-current/15 px-[5px] text-[10px] font-semibold"
                    >
                      Enter
                    </kbd>
                  </button>
                </div>
              ) : (
                <div className="flex flex-1 items-center justify-center p-6 text-center text-xs text-[var(--console-muted)]">
                  {t("Select a session to preview")}
                </div>
              )}
            </aside>
          </div>

          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-[var(--console-border)] bg-[var(--console-bg)] px-4 py-2 text-[11px] text-[var(--console-muted)]">
            <div className="flex items-center gap-3">
              <span className="inline-flex items-center gap-1">
                <Kbd>↑</Kbd>
                <Kbd>↓</Kbd>
                <span>{t("Move")}</span>
              </span>
              <span className="inline-flex items-center gap-1">
                <Kbd>↵</Kbd>
                <span>{t("Open")}</span>
              </span>
              <span className="hidden items-center gap-1 sm:inline-flex">
                <Kbd>Esc</Kbd>
                <span>{t("Close")}</span>
              </span>
            </div>
            <button
              type="button"
              onClick={() => escalateToFullSearch(trimmedQuery)}
              className="inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-[11px] font-medium text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              <span>{t("Open full search")}</span>
              <Kbd>⇧↵</Kbd>
            </button>
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
