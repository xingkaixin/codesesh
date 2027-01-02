import { createMemo, onSettled } from "solid-js";
import type { BookmarkView } from "@codesesh/contract";
import { t } from "../i18n/translate";
import {
  deleteBookmark,
  fetchBookmarks,
  importBookmarks,
  logClientEvent,
  upsertBookmark,
} from "../lib/api";
import { clearLegacyBookmarks, getSessionBookmarkKey, loadLegacyBookmarks } from "../lib/bookmarks";
import { queryKeys } from "../lib/query-keys";
import {
  type QueryClient,
  useMutation,
  useMutationState,
  useQuery,
  useQueryClient,
} from "../lib/solid-query";
import { playSound } from "../lib/sound";

interface ToggleBookmarkVariables {
  bookmark: BookmarkView;
  isBookmarked: boolean;
}

const EMPTY_BOOKMARKS: BookmarkView[] = [];
const BOOKMARK_TOGGLE_MUTATION_KEY = ["bookmarks", "toggle"] as const;
const BOOKMARK_WRITE_SCOPE = { id: "bookmark-writes" };

function toggledBookmarks(
  bookmarks: BookmarkView[],
  bookmark: BookmarkView,
  isBookmarked: boolean,
): BookmarkView[] {
  const key = getSessionBookmarkKey(bookmark.reference);
  if (isBookmarked) {
    return bookmarks.filter((item) => getSessionBookmarkKey(item.reference) !== key);
  }
  return [bookmark, ...bookmarks.filter((item) => getSessionBookmarkKey(item.reference) !== key)];
}

function applyBookmarkToggles(
  bookmarks: BookmarkView[],
  toggles: readonly ToggleBookmarkVariables[],
): BookmarkView[] {
  return toggles.reduce(
    (current, { bookmark, isBookmarked }) => toggledBookmarks(current, bookmark, isBookmarked),
    bookmarks,
  );
}

function getPendingBookmarkToggles(queryClient: QueryClient): ToggleBookmarkVariables[] {
  return queryClient
    .getMutationCache()
    .findAll({
      mutationKey: BOOKMARK_TOGGLE_MUTATION_KEY,
      exact: true,
      status: "pending",
    })
    .map((mutation) => mutation.state.variables as ToggleBookmarkVariables);
}

export function useBookmarks() {
  const queryClient = useQueryClient();
  const bookmarksQuery = useQuery(() => ({
    queryKey: queryKeys.bookmarks,
    queryFn: async ({ signal }) => {
      try {
        return await fetchBookmarks({ signal });
      } catch (error) {
        if (!signal.aborted) console.error("Failed to load bookmarks:", error);
        throw error;
      }
    },
  }));

  const pendingToggles = useMutationState<ToggleBookmarkVariables>(() => ({
    filters: {
      mutationKey: BOOKMARK_TOGGLE_MUTATION_KEY,
      exact: true,
      status: "pending",
    },
    select: (mutation) => mutation.state.variables as ToggleBookmarkVariables,
  }));

  const bookmarks = createMemo(() =>
    applyBookmarkToggles(bookmarksQuery.data?.bookmarks ?? EMPTY_BOOKMARKS, pendingToggles()),
  );

  const setBookmarks = (next: BookmarkView[]) => {
    queryClient.setQueryData(queryKeys.bookmarks, { bookmarks: next });
  };

  const toggleMutation = useMutation(() => ({
    mutationKey: BOOKMARK_TOGGLE_MUTATION_KEY,
    scope: BOOKMARK_WRITE_SCOPE,
    mutationFn: async ({ bookmark, isBookmarked }: ToggleBookmarkVariables) => {
      if (isBookmarked) {
        await deleteBookmark(bookmark.reference);
        return;
      }
      return upsertBookmark(bookmark.reference);
    },
    onMutate: ({ bookmark, isBookmarked }) => {
      playSound(isBookmarked ? "bookmark.remove" : "bookmark.add");
      logClientEvent(isBookmarked ? "bookmark.delete" : "bookmark.add", {
        agent: bookmark.reference.agentName,
        session: bookmark.reference.sessionId,
      });
    },
    onSuccess: async (data, { bookmark, isBookmarked }) => {
      await queryClient.cancelQueries({ queryKey: queryKeys.bookmarks });
      queryClient.setQueryData<{ bookmarks: BookmarkView[] }>(queryKeys.bookmarks, (previous) => ({
        bookmarks: toggledBookmarks(
          previous?.bookmarks ?? EMPTY_BOOKMARKS,
          data ? { ...bookmark, ...data.bookmark } : bookmark,
          isBookmarked,
        ),
      }));
    },
    onError: (error) => {
      console.error("Failed to toggle bookmark:", error);
    },
    onSettled: () => {
      if (
        queryClient.isMutating({
          mutationKey: BOOKMARK_TOGGLE_MUTATION_KEY,
          exact: true,
        }) !== 1
      ) {
        return;
      }
      return queryClient.invalidateQueries({ queryKey: queryKeys.bookmarks });
    },
  }));

  const migrateMutation = useMutation(() => ({
    scope: BOOKMARK_WRITE_SCOPE,
    mutationFn: importBookmarks,
  }));

  onSettled(() => {
    const legacy = loadLegacyBookmarks();
    if (legacy.length === 0) return;
    void queryClient.cancelQueries({ queryKey: queryKeys.bookmarks });
    void migrateMutation
      .mutate(legacy, {
        onSuccess: (data) => {
          setBookmarks(data.bookmarks);
          clearLegacyBookmarks();
        },
        onError: (error) => console.error("Failed to migrate legacy bookmarks:", error),
      })
      .catch(() => undefined);
  });

  const bookmarkKeySet = createMemo(
    () => new Set(bookmarks().map((bookmark) => getSessionBookmarkKey(bookmark.reference))),
  );

  const isSessionBookmarked = (
    agentKey: string,
    sessionId: string,
    sourceNodeId?: string,
  ): boolean =>
    bookmarkKeySet().has(getSessionBookmarkKey({ agentName: agentKey, sessionId, sourceNodeId }));

  const toggleBookmark = (bookmark: BookmarkView, options?: { onError?: () => void }) => {
    const confirmed =
      queryClient.getQueryData<{ bookmarks: BookmarkView[] }>(queryKeys.bookmarks)?.bookmarks ??
      EMPTY_BOOKMARKS;
    const current = applyBookmarkToggles(confirmed, getPendingBookmarkToggles(queryClient));
    const key = getSessionBookmarkKey(bookmark.reference);
    void toggleMutation
      .mutate(
        {
          bookmark,
          isBookmarked: current.some((item) => getSessionBookmarkKey(item.reference) === key),
        },
        options?.onError ? { onError: () => options.onError?.() } : undefined,
      )
      .catch(() => undefined);
  };

  const refresh = async () => {
    await bookmarksQuery.refetch();
  };

  return {
    get bookmarkedSessions(): BookmarkView[] {
      return bookmarks();
    },
    get bookmarkKeySet(): ReadonlySet<string> {
      return bookmarkKeySet();
    },
    get loading(): boolean {
      return bookmarksQuery.isPending;
    },
    get error(): string | null {
      return bookmarksQuery.isError
        ? bookmarksQuery.error instanceof Error
          ? bookmarksQuery.error.message
          : t("Unable to load bookmarks.")
        : null;
    },
    isSessionBookmarked,
    toggleBookmark,
    refresh,
  };
}
