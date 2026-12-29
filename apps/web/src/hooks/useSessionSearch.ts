import { getSessionReferenceKey, type AppConfig, type SearchResult } from "@codesesh/contract";
import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import { useLocation, useNavigate } from "@solidjs/router";
import { t } from "../i18n/translate";
import { type SearchRequestOptions, fetchSearchResults, logClientEvent } from "../lib/api";
import type { SessionIndexes } from "../lib/session-indexes";
import type {
  SearchFilterState,
  SearchLoadState,
  SearchProjectOption,
} from "../components/app/types";
import {
  COST_RANGE_OPTIONS,
  buildLocalRecentResults,
  buildSearchProjectOptions,
  buildSearchRequestOptions,
  readSearchUrlState,
  usesServerSearch as computeUsesServerSearch,
  writeSearchUrlState,
  type SearchUrlState,
} from "../lib/search";
import { queryKeys } from "../lib/query-keys";
import { useQuery } from "../lib/solid-query";

const EMPTY_SEARCH_RESULTS: SearchResult[] = [];
const EMPTY_PROJECT_OPTIONS: SearchProjectOption[] = [];

export type SearchStateUpdater<T> = T | ((prev: T) => T);

export interface SearchSelectionStore {
  readonly selectedIndex: Accessor<number>;
  getSnapshot: () => number;
  subscribe: (listener: () => void) => () => void;
  set: (next: SearchStateUpdater<number>, shouldScroll: boolean) => void;
  consumeShouldScroll: () => boolean;
  setMaxIndex: (maxIndex: number) => void;
}

function createSearchSelectionStore(): SearchSelectionStore {
  const [selectedIndex, setSelectedIndex] = createSignal(0);
  let requested = 0;
  let maxIndex = 0;
  let shouldScroll = false;
  const listeners = new Set<() => void>();

  const clamp = (value: number) => Math.max(0, Math.min(value, maxIndex));
  const notify = (nextValue: number) => {
    setSelectedIndex(nextValue);
    listeners.forEach((listener) => listener());
  };

  return {
    selectedIndex,
    getSnapshot: () => clamp(requested),
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    set: (next, scroll) => {
      const current = clamp(requested);
      const resolved = clamp(typeof next === "function" ? next(current) : next);
      shouldScroll = scroll;
      if (resolved === requested && resolved === current) return;
      requested = resolved;
      notify(resolved);
    },
    consumeShouldScroll: () => {
      const current = shouldScroll;
      shouldScroll = false;
      return current;
    },
    setMaxIndex: (nextMax) => {
      const prevClamped = clamp(requested);
      maxIndex = Math.max(0, nextMax);
      const nextClamped = clamp(requested);
      if (prevClamped !== nextClamped) notify(nextClamped);
    },
  };
}

function areProjectOptionsEqual(
  left: readonly SearchProjectOption[],
  right: readonly SearchProjectOption[],
): boolean {
  if (left.length !== right.length) return false;
  for (let index = 0; index < left.length; index += 1) {
    const a = left[index]!;
    const b = right[index]!;
    if (a.key !== b.key || a.label !== b.label || a.count !== b.count) return false;
  }
  return true;
}

/**
 * Owns the committed session-search domain: URL-backed query/filters state, the
 * local-vs-server result engine, keyboard/hover selection state, and result-scroll
 * behaviour. The search control owns its uncommitted input text.
 */
