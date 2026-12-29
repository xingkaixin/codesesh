import {
  For,
  Match,
  Repeat,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  onSettled,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import { useNavigate } from "@solidjs/router";
import {
  getSessionReferenceKey,
  type AppConfig,
  type BookmarkView,
  type SearchResult,
} from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { fetchSearchResults } from "../../lib/api";
import { formatCompact, formatInt, formatRelativeTime, formatUsd } from "../../lib/format";
import { resolveProjectDisplayName } from "../../lib/projects";
import { searchResultPath } from "../../lib/search";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";
import { AgentIcon } from "../AgentIcon";
import { SmartTagChips } from "../SmartTagChips";
import { Dialog } from "../ui/dialog";
import { BUTTON_OUTLINE_CLASS, BUTTON_PRIMARY_CLASS } from "../ui/dialog-styles";
import {
  ArrowUpRight,
  Bookmark,
  Folder,
  LayoutDashboard,
  LoaderCircle,
  RefreshCw,
  Search,
  X,
  XCircle,
} from "../ui/icons";
import { Kbd } from "../ui/kbd";
import { ScrollArea } from "../ui/scroll-area";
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

type PaletteSessionItem = {
  kind: "session";
  id: string;
  section: "results" | "recent" | "bookmarks";
  result: SearchResult;
  searchQuery: string;
};

type PaletteNavItem = {
  kind: "nav";
  id: string;
  section: "navigation";
  title: string;
  description: string;
  icon: "dashboard" | "projects" | "search";
  target: PaletteNavTarget;
};

type PaletteItem = PaletteSessionItem | PaletteNavItem;

interface RemoteSearchState {
  query: string;
  status: "loading" | "loaded" | "failed";
  results: SearchResult[];
  error?: string;
}

interface RemoteRecentState {
  fetchKey: string;
  results: SearchResult[];
}

const SECTION_LABELS: Record<PaletteSectionId, string> = {
  results: "Search results",
  recent: "Recent Sessions",
  bookmarks: "Bookmarks",
  navigation: "Quick navigation",
};

function NavItemIcon(props: {
  icon: "dashboard" | "projects" | "search";
  class?: string;
}): JSX.Element {
  return (
    <Switch fallback={<Search aria-hidden="true" class={props.class} />}>
      <Match when={props.icon === "dashboard"}>
        <LayoutDashboard aria-hidden="true" class={props.class} />
      </Match>
      <Match when={props.icon === "projects"}>
        <Folder aria-hidden="true" class={props.class} />
      </Match>
    </Switch>
  );
}

export function CommandPalette(props: CommandPaletteProps): JSX.Element {
  const navigate = useNavigate();
  const listboxId = createUniqueId();
  let inputEl: HTMLInputElement | undefined;
  const itemRefs = new Map<string, HTMLElement>();
  let shouldScrollSelected = false;
  // Skip restoring focus to the background trigger when closing due to navigation
  // or escalating to full-page search, so the destination view keeps focus.
  let suppressFinalFocus = false;
  let prevOpen = false;
  let openCounter = 0;

  const openCount = createMemo(() => {
    if (props.open) openCounter += 1;
    return openCounter;
  });

  const [query, setQuery] = createSignal(() => {
    openCount();
    return "";
  });
  const [selectedId, setSelectedId] = createSignal<string | null>(() => {
    openCount();
    return null;
  });
  const [remoteSearch, setRemoteSearch] = createSignal<RemoteSearchState | null>(() => {
    openCount();
    return null;
  });
  const [remoteRecent, setRemoteRecent] = createSignal<RemoteRecentState | null>(null);
  const [searchRetryNonce, setSearchRetryNonce] = createSignal(0);

  createEffect(
    () => props.open,
    (isOpen) => {
      if (isOpen) {
        suppressFinalFocus = false;
      }
      if (isOpen !== prevOpen) {
        prevOpen = isOpen;
        playSound(isOpen ? "overlay.open" : "overlay.close");
      }
    },
  );

  const trimmedQuery = createMemo(() => query().trim());
  const recentFetchKey = createMemo(() => {
    const tw = props.timeWindow ?? null;
    return `${openCount()}:${tw?.from ?? ""}:${tw?.to ?? ""}:${tw?.days ?? ""}`;
  });

  const activeRecentFetch = createMemo(
    () => {
      if (!props.open || trimmedQuery().length > 0 || props.recentSessions.length > 0) {
        return null;
      }
      const tw = props.timeWindow ?? null;
      return {
        fetchKey: recentFetchKey(),
        from: tw?.from,
        to: tw?.to,
        days: tw?.days,
      };
    },
    {
      equals: (prev, next) =>
        prev === next ||
        (prev !== null &&
          next !== null &&
          prev.fetchKey === next.fetchKey &&
          prev.from === next.from &&
          prev.to === next.to &&
          prev.days === next.days),
    },
  );

  // When opened on a route that hasn't loaded the full session projection (e.g.
  // Dashboard or Projects), fetch recent sessions via the search API with empty query.
  createEffect(
    () => activeRecentFetch(),
    (params) => {
      if (!params) return;
      const controller = new AbortController();
      void fetchSearchResults(
        "",
        {
          from: params.from,
          to: params.to,
          ...(params.days === 0 ? { days: 0 } : {}),
        },
        { signal: controller.signal },
      )
        .then((data) => {
          if (controller.signal.aborted) return;
          setRemoteRecent({
            fetchKey: params.fetchKey,
            results: data.results.slice(0, PALETTE_RECENT_LIMIT),
          });
        })
        .catch(() => {
          if (controller.signal.aborted) return;
          setRemoteRecent({
            fetchKey: params.fetchKey,
            results: [],
          });
        });
      return () => controller.abort();
    },
  );

  const activeSearchFetch = createMemo(
    () => {
      const q = trimmedQuery();
      if (!props.open || q.length === 0) return null;
      const tw = props.timeWindow ?? null;
      return {
        query: q,
        retryNonce: searchRetryNonce(),
        from: tw?.from,
        to: tw?.to,
        days: tw?.days,
      };
    },
    {
      equals: (prev, next) =>
        prev === next ||
        (prev !== null &&
          next !== null &&
          prev.query === next.query &&
          prev.retryNonce === next.retryNonce &&
          prev.from === next.from &&
          prev.to === next.to &&
          prev.days === next.days),
    },
  );

  // Debounced instant search against the existing search API, cancelling any
  // in-flight request whenever input changes or the palette closes.
  createEffect(
    () => activeSearchFetch(),
    (params) => {
      if (!params) return;
      const controller = new AbortController();
      const timerId = window.setTimeout(() => {
        void fetchSearchResults(
          params.query,
          {
            from: params.from,
            to: params.to,
            ...(params.days === 0 ? { days: 0 } : {}),
          },
          { signal: controller.signal },
        )
          .then((data) => {
            if (controller.signal.aborted) return;
            setRemoteSearch({
              query: params.query,
              status: "loaded",
              results: data.results.slice(0, PALETTE_RESULT_LIMIT),
            });
            setSelectedId(null);
          })
          .catch((error: unknown) => {
            if (controller.signal.aborted) return;
            setRemoteSearch({
              query: params.query,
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
    },
  );

  const closeWithNavigation = (action: () => void) => {
    suppressFinalFocus = true;
    props.onClose();
    action();
  };

  const escalateToFullSearch = (nextQuery: string) => {
    closeWithNavigation(() => props.onOpenFullSearch(nextQuery));
  };

  const openSessionResult = (result: SearchResult, searchQuery: string) => {
    closeWithNavigation(() => {
      navigate(searchResultPath(result), searchQuery ? { state: { searchQuery } } : undefined);
    });
  };

  const isSearchMode = createMemo(() => trimmedQuery().length > 0);
  const searchMatchesCurrentQuery = createMemo(() => remoteSearch()?.query === trimmedQuery());
  const searchPending = createMemo(
    () => isSearchMode() && (!searchMatchesCurrentQuery() || remoteSearch()?.status === "loading"),
  );
  const searchFailed = createMemo(
    () => isSearchMode() && searchMatchesCurrentQuery() && remoteSearch()?.status === "failed",
  );
  const recentLoading = createMemo(
    () =>
      props.open &&
      !isSearchMode() &&
      props.recentSessions.length === 0 &&
      remoteRecent()?.fetchKey !== recentFetchKey(),
  );

  const displayedRecentSessions = createMemo(() => {
    if (props.recentSessions.length > 0) {
      return props.recentSessions.slice(0, PALETTE_RECENT_LIMIT);
    }
    const fetched = remoteRecent();
    return fetched?.fetchKey === recentFetchKey() ? fetched.results : [];
  });

  const items = createMemo<PaletteItem[]>(() => {
    if (isSearchMode()) {
      const results = searchMatchesCurrentQuery() ? (remoteSearch()?.results ?? []) : [];
      const currentQuery = trimmedQuery();
      return results.map((result) => ({
        kind: "session",
        id: `result:${getSessionReferenceKey(result.reference)}`,
        section: "results",
        result,
        searchQuery: currentQuery,
      }));
    }

    const nextItems: PaletteItem[] = [];
    for (const result of displayedRecentSessions()) {
      nextItems.push({
        kind: "session",
        id: `recent:${getSessionReferenceKey(result.reference)}`,
        section: "recent",
        result,
        searchQuery: "",
      });
    }

    let bookmarkCount = 0;
    for (const bookmark of props.bookmarkedSessions) {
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
  });

  const sections = createMemo(() => {
    const list = items();
    const grouped: Array<{ id: PaletteSectionId; startIndex: number; items: PaletteItem[] }> = [];
    for (let index = 0; index < list.length; index += 1) {
      const item = list[index]!;
      const last = grouped.at(-1);
      if (last && last.id === item.section) {
        last.items.push(item);
      } else {
        grouped.push({ id: item.section, startIndex: index, items: [item] });
      }
    }
    return grouped;
  });

  const boundedSelectedIndex = createMemo(() => {
    const id = selectedId();
    const found = id ? items().findIndex((item) => item.id === id) : -1;
    return found >= 0 ? found : 0;
  });

  const selectedItem = createMemo(() => items()[boundedSelectedIndex()] ?? null);
  const activeOptionId = createMemo(() =>
    selectedItem() ? `${listboxId}-option-${boundedSelectedIndex()}` : undefined,
  );

  createEffect(
    () => ({
      open: props.open,
      index: boundedSelectedIndex(),
      item: selectedItem(),
    }),
    ({ open, item }) => {
      if (!open || !shouldScrollSelected || !item) return;
      shouldScrollSelected = false;
      const node = itemRefs.get(item.id);
      if (typeof node?.scrollIntoView === "function") {
        node.scrollIntoView({ block: "nearest" });
      }
    },
  );

  const moveSelection = (delta: number) => {
    const list = items();
    if (list.length === 0) return;
    shouldScrollSelected = true;
    setSelectedId((currentId) => {
      const currentIndex = currentId ? list.findIndex((item) => item.id === currentId) : -1;
      const baseIndex = currentIndex >= 0 ? currentIndex : 0;
      const nextIndex = (baseIndex + delta + list.length) % list.length;
      return list[nextIndex]?.id ?? null;
    });
  };

  const activateNavTarget = (target: PaletteNavTarget) => {
    if (target === "dashboard") {
      closeWithNavigation(() => navigate("/"));
    } else if (target === "projects") {
      closeWithNavigation(() => navigate("/projects"));
    } else {
      escalateToFullSearch("");
    }
  };

  const activateItem = (item: PaletteItem) => {
    if (item.kind === "session") {
      openSessionResult(item.result, item.searchQuery);
    } else {
      activateNavTarget(item.target);
    }
  };

  const handleQueryChange = (nextValue: string) => {
    if (nextValue === query()) return;
    setQuery(nextValue);
    setSelectedId(null);
  };

  const handleKeyDown: JSX.EventHandler<HTMLDivElement, KeyboardEvent> = (event) => {
    if (event.isComposing || event.keyCode === 229) return;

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
        escalateToFullSearch(trimmedQuery());
        return;
      }

      if (event.target instanceof HTMLButtonElement || event.target instanceof HTMLAnchorElement) {
        return;
      }

      event.preventDefault();
      const currentItem = selectedItem();
      if (searchPending() || !currentItem) return;
      activateItem(currentItem);
    }
  };

  const selectedSessionItem = createMemo<PaletteSessionItem | null>(() => {
    const item = selectedItem();
    return item?.kind === "session" ? item : null;
  });
  const selectedNavItem = createMemo<PaletteNavItem | null>(() => {
    const item = selectedItem();
    return item?.kind === "nav" ? item : null;
  });
  const selectedAgent = createMemo(() => {
    const item = selectedSessionItem();
    return item ? findAgent(props.agentCatalog, item.result.reference.agentName) : undefined;
  });
  const selectedAgentLabel = createMemo(() => {
    const item = selectedSessionItem();
    return item ? (selectedAgent()?.displayName ?? item.result.reference.agentName) : "";
  });

  return (
    <Dialog.Root open={props.open} onOpenChange={(next) => (!next ? props.onClose() : undefined)}>
      <Dialog.Portal>
        <Dialog.Backdrop class="motion-backdrop fixed inset-0 z-50 bg-[var(--scrim)]" />
        <Dialog.Popup
          finalFocus={() => !suppressFinalFocus}
          onKeyDown={handleKeyDown}
          class="motion-modal console-superellipse fixed top-[min(12dvh,96px)] left-1/2 z-50 flex max-h-[min(78dvh,600px)] w-[calc(100%-2rem)] max-w-[820px] -translate-x-1/2 flex-col overflow-hidden rounded-[16px] border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-overlay)] outline-none"
        >
          <Dialog.Title class="sr-only">{t("Search Sessions")}</Dialog.Title>

          <div class="flex h-13 shrink-0 items-center gap-2.5 border-b border-[var(--console-border)] bg-[var(--console-surface)] px-4">
            <Show
              when={searchPending()}
              fallback={
                <Search aria-hidden="true" class="size-4 shrink-0 text-[var(--console-muted)]" />
              }
            >
              <LoaderCircle
                aria-hidden="true"
                class="size-4 shrink-0 animate-spin text-[var(--brand)]"
              />
            </Show>
            <input
              ref={(el) => {
                inputEl = el;
              }}
              autofocus
              type="search"
              role="combobox"
              aria-autocomplete="list"
              aria-expanded="true"
              aria-controls={listboxId}
              aria-activedescendant={activeOptionId()}
              aria-label={t("Search Sessions")}
              autocomplete="off"
              spellcheck="false"
              value={query()}
              onInput={(event) => handleQueryChange(event.currentTarget.value)}
              onChange={(event) => handleQueryChange(event.currentTarget.value)}
              placeholder={t("Search sessions, messages, or jump to…")}
              class="w-full min-w-0 bg-transparent text-sm text-[var(--console-text)] outline-none placeholder:text-[var(--console-muted)]"
            />
            <Show when={query().length > 0}>
              <button
                type="button"
                aria-label={t("Clear search")}
                onClick={() => {
                  setQuery("");
                  setSelectedId(null);
                  inputEl?.focus();
                }}
                class="inline-flex size-6 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                <X aria-hidden="true" class="size-3.5" />
              </button>
            </Show>
            <Dialog.Close
              aria-label={t("Close")}
              class="hidden shrink-0 items-center rounded-md px-1 py-0.5 text-[var(--console-muted)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none sm:inline-flex"
            >
              <Kbd>Esc</Kbd>
            </Dialog.Close>
          </div>

          <div class="flex min-h-0 flex-1 overflow-hidden">
            <ScrollArea
              capThumb
              class="min-h-[260px] min-w-0 flex-1 bg-[var(--console-surface)]"
              viewportClassName="flex flex-col overflow-y-auto py-2"
              viewportProps={{ id: listboxId, role: "listbox", "aria-label": t("Search results") }}
            >
              <Switch
                fallback={
                  <div class="flex flex-col gap-2">
                    <Show when={recentLoading()}>
                      <div aria-busy="true" aria-label={t("Recent Sessions")}>
                        <div class="flex items-center justify-between px-4 pt-1.5 pb-1 text-[11px] font-medium text-[var(--console-muted)]">
                          <span>{t("Recent Sessions")}</span>
                        </div>
                        <div class="space-y-1 px-2 py-1">
                          <Repeat count={3}>
                            {() => (
                              <div
                                data-testid="palette-skeleton"
                                class="flex items-center gap-3 rounded-lg px-2.5 py-2"
                              >
                                <div class="skeleton-shimmer size-6 shrink-0 rounded-md" />
                                <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                                  <div class="skeleton-shimmer h-3.5 w-3/5 rounded-sm" />
                                  <div class="skeleton-shimmer h-3 w-2/5 rounded-sm" />
                                </div>
                              </div>
                            )}
                          </Repeat>
                        </div>
                      </div>
                    </Show>
                    <For each={sections()}>
                      {(section) => (
                        <div role="group" aria-label={t(SECTION_LABELS[section.id])}>
                          <div class="flex items-center justify-between px-4 pt-1.5 pb-1 text-[11px] font-medium text-[var(--console-muted)]">
                            <span>{t(SECTION_LABELS[section.id])}</span>
                            <Show when={section.id === "results"}>
                              <span class="console-mono text-[10px] tabular-nums">
                                {section.items.length}
                              </span>
                            </Show>
                          </div>
                          <div class="px-2">
                            <For each={section.items}>
                              {(item, offset) => {
                                let itemNode: HTMLDivElement | undefined;
                                onSettled(() => () => {
                                  if (itemNode && itemRefs.get(item.id) === itemNode) {
                                    itemRefs.delete(item.id);
                                  }
                                });

                                const itemIndex = () => section.startIndex + offset();
                                const isSelected = () => itemIndex() === boundedSelectedIndex();
                                const optionId = () => `${listboxId}-option-${itemIndex()}`;

                                if (item.kind === "nav") {
                                  return (
                                    <div
                                      id={optionId()}
                                      role="option"
                                      aria-selected={isSelected() ? "true" : "false"}
                                      ref={(node) => {
                                        itemNode = node;
                                        itemRefs.set(item.id, node);
                                      }}
                                      onPointerEnter={(event) => {
                                        if (event.pointerType === "mouse") setSelectedId(item.id);
                                      }}
                                      onClick={() => activateNavTarget(item.target)}
                                      class={cn(
                                        "flex cursor-pointer items-center gap-3 rounded-[8px] px-2.5 py-2 text-left motion-hover",
                                        isSelected()
                                          ? "bg-[var(--brand-soft)] shadow-[inset_2px_0_0_var(--brand)]"
                                          : "hover:bg-[var(--console-surface-muted)]",
                                      )}
                                    >
                                      <span class="inline-flex size-6 shrink-0 items-center justify-center rounded-[5px] bg-[var(--console-surface-muted)] text-[var(--console-text-secondary)]">
                                        <NavItemIcon icon={item.icon} class="size-3.5" />
                                      </span>
                                      <div class="min-w-0 flex-1">
                                        <div class="truncate text-[13px] font-medium text-[var(--console-text)]">
                                          {item.title}
                                        </div>
                                        <div class="truncate text-[11px] text-[var(--console-muted)]">
                                          {item.description}
                                        </div>
                                      </div>
                                      <ArrowUpRight
                                        aria-hidden="true"
                                        class="size-3.5 shrink-0 text-[var(--console-muted)]"
                                      />
                                    </div>
                                  );
                                }

                                const { result } = item;
                                const agent = () =>
                                  findAgent(props.agentCatalog, result.reference.agentName);
                                const agentLabel = () =>
                                  agent()?.displayName ?? result.reference.agentName;
                                const projectLabel = () =>
                                  resolveProjectDisplayName(
                                    result.session.project_identity,
                                    props.projectDisplayNames,
                                  ) ?? result.session.directory;
                                const showSnippet =
                                  result.matchType !== "recent" && Boolean(result.snippet);

                                return (
                                  <div
                                    id={optionId()}
                                    role="option"
                                    aria-selected={isSelected() ? "true" : "false"}
                                    ref={(node) => {
                                      itemNode = node;
                                      itemRefs.set(item.id, node);
                                    }}
                                    onPointerEnter={(event) => {
                                      if (event.pointerType === "mouse") setSelectedId(item.id);
                                    }}
                                    onClick={() => openSessionResult(result, item.searchQuery)}
                                    class={cn(
                                      "flex cursor-pointer items-start gap-2.5 rounded-[8px] px-2.5 py-2 text-left motion-hover",
                                      isSelected()
                                        ? "bg-[var(--brand-soft)] shadow-[inset_2px_0_0_var(--brand)]"
                                        : "hover:bg-[var(--console-surface-muted)]",
                                    )}
                                  >
                                    <span class="mt-0.5 inline-flex size-6 shrink-0 items-center justify-center rounded-[5px] bg-[var(--console-surface)] shadow-[0_0_0_1px_var(--console-border)]">
                                      <Switch>
                                        <Match when={agent()?.icon}>
                                          {(icon) => (
                                            <AgentIcon
                                              icon={icon()}
                                              iconColored={agent()?.iconColored}
                                              alt=""
                                              class="size-3.5 object-contain"
                                            />
                                          )}
                                        </Match>
                                        <Match when={item.section === "bookmarks"}>
                                          <Bookmark
                                            aria-hidden="true"
                                            class="size-3.5 text-[var(--brand)]"
                                          />
                                        </Match>
                                      </Switch>
                                    </span>
                                    <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                                      <div class="flex items-center gap-1.5">
                                        <Show when={item.section === "bookmarks"}>
                                          <Bookmark
                                            aria-hidden="true"
                                            class="size-3 shrink-0 text-[var(--brand)]"
                                            fill="currentColor"
                                          />
                                        </Show>
                                        <span class="min-w-0 flex-1 truncate text-[13px] font-medium text-[var(--console-text)]">
                                          {getSessionDisplayTitle(result.session)}
                                        </span>
                                        <span class="console-mono shrink-0 text-[10.5px] text-[var(--console-muted)]">
                                          {formatRelativeTime(
                                            result.session.time_updated ??
                                              result.session.time_created,
                                          )}
                                        </span>
                                      </div>
                                      <Show when={showSnippet}>
                                        <p
                                          class={cn(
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
                                      </Show>
                                      <div class="flex items-center gap-1.5 text-[11px] text-[var(--console-muted)]">
                                        <span class="shrink-0">{agentLabel()}</span>
                                        <Show when={projectLabel()}>
                                          {(label) => (
                                            <>
                                              <span aria-hidden="true">·</span>
                                              <span class="console-mono min-w-0 truncate">
                                                {label()}
                                              </span>
                                            </>
                                          )}
                                        </Show>
                                      </div>
                                    </div>
                                  </div>
                                );
                              }}
                            </For>
                          </div>
                        </div>
                      )}
                    </For>
                  </div>
                }
              >
                <Match when={searchFailed()}>
                  <div
                    role="alert"
                    class="flex flex-1 flex-col items-center justify-center gap-2.5 px-6 py-10 text-center"
                  >
                    <XCircle aria-hidden="true" class="size-5 text-[var(--console-error)]" />
                    <p class="text-sm font-medium text-[var(--console-text)]">
                      {t("Search Failed")}
                    </p>
                    <p class="max-w-xs text-xs text-[var(--console-muted)]">
                      {remoteSearch()?.error}
                    </p>
                    <button
                      type="button"
                      onClick={() => setSearchRetryNonce((count) => count + 1)}
                      class={`${BUTTON_OUTLINE_CLASS} mt-1`}
                    >
                      <RefreshCw aria-hidden="true" class="size-3.5" />
                      {t("Retry Search")}
                    </button>
                  </div>
                </Match>

                <Match when={searchPending()}>
                  <div class="space-y-1 px-2 py-1" aria-busy="true">
                    <p class="sr-only" aria-live="polite">
                      {t("Searching…")}
                    </p>
                    <Repeat count={5}>
                      {() => (
                        <div
                          data-testid="palette-skeleton"
                          class="flex items-center gap-3 rounded-lg px-3 py-2.5"
                        >
                          <div class="skeleton-shimmer size-6 shrink-0 rounded-md" />
                          <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                            <div class="skeleton-shimmer h-3.5 w-3/5 rounded-sm" />
                            <div class="skeleton-shimmer h-3 w-2/5 rounded-sm" />
                          </div>
                        </div>
                      )}
                    </Repeat>
                  </div>
                </Match>

                <Match when={isSearchMode() && !searchPending() && items().length === 0}>
                  <div class="flex flex-1 flex-col items-center justify-center gap-2 px-6 py-10 text-center">
                    <Search aria-hidden="true" class="size-5 text-[var(--console-muted)]" />
                    <p class="text-sm font-medium text-[var(--console-text)]">{t("No matches")}</p>
                    <p class="max-w-xs text-xs text-[var(--console-muted)]">
                      {t("Press Shift+Enter to search with filters or change the time range.")}
                    </p>
                    <button
                      type="button"
                      onClick={() => escalateToFullSearch(trimmedQuery())}
                      class={`${BUTTON_OUTLINE_CLASS} mt-1`}
                    >
                      {t("Open full search")}
                      <Kbd>⇧↵</Kbd>
                    </button>
                  </div>
                </Match>
              </Switch>
            </ScrollArea>

            <aside
              aria-label={t("Result preview")}
              class="hidden w-[320px] shrink-0 flex-col border-l border-[var(--console-border)] bg-[var(--console-bg)] md:flex"
            >
              <Switch
                fallback={
                  <div class="flex flex-1 items-center justify-center p-6 text-center text-xs text-[var(--console-muted)]">
                    {t("Select a session to preview")}
                  </div>
                }
              >
                <Match when={selectedSessionItem()}>
                  {(sessionItem) => (
                    <>
                      <ScrollArea
                        capThumb
                        class="min-h-0 flex-1"
                        viewportClassName="flex flex-col gap-3.5 overflow-y-auto p-4"
                      >
                        <div class="flex items-center gap-2 text-[11px] text-[var(--console-muted)]">
                          <Show when={selectedAgent()?.icon}>
                            {(icon) => (
                              <AgentIcon
                                icon={icon()}
                                iconColored={selectedAgent()?.iconColored}
                                alt=""
                                class="size-3.5 shrink-0 object-contain"
                              />
                            )}
                          </Show>
                          <span class="truncate font-medium text-[var(--console-text-secondary)]">
                            {selectedAgentLabel()}
                          </span>
                          <span aria-hidden="true">·</span>
                          <span class="console-mono shrink-0">
                            #{sessionItem().result.reference.sessionId.slice(0, 8)}
                          </span>
                        </div>

                        <div>
                          <h3 class="text-sm leading-snug font-semibold break-words text-[var(--console-text)]">
                            {getSessionDisplayTitle(sessionItem().result.session)}
                          </h3>
                          <p class="mt-1 text-xs text-[var(--console-muted)]">
                            {formatRelativeTime(
                              sessionItem().result.session.time_updated ??
                                sessionItem().result.session.time_created,
                            )}{" "}
                            ·{" "}
                            {t("{0} messages", [
                              formatInt(sessionItem().result.session.stats.message_count),
                            ])}{" "}
                            · {formatUsd(sessionItem().result.session.stats.total_cost)}
                          </p>
                        </div>

                        <Show
                          when={
                            sessionItem().result.matchType !== "recent" &&
                            sessionItem().result.snippet
                          }
                        >
                          <section class="flex flex-col gap-1.5">
                            <span class="console-mono text-[11px] text-[var(--console-muted)]">
                              {t(SEARCH_MATCH_LABELS[sessionItem().result.matchType])}
                            </span>
                            <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2.5">
                              <p
                                class={cn(
                                  "line-clamp-5 leading-[1.6] break-words text-[var(--console-text-secondary)]",
                                  MONO_MATCH_TYPES.has(sessionItem().result.matchType)
                                    ? "console-mono text-[11px]"
                                    : "text-xs",
                                )}
                              >
                                {renderHighlightedSnippet(
                                  sessionItem().result.snippet,
                                  sessionItem().result.snippetHighlights,
                                )}
                              </p>
                            </div>
                          </section>
                        </Show>

                        <dl class="grid grid-cols-[60px_minmax(0,1fr)] gap-x-2.5 gap-y-1.5 border-t border-[var(--console-border)] pt-3 text-xs">
                          <dt class="text-[var(--console-muted)]">{t("Project")}</dt>
                          <dd class="console-mono truncate text-[var(--console-text)]">
                            {resolveProjectDisplayName(
                              sessionItem().result.session.project_identity,
                              props.projectDisplayNames,
                            ) ?? sessionItem().result.session.directory}
                          </dd>
                          <dt class="text-[var(--console-muted)]">{t("Tokens")}</dt>
                          <dd class="console-mono text-[var(--console-text)]">
                            {formatCompact(
                              sessionItem().result.session.stats.total_tokens ??
                                sessionItem().result.session.stats.total_input_tokens +
                                  sessionItem().result.session.stats.total_output_tokens,
                            )}
                          </dd>
                        </dl>

                        <SmartTagChips tags={sessionItem().result.session.smart_tags} limit={6} />
                      </ScrollArea>

                      <div class="flex shrink-0 flex-col gap-2 border-t border-[var(--console-border)] bg-[var(--console-surface)] p-3.5">
                        <button
                          type="button"
                          onClick={() =>
                            openSessionResult(sessionItem().result, sessionItem().searchQuery)
                          }
                          class={`${BUTTON_PRIMARY_CLASS} h-9 w-full justify-between px-3 text-[13px]`}
                        >
                          <span>{t("Open session")}</span>
                          <kbd
                            aria-hidden="true"
                            class="inline-flex h-[18px] items-center rounded-[4px] border border-current/30 bg-current/15 px-[5px] text-[10px] font-semibold"
                          >
                            Enter
                          </kbd>
                        </button>
                      </div>
                    </>
                  )}
                </Match>

                <Match when={selectedNavItem()}>
                  {(navItem) => (
                    <div class="flex flex-1 flex-col justify-between p-4">
                      <div class="flex flex-col gap-2">
                        <span class="inline-flex size-8 items-center justify-center rounded-lg bg-[var(--console-surface)] text-[var(--console-text-secondary)] shadow-[0_0_0_1px_var(--console-border)]">
                          <NavItemIcon icon={navItem().icon} class="size-4" />
                        </span>
                        <h3 class="text-sm font-semibold text-[var(--console-text)]">
                          {navItem().title}
                        </h3>
                        <p class="text-xs leading-relaxed text-[var(--console-muted)]">
                          {navItem().description}
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => activateNavTarget(navItem().target)}
                        class={`${BUTTON_PRIMARY_CLASS} h-9 w-full justify-between px-3 text-[13px]`}
                      >
                        <span>{navItem().title}</span>
                        <kbd
                          aria-hidden="true"
                          class="inline-flex h-[18px] items-center rounded-[4px] border border-current/30 bg-current/15 px-[5px] text-[10px] font-semibold"
                        >
                          Enter
                        </kbd>
                      </button>
                    </div>
                  )}
                </Match>
              </Switch>
            </aside>
          </div>

          <div class="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-[var(--console-border)] bg-[var(--console-bg)] px-4 py-2 text-[11px] text-[var(--console-muted)]">
            <div class="flex items-center gap-3">
              <span class="inline-flex items-center gap-1">
                <Kbd>↑</Kbd>
                <Kbd>↓</Kbd>
                <span>{t("Move")}</span>
              </span>
              <span class="inline-flex items-center gap-1">
                <Kbd>↵</Kbd>
                <span>{t("Open")}</span>
              </span>
              <span class="hidden items-center gap-1 sm:inline-flex">
                <Kbd>Esc</Kbd>
                <span>{t("Close")}</span>
              </span>
            </div>
            <button
              type="button"
              onClick={() => escalateToFullSearch(trimmedQuery())}
              class="inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-[11px] font-medium text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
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
