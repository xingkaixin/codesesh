import { t } from "../i18n/translate";
import { QueryClientContext, type QueryClient } from "@tanstack/react-query";
import { useCallback, useContext, useEffect, useRef, useState } from "react";
import type { SessionDetail, SessionHead } from "@codesesh/contract";
import { fetchSessionData, logClientEvent } from "../lib/api";
import { writeToClipboard } from "../lib/clipboard";
import { downloadTextFile } from "../lib/download";
import { queryKeys } from "../lib/query-keys";
import { pruneSessionDetailCache } from "../lib/session-detail-cache";
import {
  buildMultiSessionMarkdownFilename,
  buildSessionMarkdownFilename,
  formatSessionAsMarkdown,
  joinSessionMarkdownDocuments,
} from "../lib/session-markdown";
import { playSound } from "../lib/sound";

const COPY_NOTICE_DURATION_MS = 2_500;
const BATCH_FETCH_CONCURRENCY = 4;

interface CopyNotice {
  message: string;
  values?: readonly (string | number)[];
}

function isCompleteSessionDetail(session: SessionHead | SessionDetail): session is SessionDetail {
  if (!("messages" in session) || !Array.isArray(session.messages)) return false;
  return session.messages.length >= (session.message_total ?? session.messages.length);
}

async function resolveCompleteSessionDetail(
  queryClient: QueryClient | undefined,
  sessionHead: SessionHead | SessionDetail,
): Promise<SessionDetail> {
  if (isCompleteSessionDetail(sessionHead)) return sessionHead;
  const { agentName, sessionId, sourceNodeId } = sessionHead.reference;
  let detail = queryClient
    ? await queryClient.fetchQuery({
        queryKey: queryKeys.sessionDetail(agentName, sessionId, sourceNodeId),
        queryFn: ({ signal }) =>
          fetchSessionData(agentName, sessionId, {
            signal,
            ...(sourceNodeId ? { sourceNodeId } : {}),
          }),
        staleTime: Infinity,
      })
    : await fetchSessionData(agentName, sessionId, sourceNodeId ? { sourceNodeId } : {});
  if (detail.messages.length < (detail.message_total ?? detail.messages.length)) {
    detail = await fetchSessionData(agentName, sessionId, { sourceNodeId });
  }
  return detail;
}

/**
 * Resolves a complete session detail for batch export without inserting new
 * transcripts into TanStack Query cache (respecting session-detail-cache.ts
 * retention bounds). Already-cached complete transcripts are reused read-only.
 */
async function fetchCompleteSessionDetailForBatch(
  queryClient: QueryClient | undefined,
  sessionHead: SessionHead | SessionDetail,
  signal: AbortSignal,
): Promise<SessionDetail> {
  if (isCompleteSessionDetail(sessionHead)) return sessionHead;
  const { agentName, sessionId, sourceNodeId } = sessionHead.reference;
  const cached = queryClient?.getQueryData<SessionDetail>(
    queryKeys.sessionDetail(agentName, sessionId, sourceNodeId),
  );
  if (cached && isCompleteSessionDetail(cached)) return cached;
  return fetchSessionData(agentName, sessionId, {
    signal,
    ...(sourceNodeId ? { sourceNodeId } : {}),
  });
}

async function fetchBatchSessionsAsMarkdown(
  queryClient: QueryClient | undefined,
  sessions: readonly (SessionHead | SessionDetail)[],
  controller: AbortController,
): Promise<string> {
  const { signal } = controller;
  const documents = Array.from<string>({ length: sessions.length });
  let nextIndex = 0;

  async function worker(): Promise<void> {
    try {
      while (!signal.aborted) {
        const index = nextIndex;
        nextIndex += 1;
        const sessionHead = sessions[index];
        if (!sessionHead) return;
        const detail = await fetchCompleteSessionDetailForBatch(queryClient, sessionHead, signal);
        signal.throwIfAborted();
        documents[index] = formatSessionAsMarkdown(detail);
      }
    } catch (error) {
      controller.abort();
      throw error;
    }
  }

  const workerCount = Math.min(BATCH_FETCH_CONCURRENCY, sessions.length);
  await Promise.all(Array.from({ length: workerCount }, () => worker()));
  signal.throwIfAborted();
  return joinSessionMarkdownDocuments(documents);
}