export function useSessionSearch(
  sessionIndexes: Accessor<SessionIndexes>,
  timeWindow: Accessor<AppConfig["window"] | null> = () => null,
  localSessionsPending: Accessor<boolean> = () => false,
) {
  const location = useLocation();
  const navigate = useNavigate();
  const urlSearchState = createMemo(() => readSearchUrlState(new URLSearchParams(location.search)));
  const searchMode = createMemo(() => urlSearchState().active);
  const activeSearchQuery = createMemo(() => urlSearchState().query);
  const searchFilters = createMemo(() => urlSearchState().filters);
  const selectionStore = createSearchSelectionStore();
  const [preservedProjectOptions, setPreservedProjectOptions] = createSignal<SearchProjectOption[]>(
    [],
  );
  const searchResultRefs = new Map<string, HTMLAnchorElement>();

  const writeSearchUrl = (nextState: SearchUrlState, { replace }: { replace: boolean }) => {
    const nextParams = writeSearchUrlState(new URLSearchParams(location.search), nextState);
    const nextSearch = nextParams.toString();
    const currentSearch = location.search.startsWith("?")
      ? location.search.slice(1)
      : location.search;
    if (nextSearch === currentSearch) return;
    const target = `${location.pathname}${nextSearch ? `?${nextSearch}` : ""}${location.hash}`;
    navigate(target, { replace, state: location.state });
  };

  const costMin = createMemo(
    () => COST_RANGE_OPTIONS.find((option) => option.id === searchFilters().costRange)?.costMin,
  );

  const searchRequestOptions = createMemo<SearchRequestOptions>(() => {
    const currentWindow = timeWindow();
    return {
      ...buildSearchRequestOptions(searchFilters(), costMin()),
      from: currentWindow?.from,
      to: currentWindow?.to,
      ...(currentWindow?.days === 0 ? { days: 0 } : {}),
    };
  });

  const usesServerSearch = createMemo(() =>
    computeUsesServerSearch(activeSearchQuery(), searchFilters()),
  );

  const recentSearchResults = createMemo<SearchResult[]>(() =>
    searchMode() && !usesServerSearch()
      ? buildLocalRecentResults(sessionIndexes(), searchFilters(), costMin())
      : EMPTY_SEARCH_RESULTS,
  );

  const serverSearchQuery = useQuery(() => {
    const query = activeSearchQuery();
    const options = searchRequestOptions();
    return {
      queryKey: queryKeys.search(query, options),
      enabled: searchMode() && usesServerSearch(),
      queryFn: async ({ signal }) => {
        const startedAt = performance.now();
        logClientEvent("search.start", { query_length: query.length });
        try {
          const data = await fetchSearchResults(query, options, { signal });
          logClientEvent("search.done", {
            duration_ms: Math.round(performance.now() - startedAt),
            results: data.results.length,
          });
          return data.results;
        } catch (error) {
          if (!signal.aborted) {
            console.error("Failed to load search results:", error);
            logClientEvent("search.error", {
              duration_ms: Math.round(performance.now() - startedAt),
              error_name: error instanceof Error ? error.name : "UnknownError",
            });
          }
          throw error;
        }
      },
    };
  });

  const searchState = createMemo<SearchLoadState>(() => {
    if (!searchMode()) return { status: "idle" };
    if (!usesServerSearch()) {
      return localSessionsPending()
        ? { status: "loading" }
        : { status: "loaded", results: recentSearchResults() };
    }
    if (serverSearchQuery.isPending) return { status: "loading" };
    if (serverSearchQuery.isError) {
      return {
        status: "failed",
        error:
          serverSearchQuery.error instanceof Error
            ? serverSearchQuery.error.message
            : t("Search request failed"),
      };
    }
    return { status: "loaded", results: serverSearchQuery.data ?? EMPTY_SEARCH_RESULTS };
  });

  const searchResults = createMemo(() => {
    const state = searchState();
    return state.status === "loaded" ? state.results : EMPTY_SEARCH_RESULTS;
  });

  const maxSearchIndex = createMemo(() => Math.max(0, searchResults().length - 1));
  createEffect(
    () => maxSearchIndex(),
    (nextMax) => {
      selectionStore.setMaxIndex(nextMax);
    },
  );

  const setSelectedSearchIndex = (next: SearchStateUpdater<number>) => {
    selectionStore.set(next, true);
  };
  const selectSearchIndex = (index: number) => {
    selectionStore.set(index, false);
  };
  const getSelectedSearchIndex = () => selectionStore.getSnapshot();
  const scrollResultIntoView = (result: SearchResult | undefined) => {
    if (!result) return;
    const key = getSessionReferenceKey(result.reference);
    searchResultRefs.get(key)?.scrollIntoView({ block: "nearest" });
  };

  const searchLoading = createMemo(() => searchState().status === "loading");
  const projectOptions = createMemo(() => {
    if (!searchMode()) return EMPTY_PROJECT_OPTIONS;
    const indexes = sessionIndexes();
    return buildSearchProjectOptions({
      usesServerSearch: usesServerSearch(),
      isLoading: searchLoading(),
      results: searchResults(),
      selectedProject: searchFilters().project,
      recentProjectOptions: indexes.projectOptions,
      preservedProjectOptions: preservedProjectOptions(),
      projectDisplayNames: indexes.projectDisplayNames,
    });
  });

  const nextPreservedProjectOptions = createMemo(
    () => {
      if (
        searchMode() &&
        usesServerSearch() &&
        !searchLoading() &&
        !searchFilters().project &&
        searchResults().length > 0
      ) {
        return projectOptions();
      }
      return null;
    },
    {
      equals: (prev, next) =>
        prev === next || (prev !== null && next !== null && areProjectOptionsEqual(prev, next)),
    },
  );

  createEffect(
    () => nextPreservedProjectOptions(),
    (nextOptions) => {
      if (!nextOptions) return;
      setPreservedProjectOptions((prev) =>
        areProjectOptionsEqual(prev, nextOptions) ? prev : nextOptions,
      );
    },
  );

  const openSearch = () => {
    if (searchMode()) return;
    writeSearchUrl({ active: true, query: "", filters: {} }, { replace: false });
  };

  const submitSearch = (query: string) => {
    writeSearchUrl(
      { active: true, query: query.trim(), filters: searchFilters() },
      { replace: searchMode() },
    );
    selectionStore.set(0, false);
  };

  const setSearchFilters = (next: SearchStateUpdater<SearchFilterState>, draftQuery?: string) => {
    const currentFilters = searchFilters();
    const nextFilters = typeof next === "function" ? next(currentFilters) : next;
    if (nextFilters.project !== currentFilters.project) {
      setPreservedProjectOptions(projectOptions());
    }
    const nextQuery = draftQuery !== undefined ? draftQuery.trim() : activeSearchQuery();
    writeSearchUrl(
      { active: true, query: nextQuery, filters: nextFilters },
      { replace: searchMode() },
    );
    selectionStore.set(0, false);
  };

  const closeSearch = () => {
    if (!searchMode()) return;
    writeSearchUrl({ active: false, query: "", filters: {} }, { replace: false });
  };

  const retrySearch = () => {
    void serverSearchQuery.refetch();
  };

  const registerResultRef = (key: string, node: HTMLAnchorElement | null) => {
    if (node) searchResultRefs.set(key, node);
    else searchResultRefs.delete(key);
  };

  const refresh = async () => {
    if (!(searchMode() && usesServerSearch())) return;
    await serverSearchQuery.refetch();
  };

  return {
    get activeSearchQuery(): string {
      return activeSearchQuery();
    },
    get searchMode(): boolean {
      return searchMode();
    },
    get searchFilters(): SearchFilterState {
      return searchFilters();
    },
    get searchState(): SearchLoadState {
      return searchState();
    },
    get searchResults(): SearchResult[] {
      return searchResults();
    },
    get searchLoading(): boolean {
      return searchLoading();
    },
    get projectOptions(): SearchProjectOption[] {
      return projectOptions();
    },
    get projectDisplayNames(): ReadonlyMap<string, string> {
      return sessionIndexes().projectDisplayNames;
    },
    get usesServerSearch(): boolean {
      return usesServerSearch();
    },
    get selectedSearchIndex(): number {
      return selectionStore.selectedIndex();
    },
    selectionStore,
    getSelectedSearchIndex,
    scrollResultIntoView,
    registerResultRef,
    setSearchFilters,
    setSelectedSearchIndex,
    selectSearchIndex,
    openSearch,
    submitSearch,
    closeSearch,
    retrySearch,
    refresh,
  };
}
