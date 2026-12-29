import { createMemo, createSignal, type Accessor } from "solid-js";
import type { SessionDetail } from "@codesesh/contract";
import { t } from "../i18n/translate";
import {
  ApiRequestError,
  fetchSessionData,
  getSessionDetailMessageOffset,
  logClientEvent,
  setSessionDetailMessageOffset,
} from "../lib/api";
import { queryKeys } from "../lib/query-keys";
import { useQuery, useQueryClient } from "../lib/solid-query";
import type { ViewState } from "../lib/view-state";

export interface SessionMessagePaging {
  loading: boolean;
  failed: boolean;
  hasMoreAfter?: boolean;
  hasEarlier?: boolean;
  loadMore: () => void;
  loadToTarget?: (targetMessageIndex: number) => void;
  loadFromBeginning?: () => void;
}

export type SessionDetailError = { kind: "missing" } | { kind: "load-failed"; message: string };

export type SessionDetailPhase =
  | { kind: "loading" }
  | SessionDetailError
  | { kind: "ready"; session: SessionDetail; messagePaging?: SessionMessagePaging };

interface PageRequest {
  base: SessionDetail;
  failed: boolean;
}

function getSessionDetailError(error: unknown): SessionDetailError {
  if (error instanceof ApiRequestError && error.status === 404) return { kind: "missing" };
  return {
    kind: "load-failed",
    message: error instanceof Error ? error.message : t("Unable to load this session."),
  };
}

function mergeSessionDetailUpdate(
  previous: SessionDetail | undefined,
  next: SessionDetail,
): SessionDetail {
  if (next.message_update !== "append" || !previous?.message_cursor) return next;
  const merged: SessionDetail = { ...next, messages: [...previous.messages, ...next.messages] };
  const previousOffset = getSessionDetailMessageOffset(previous);
  if (previousOffset > 0) setSessionDetailMessageOffset(merged, previousOffset);
  return merged;
}

function sessionRoute(viewState: ViewState) {
  if (viewState.mode !== "session") return null;
  return {
    agent: viewState.activeAgentKey,
    sessionId: viewState.activeSessionId,
    sourceNodeId: viewState.sourceNodeId,
  };
}

function createOperationId(): string {
  const generated = globalThis.crypto?.randomUUID?.();
  if (generated) return generated;
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (token) => {
    const value = Math.floor(Math.random() * 16);
    return (token === "x" ? value : (value & 0x3) | 0x8).toString(16);
  });
}

