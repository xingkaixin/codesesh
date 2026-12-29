import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import type { ApiProjectGroup, AppConfig } from "@codesesh/contract";
import { t } from "../i18n/translate";
import { ApiRequestError, fetchProject, fetchProjects, type ProjectSort } from "../lib/api";
import { getProjectIdentityKey, type ProjectRouteIdentity } from "../lib/projects";
import { queryKeys } from "../lib/query-keys";
import { useQuery, useQueryClient } from "../lib/solid-query";

const PROJECT_QUERY_STALE_TIME_MS = 2_000;
const EMPTY_CURSORS: string[] = [];

export interface ProjectPageLocation {
  cursor?: string;
  pageNumber: number;
  previousCursors?: string[];
}

export interface ProjectPaginationControl extends Partial<ProjectPageLocation> {
  onNavigate: (next: ProjectPageLocation, options?: { replace?: boolean }) => void;
}

function windowKey(window: AppConfig["window"] | null): string {
  if (!window) return "unavailable";
  return `${window.days ?? ""}:${window.from ?? ""}:${window.to ?? ""}`;
}

export function useProjectPagination(
  window: Accessor<AppConfig["window"] | null>,
  sourceNodeId: Accessor<string | undefined> = () => undefined,
  sort: Accessor<ProjectSort> = () => "latest",
  control?: Accessor<ProjectPaginationControl | undefined>,
) {
  const key = createMemo(() => `${windowKey(window())}:${sourceNodeId() ?? ""}:${sort()}`);
  const [navigation, setNavigation] = createSignal<{ key: string; cursors: string[] }>({
    key: "",
    cursors: [],
  });
  const cursors = createMemo(() => {
    const current = navigation();
    return current.key === key() ? current.cursors : EMPTY_CURSORS;
  });
  const cursor = createMemo(() => {
    const currentControl = control?.();
    return currentControl ? currentControl.cursor : cursors().at(-1);
  });
  const pageNumber = createMemo(() => {
    const currentControl = control?.();
    const currentCursor = cursor();
    return currentControl
      ? currentCursor
        ? Math.max(2, currentControl.pageNumber ?? 2)
        : 1
      : cursors().length + 1;
  });

  const queryClient = useQueryClient();
  const query = useQuery(() => {
    const currentWindow = window();
    const currentCursor = cursor();
    const currentSourceNodeId = sourceNodeId();
    const currentSort = sort();
    return {
      queryKey: queryKeys.projectPage(
        currentWindow ?? {},
        currentCursor,
        currentSourceNodeId,
        currentSort,
      ),
      queryFn: ({ signal }) =>
        fetchProjects(currentWindow ?? undefined, {
          cursor: currentCursor,
          signal,
          sourceNodeId: currentSourceNodeId,
          sort: currentSort,
        }),
      enabled: currentWindow != null,
      staleTime: PROJECT_QUERY_STALE_TIME_MS,
      retry: false,
    };
  });

  const staleCursor = createMemo(
    () =>
      Boolean(cursor()) &&
      query.error instanceof ApiRequestError &&
      (query.error.status === 409 || query.error.status === 400),
  );

  const staleRecovery = createMemo(
    () => {
      if (!staleCursor()) return null;
      return {
        window: window(),
        cursor: cursor(),
        key: key(),
        sourceNodeId: sourceNodeId(),
        sort: sort(),
        onNavigate: control?.()?.onNavigate,
      };
    },
    {
      equals: (prev, next) =>
        prev === next ||
        (prev !== null &&
          next !== null &&
          prev.key === next.key &&
          prev.cursor === next.cursor &&
          prev.onNavigate === next.onNavigate),
    },
  );

  createEffect(
    () => staleRecovery(),
    (recovery) => {
      if (!recovery) return;
      let cancelled = false;
      void queryClient
        .invalidateQueries(
          {
            queryKey: queryKeys.projectPage(
              recovery.window ?? {},
              undefined,
              recovery.sourceNodeId,
              recovery.sort,
            ),
            exact: true,
          },
          { cancelRefetch: true },
        )
        .then(() => {
          if (cancelled) return;
          if (recovery.onNavigate) {
            recovery.onNavigate({ cursor: undefined, pageNumber: 1 }, { replace: true });
          } else {
            setNavigation((current) =>
              current.key === recovery.key && current.cursors.at(-1) === recovery.cursor
                ? { key: recovery.key, cursors: [] }
                : current,
            );
          }
        });
      return () => {
        cancelled = true;
      };
    },
  );

  const next = () => {
    const nextCursor = query.data?.nextCursor;
    if (!nextCursor || query.isPlaceholderData) return;
    const currentControl = control?.();
    const currentCursor = cursor();
    if (currentControl) {
      const previousCursors = currentControl.previousCursors ?? EMPTY_CURSORS;
      currentControl.onNavigate({
        cursor: nextCursor,
        pageNumber: pageNumber() + 1,
        previousCursors: currentCursor ? [...previousCursors, currentCursor] : [],
      });
    } else {
      setNavigation({ key: key(), cursors: [...cursors(), nextCursor] });
    }
  };

  const previous = () => {
    const currentControl = control?.();
    if (currentControl) {
      const previousCursors = currentControl.previousCursors ?? EMPTY_CURSORS;
      const previousCursor = previousCursors.at(-1);
      currentControl.onNavigate({
        cursor: previousCursor,
        pageNumber: previousCursor ? pageNumber() - 1 : 1,
        previousCursors: previousCursors.slice(0, -1),
      });
    } else {
      setNavigation({ key: key(), cursors: cursors().slice(0, -1) });
    }
  };

  const retry = async () => {
    await query.refetch();
  };

  return {
    get page() {
      return query.data ?? null;
    },
    get pageNumber(): number {
      return pageNumber();
    },
    get loading(): boolean {
      return staleCursor() || query.isPending || query.isPlaceholderData;
    },
    get error(): string | null {
      return staleCursor()
        ? null
        : query.isError && query.error instanceof Error
          ? query.error.message
          : query.isError
            ? t("Unable to load projects.")
            : null;
    },
    get canPrevious(): boolean {
      return pageNumber() > 1 && !staleCursor() && !query.isPlaceholderData;
    },
    get canNext(): boolean {
      return Boolean(query.data?.nextCursor) && !staleCursor() && !query.isPlaceholderData;
    },
    next,
    previous,
    retry,
  };
}

