import { t } from "../i18n/translate";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";
import type { SessionDetail } from "@codesesh/contract";
import {
  ApiRequestError,
  fetchSessionData,
  getSessionDetailMessageOffset,
  logClientEvent,
  setSessionDetailMessageOffset,
} from "../lib/api";
import { queryKeys } from "../lib/query-keys";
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

export function useSessionDetail(viewState: ViewState, initialTargetMessageIndex?: number) {
  const queryClient = useQueryClient();
  const route = sessionRoute(viewState);
  const queryKey = queryKeys.sessionDetail(
    route?.agent ?? "",
    route?.sessionId ?? "",
    route?.sourceNodeId,
  );
  const pendingTargetRef = useRef<number | null>(null);
  const resetToStartRef = useRef(false);
  const query = useQuery({
    queryKey,
    enabled: route !== null,
    staleTime: Infinity,
    // Avoid TanStack Query's recursive replaceEqualDeep over multi-MB transcripts.
    structuralSharing: false,
    queryFn: async ({ signal }) => {
      if (!route) throw new Error("Session route is required");
      const operationId = createOperationId();
      const requestKey = `${route.agent}/${route.sessionId}`;
      const startedAt = performance.now();
      const previous = queryClient.getQueryData<SessionDetail>(queryKey);
      const trigger = previous ? "refresh" : "route";
      const explicitTarget = pendingTargetRef.current;
      const resetToStart = resetToStartRef.current;
      pendingTargetRef.current = null;
      resetToStartRef.current = false;
      const messageTarget =
        explicitTarget ??
        (!previous && initialTargetMessageIndex != null ? initialTargetMessageIndex : undefined);
      const messageCursor = resetToStart ? undefined : previous?.message_cursor;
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
        agent: route.agent,
        session: route.sessionId,
      });

      try {
        const response = await fetchSessionData(route.agent, route.sessionId, {
          signal,
          ...(route.sourceNodeId ? { sourceNodeId: route.sourceNodeId } : {}),
          messageCursor,
          messageLimit: 200,
          ...(messageTarget != null ? { messageTarget } : {}),
          operationId,
        });
        const data = resetToStart ? response : mergeSessionDetailUpdate(previous, response);
        if (signal.aborted) throw new DOMException("Aborted", "AbortError");
        logClientEvent("session.open.done", {
          operation_id: operationId,
          request_key: requestKey,
          trigger,
          agent: route.agent,
          session: route.sessionId,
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
          agent: route.agent,
          session: route.sessionId,
          duration_ms: Math.round(performance.now() - startedAt),
          error_name: error instanceof Error ? error.name : "UnknownError",
          error_status: error instanceof ApiRequestError ? error.status : undefined,
        });
        throw error;
      } finally {
        signal.removeEventListener("abort", logCancellation);
      }
    },
  });

  const refresh = useCallback(async () => {
    if (!route) return;
    await query.refetch({ cancelRefetch: true });
  }, [query, route]);

  const { data, error, isError, refetch } = query;
  const [pageRequest, setPageRequest] = useState<PageRequest | null>(null);
  const runPageRefetch = useCallback(
    (base: SessionDetail) => {
      setPageRequest({ base, failed: false });
      void refetch({ cancelRefetch: false }).then((result) => {
        setPageRequest((current) => {
          if (current?.base !== base) return current;
          return result.isError ? { base, failed: true } : null;
        });
      });
    },
    [refetch],
  );
  const loadMore = useCallback(() => {
    if (!data) return;
    pendingTargetRef.current = null;
    resetToStartRef.current = false;
    runPageRefetch(data);
  }, [data, runPageRefetch]);
  const loadToTarget = useCallback(
    (targetMessageIndex: number) => {
      if (!data) return;
      pendingTargetRef.current = targetMessageIndex;
      resetToStartRef.current = false;
      runPageRefetch(data);
    },
    [data, runPageRefetch],
  );
  const loadFromBeginning = useCallback(() => {
    if (!data) return;
    pendingTargetRef.current = null;
    resetToStartRef.current = true;
    runPageRefetch(data);
  }, [data, runPageRefetch]);

  // A page request is tied to the data it extends; any newer data supersedes it.
  const page = pageRequest?.base === data ? pageRequest : null;
  let phase: SessionDetailPhase;
  if (data) {
    const messageOffset = getSessionDetailMessageOffset(data);
    const loadedEnd = messageOffset + data.messages.length;
    const total = data.message_total ?? loadedEnd;
    const hasMoreAfter = loadedEnd < total;
    const hasEarlier = messageOffset > 0;
    const partial = hasMoreAfter || hasEarlier;
    phase = {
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
  } else if (isError) {
    phase = getSessionDetailError(error);
  } else {
    phase = { kind: "loading" };
  }

  return { phase, refresh };
}