export function useSessionDetail(
  viewState: Accessor<ViewState>,
  initialTargetMessageIndex: Accessor<number | undefined> = () => undefined,
) {
  const queryClient = useQueryClient();
  const route = createMemo(() => sessionRoute(viewState()));
  const queryKey = createMemo(() => {
    const currentRoute = route();
    return queryKeys.sessionDetail(
      currentRoute?.agent ?? "",
      currentRoute?.sessionId ?? "",
      currentRoute?.sourceNodeId,
    );
  });

  let pendingTarget: number | null = null;
  let resetToStart = false;

  const query = useQuery(() => {
    const currentRoute = route();
    const currentQueryKey = queryKey();
    const currentInitialTarget = initialTargetMessageIndex();
    return {
      queryKey: currentQueryKey,
      enabled: currentRoute !== null,
      staleTime: Infinity,
      // Avoid TanStack Query's recursive replaceEqualDeep over multi-MB transcripts.
      structuralSharing: false,
      queryFn: async ({ signal }) => {
        if (!currentRoute) throw new Error("Session route is required");
        const operationId = createOperationId();
        const requestKey = `${currentRoute.agent}/${currentRoute.sessionId}`;
        const startedAt = performance.now();
        const previous = queryClient.getQueryData<SessionDetail>(currentQueryKey);
        const trigger = previous ? "refresh" : "route";
        const explicitTarget = pendingTarget;
        const shouldResetToStart = resetToStart;
        pendingTarget = null;
        resetToStart = false;
        const messageTarget =
          explicitTarget ??
          (!previous && currentInitialTarget != null ? currentInitialTarget : undefined);
        const messageCursor = shouldResetToStart ? undefined : previous?.message_cursor;
        let didLogCancellation = false;
        const logCancellation = () => {
          if (didLogCancellation) return;
          didLogCancellation = true;
          logClientEvent("session.open.cancel", {
            operation_id: operationId,
            request_key: requestKey,
            reason: "query-cancelled",
          });
        };
        signal.addEventListener("abort", logCancellation, { once: true });
        logClientEvent("session.open.start", {
          operation_id: operationId,
          request_key: requestKey,
          trigger,
          agent: currentRoute.agent,
          session: currentRoute.sessionId,
        });

        try {
          const response = await fetchSessionData(currentRoute.agent, currentRoute.sessionId, {
            signal,
            ...(currentRoute.sourceNodeId ? { sourceNodeId: currentRoute.sourceNodeId } : {}),
            messageCursor,
            messageLimit: 200,
            ...(messageTarget != null ? { messageTarget } : {}),
            operationId,
          });
          const data = shouldResetToStart ? response : mergeSessionDetailUpdate(previous, response);
          if (signal.aborted) throw new DOMException("Aborted", "AbortError");
          logClientEvent("session.open.done", {
            operation_id: operationId,
            request_key: requestKey,
            trigger,
            agent: currentRoute.agent,
            session: currentRoute.sessionId,
            duration_ms: Math.round(performance.now() - startedAt),
            messages: data.messages.length,
          });
          return data;
        } catch (error) {
          if (signal.aborted) {
            logCancellation();
            throw error;
          }
          logClientEvent("session.open.error", {
            operation_id: operationId,
            request_key: requestKey,
            trigger,
            agent: currentRoute.agent,
            session: currentRoute.sessionId,
            duration_ms: Math.round(performance.now() - startedAt),
            error_name: error instanceof Error ? error.name : "UnknownError",
            error_status: error instanceof ApiRequestError ? error.status : undefined,
          });
          throw error;
        } finally {
          signal.removeEventListener("abort", logCancellation);
        }
      },
    };
  });

  const refresh = async () => {
    if (!route()) return;
    await query.refetch({ cancelRefetch: true });
  };

  const [pageRequest, setPageRequest] = createSignal<PageRequest | null>(null);
  const runPageRefetch = (base: SessionDetail) => {
    setPageRequest({ base, failed: false });
    void query.refetch({ cancelRefetch: false }).then((result) => {
      setPageRequest((current) => {
        if (current?.base !== base) return current;
        return result.isError ? { base, failed: true } : null;
      });
    });
  };
  const loadMore = () => {
    const data = query.data;
    if (!data) return;
    pendingTarget = null;
    resetToStart = false;
    runPageRefetch(data);
  };
  const loadToTarget = (targetMessageIndex: number) => {
    const data = query.data;
    if (!data) return;
    pendingTarget = targetMessageIndex;
    resetToStart = false;
    runPageRefetch(data);
  };
  const loadFromBeginning = () => {
    const data = query.data;
    if (!data) return;
    pendingTarget = null;
    resetToStart = true;
    runPageRefetch(data);
  };

  const phase = createMemo<SessionDetailPhase>(() => {
    const data = query.data;
    if (data) {
      // A page request is tied to the data it extends; any newer data supersedes it.
      const currentPageRequest = pageRequest();
      const page = currentPageRequest?.base === data ? currentPageRequest : null;
      const messageOffset = getSessionDetailMessageOffset(data);
      const loadedEnd = messageOffset + data.messages.length;
      const total = data.message_total ?? loadedEnd;
      const hasMoreAfter = loadedEnd < total;
      const hasEarlier = messageOffset > 0;
      const partial = hasMoreAfter || hasEarlier;
      return {
        kind: "ready",
        session: data,
        ...(partial && {
          messagePaging: {
            loading: page !== null && !page.failed,
            failed: page?.failed ?? false,
            hasMoreAfter,
            hasEarlier,
            loadMore,
            loadToTarget,
            loadFromBeginning,
          },
        }),
      };
    }
    if (query.isError) return getSessionDetailError(query.error);
    return { kind: "loading" };
  });

  return {
    get phase(): SessionDetailPhase {
      return phase();
    },
    refresh,
  };
}