export function useProjectLookup(
  window: Accessor<AppConfig["window"] | null>,
  identity: Accessor<ProjectRouteIdentity | null>,
  projects: Accessor<ApiProjectGroup[]>,
  sourceNodeId: Accessor<string | undefined> = () => undefined,
) {
  const localProject = createMemo(() => {
    const currentIdentity = identity();
    if (!currentIdentity) return null;
    const identityKey = getProjectIdentityKey(currentIdentity);
    return (
      projects().find(
        (project) =>
          getProjectIdentityKey({ kind: project.identityKind, key: project.identityKey }) ===
          identityKey,
      ) ?? null
    );
  });

  const query = useQuery(() => {
    const currentWindow = window();
    const currentIdentity = identity();
    const currentSourceNodeId = sourceNodeId();
    const currentLocalProject = localProject();
    return {
      queryKey: queryKeys.projectDetail(
        currentWindow ?? {},
        currentIdentity ?? { kind: "path", key: "" },
        currentSourceNodeId,
      ),
      queryFn: ({ signal }) =>
        fetchProject(currentWindow!, currentIdentity!, {
          signal,
          sourceNodeId: currentSourceNodeId,
        }),
      enabled: currentWindow != null && currentIdentity != null && currentLocalProject == null,
      staleTime: PROJECT_QUERY_STALE_TIME_MS,
      retry: false,
    };
  });

  return {
    get project(): ApiProjectGroup | null {
      return localProject() ?? query.data ?? null;
    },
    get loading(): boolean {
      return query.isPending && window() != null && identity() != null && localProject() == null;
    },
    get error(): string | null {
      return query.isError && query.error instanceof Error
        ? query.error.message
        : query.isError
          ? t("Unable to load project.")
          : null;
    },
    retry: () => query.refetch(),
  };
}