async function writeMarkdownToClipboard(markdownPromise: Promise<string>): Promise<boolean> {
  // Prevent unhandled rejections if the ClipboardItem path fails before fallback await.
  void markdownPromise.catch(() => {});

  let copied = false;
  // Bind the clipboard write synchronously to the user gesture via a Promise<Blob>
  // so Safari and Firefox keep transient activation while extra pages load.
  if (
    typeof navigator !== "undefined" &&
    typeof ClipboardItem !== "undefined" &&
    typeof navigator.clipboard?.write === "function"
  ) {
    try {
      const blobPromise = markdownPromise.then(
        (markdown) => new Blob([markdown], { type: "text/plain" }),
      );
      await navigator.clipboard.write([new ClipboardItem({ "text/plain": blobPromise })]);
      await markdownPromise;
      copied = true;
      playSound("copy.confirm");
    } catch {
      // Fall through to writeToClipboard below if ClipboardItem/write is unsupported or rejected.
    }
  }

  if (!copied) {
    const markdown = await markdownPromise;
    copied = await writeToClipboard(markdown);
  }

  return copied;
}

export function useCopySessionAsMarkdown() {
  const queryClient = useContext(QueryClientContext);
  const [notice, setNotice] = useState<CopyNotice | null>(null);
  const [pendingCopies, setPendingCopies] = useState(0);
  const [pendingDownloads, setPendingDownloads] = useState(0);
  const activeControllersRef = useRef<Set<AbortController>>(new Set());
  const unmountedRef = useRef(false);

  useEffect(() => {
    unmountedRef.current = false;
    const controllers = activeControllersRef.current;
    return () => {
      unmountedRef.current = true;
      for (const controller of controllers) {
        controller.abort();
      }
      controllers.clear();
    };
  }, []);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), COPY_NOTICE_DURATION_MS);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const copySessionAsMarkdown = useCallback(
    async (sessionHead: SessionHead | SessionDetail) => {
      const { agentName, sessionId } = sessionHead.reference;
      setPendingCopies((count) => count + 1);
      try {
        const markdownPromise = (async () => {
          const detail = await resolveCompleteSessionDetail(queryClient, sessionHead);
          return formatSessionAsMarkdown(detail);
        })();

        const copied = await writeMarkdownToClipboard(markdownPromise);
        if (!copied) throw new Error("Clipboard write failed");
        setNotice({ message: "Session copied as Markdown." });
        logClientEvent("session.markdown_copy.done", { agent: agentName, session: sessionId });
      } catch (error) {
        playSound("feedback.error");
        setNotice({ message: "Couldn’t copy session as Markdown." });
        logClientEvent("session.markdown_copy.error", {
          agent: agentName,
          session: sessionId,
          error_name: error instanceof Error ? error.name : "UnknownError",
        });
      } finally {
        setPendingCopies((count) => Math.max(0, count - 1));
        if (queryClient) pruneSessionDetailCache(queryClient);
      }
    },
    [queryClient],
  );

  const downloadSessionAsMarkdown = useCallback(
    async (sessionHead: SessionHead | SessionDetail) => {
      const { agentName, sessionId } = sessionHead.reference;
      setPendingDownloads((count) => count + 1);
      try {
        const detail = await resolveCompleteSessionDetail(queryClient, sessionHead);
        const markdown = formatSessionAsMarkdown(detail);
        const filename = buildSessionMarkdownFilename(detail);
        const downloaded = downloadTextFile(filename, markdown);
        if (!downloaded) throw new Error("Markdown download failed");
        playSound("action.success");
        setNotice({ message: "Session downloaded as Markdown." });
        logClientEvent("session.markdown_download.done", { agent: agentName, session: sessionId });
      } catch (error) {
        setNotice({ message: "Couldn’t download session as Markdown." });
        logClientEvent("session.markdown_download.error", {
          agent: agentName,
          session: sessionId,
          error_name: error instanceof Error ? error.name : "UnknownError",
        });
      } finally {
        setPendingDownloads((count) => Math.max(0, count - 1));
        if (queryClient) pruneSessionDetailCache(queryClient);
      }
    },
    [queryClient],
  );

  const copySessionsAsMarkdown = useCallback(
    async (sessions: readonly (SessionHead | SessionDetail)[]) => {
      const [first] = sessions;
      if (!first) return;
      if (sessions.length === 1) {
        await copySessionAsMarkdown(first);
        return;
      }
      const controller = new AbortController();
      activeControllersRef.current.add(controller);
      setPendingCopies((count) => count + 1);
      try {
        const markdownPromise = fetchBatchSessionsAsMarkdown(queryClient, sessions, controller);

        const copied = await writeMarkdownToClipboard(markdownPromise);
        if (!copied) throw new Error("Clipboard write failed");
        if (!unmountedRef.current) {
          setNotice({
            message: "{0} sessions copied as Markdown.",
            values: [sessions.length],
          });
        }
        logClientEvent("session.markdown_copy_batch.done", { sessions: sessions.length });
      } catch (error) {
        controller.abort();
        if (!unmountedRef.current) {
          playSound("feedback.error");
          setNotice({ message: "Couldn’t copy selected sessions as Markdown." });
        }
        logClientEvent("session.markdown_copy_batch.error", {
          sessions: sessions.length,
          error_name: error instanceof Error ? error.name : "UnknownError",
        });
      } finally {
        activeControllersRef.current.delete(controller);
        if (!unmountedRef.current) {
          setPendingCopies((count) => Math.max(0, count - 1));
        }
      }
    },
    [copySessionAsMarkdown, queryClient],
  );

  const downloadSessionsAsMarkdown = useCallback(
    async (sessions: readonly (SessionHead | SessionDetail)[], label?: string) => {
      const [first] = sessions;
      if (!first) return;
      if (sessions.length === 1) {
        await downloadSessionAsMarkdown(first);
        return;
      }
      const controller = new AbortController();
      activeControllersRef.current.add(controller);
      setPendingDownloads((count) => count + 1);
      try {
        const markdown = await fetchBatchSessionsAsMarkdown(queryClient, sessions, controller);
        const filename = buildMultiSessionMarkdownFilename(sessions, label);
        const downloaded = downloadTextFile(filename, markdown);
        if (!downloaded) throw new Error("Markdown download failed");
        if (!unmountedRef.current) {
          playSound("action.success");
          setNotice({
            message: "{0} sessions downloaded as Markdown.",
            values: [sessions.length],
          });
        }
        logClientEvent("session.markdown_download_batch.done", { sessions: sessions.length });
      } catch (error) {
        controller.abort();
        if (!unmountedRef.current) {
          playSound("feedback.error");
          setNotice({ message: "Couldn’t download selected sessions as Markdown." });
        }
        logClientEvent("session.markdown_download_batch.error", {
          sessions: sessions.length,
          error_name: error instanceof Error ? error.name : "UnknownError",
        });
      } finally {
        activeControllersRef.current.delete(controller);
        if (!unmountedRef.current) {
          setPendingDownloads((count) => Math.max(0, count - 1));
        }
      }
    },
    [downloadSessionAsMarkdown, queryClient],
  );

  return {
    copySessionAsMarkdown,
    downloadSessionAsMarkdown,
    copySessionsAsMarkdown,
    downloadSessionsAsMarkdown,
    isCopying: pendingCopies > 0,
    isDownloading: pendingDownloads > 0,
    sessionCopyNotice: notice ? t(notice.message, notice.values) : null,
  };
}
