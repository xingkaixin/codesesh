import { useLocale } from "../../hooks/useLocale";
import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { AgentInfo, SessionHead } from "@codesesh/contract";
import { formatTokens } from "../../lib/format";
import type { FilteredSessionMessage } from "./toc";
import { MessageItem } from "./MessageRendering";
import { HeightIndex } from "./height-index";
import { useTranscriptScroll } from "./useTranscriptScroll";
import {
  findScrollParent,
  getElementTop,
  getScrollTop,
  getViewportHeight,
  isWindowScrollParent,
  scrollParentTo,
  type ScrollParent,
} from "./scroll-behavior";
import {
  TimelineAnchorRegistryProvider,
  type TimelineAnchorRegistry,
} from "./TimelineAnchorRegistry";

const MESSAGE_LIST_GAP_PX = 32;
export const VIRTUALIZED_MESSAGE_THRESHOLD = 80;
const VIRTUALIZED_MESSAGE_ESTIMATE_PX = 280;
const VIRTUALIZED_MESSAGE_OVERSCAN = 4;

export interface MessageListHandle {
  scrollToIndex: (index: number) => void;
  captureAnchor: () => void;
}

interface MessageListProps {
  messages: FilteredSessionMessage[];
  sessionAgentKey: string;
  agent?: AgentInfo;
  baseDirectory: string;
  highlightQuery?: string;
  childSessionById?: ReadonlyMap<string, SessionHead>;
  apiRef: { current: MessageListHandle | null };
  anchorRegistry: TimelineAnchorRegistry;
  followTail?: boolean;
}

export const MessageList = memo(function MessageList({
  messages,
  sessionAgentKey,
  agent,
  baseDirectory,
  highlightQuery,
  childSessionById,
  apiRef,
  anchorRegistry,
  followTail = true,
}: MessageListProps) {
  useLocale();

  const [measurementVersion, setMeasurementVersion] = useState(0);
  const { containerRef: transcriptRef, captureAnchor } = useTranscriptScroll(
    messages,
    followTail,
    measurementVersion,
  );
  const commitMeasurements = useCallback(() => {
    const anchor = captureAnchor();
    setMeasurementVersion((version) => version + 1);
    return anchor;
  }, [captureAnchor]);
  const shouldVirtualize = messages.length > VIRTUALIZED_MESSAGE_THRESHOLD;

  useEffect(() => {
    if (shouldVirtualize) return;
    apiRef.current = { scrollToIndex: () => {}, captureAnchor };
    return () => {
      apiRef.current = null;
    };
  }, [apiRef, shouldVirtualize, captureAnchor]);

  return (
    <div ref={transcriptRef} className="[overflow-anchor:none]">
      {shouldVirtualize ? (
        <VirtualizedMessageList
          messages={messages}
          sessionAgentKey={sessionAgentKey}
          agent={agent}
          baseDirectory={baseDirectory}
          highlightQuery={highlightQuery}
          childSessionById={childSessionById}
          apiRef={apiRef}
          anchorRegistry={anchorRegistry}
          measurementVersion={measurementVersion}
          onCommitMeasurements={commitMeasurements}
          captureAnchor={captureAnchor}
        />
      ) : (
        <TimelineAnchorRegistryProvider registry={anchorRegistry}>
          <div className="flex min-w-0 flex-col gap-8">
            {messages.map(({ msg, blocks, index }, position) => (
              <MessageItem
                key={`${msg.id}:${index}`}
                messageIndex={index}
                previousMessageTime={messages[position - 1]?.msg.time_created}
                msg={msg}
                blocks={blocks}
                formatTokens={formatTokens}
                sessionAgentKey={sessionAgentKey}
                agent={agent}
                baseDirectory={baseDirectory}
                highlightQuery={highlightQuery}
                childSessionById={childSessionById}
              />
            ))}
          </div>
        </TimelineAnchorRegistryProvider>
      )}
    </div>
  );
});

function VirtualizedMessageList({
  messages,
  sessionAgentKey,
  agent,
  baseDirectory,
  highlightQuery,
  childSessionById,
  apiRef,
  anchorRegistry,
  measurementVersion,
  onCommitMeasurements,
  captureAnchor,
}: MessageListProps & {
  measurementVersion: number;
  onCommitMeasurements: () => number | undefined;
  captureAnchor: () => void;
}) {
  const locale = useLocale();

  const containerRef = useRef<HTMLDivElement | null>(null);
  const scrollParentRef = useRef<ScrollParent | null>(null);
  const pendingMeasureFrameRef = useRef(0);
  const pendingHeightsRef = useRef<{
    heightIndex: HeightIndex;
    updates: Map<number, number>;
  } | null>(null);
  const [localMeasurementVersion, setLocalMeasurementVersion] = useState(0);
  const [forcedItem, setForcedItem] = useState<{
    heightIndex: HeightIndex;
    index: number;
  } | null>(null);
  const [viewport, setViewport] = useState(() => ({
    scrollTop: 0,
    height: 900,
    listTop: 0,
  }));
  const [measurementAnchor, setMeasurementAnchor] = useState<number | undefined>();
  const viewportRef = useRef(viewport);
  const [measuredHeights] = useState(() => new Map<string, number>());
  const heightIndex = useMemo(() => {
    const index = new HeightIndex(
      messages.length,
      VIRTUALIZED_MESSAGE_ESTIMATE_PX,
      MESSAGE_LIST_GAP_PX,
    );
    messages.forEach(({ msg }, position) => {
      const height = measuredHeights.get(msg.id);
      if (height != null) index.setHeight(position, height);
    });
    return index;
  }, [messages, measuredHeights]);
  const heightIndexRef = useRef(heightIndex);
  const renderedRangeRef = useRef({ start: -1, end: -1, count: -1 });

  useEffect(() => {
    viewportRef.current = viewport;
  }, [viewport]);

  useEffect(() => {
    heightIndexRef.current = heightIndex;
  }, [heightIndex]);

  const updateViewport = useCallback((resolveScrollParent = false) => {
    if (typeof window === "undefined") return null;

    const node = containerRef.current;
    const cached = scrollParentRef.current;
    const canReuseCached =
      !resolveScrollParent &&
      cached != null &&
      (isWindowScrollParent(cached) || cached.isConnected);
    const scrollParent = canReuseCached ? cached : node ? findScrollParent(node) : window;
    const parentChanged = scrollParent !== cached;
    scrollParentRef.current = scrollParent;
    const current = viewportRef.current;
    // listTop only changes on layout/resize, never during plain vertical scroll.
    const listTop =
      resolveScrollParent || parentChanged
        ? node
          ? getElementTop(scrollParent, node)
          : 0
        : current.listTop;
    const next = {
      scrollTop: getScrollTop(scrollParent),
      height: getViewportHeight(scrollParent),
      listTop,
    };

    if (
      Math.abs(current.scrollTop - next.scrollTop) < 1 &&
      Math.abs(current.height - next.height) < 1 &&
      Math.abs(current.listTop - next.listTop) < 1
    ) {
      return scrollParent;
    }

    viewportRef.current = next;
    // Skip React re-renders during scroll when the visible + overscan item window is unchanged.
    if (
      !resolveScrollParent &&
      !parentChanged &&
      Math.abs(current.height - next.height) < 1 &&
      Math.abs(current.listTop - next.listTop) < 1
    ) {
      const index = heightIndexRef.current;
      const count = renderedRangeRef.current.count;
      if (count > 0) {
        const localStart = Math.max(0, next.scrollTop - next.listTop);
        const localEnd = localStart + next.height;
        const nextStart = Math.max(
          0,
          index.firstEndAfter(localStart) - VIRTUALIZED_MESSAGE_OVERSCAN,
        );
        const nextEnd = Math.min(
          count,
          index.firstStartAfter(localEnd) + VIRTUALIZED_MESSAGE_OVERSCAN,
        );
        if (
          nextStart === renderedRangeRef.current.start &&
          nextEnd === renderedRangeRef.current.end
        ) {
          return scrollParent;
        }
      }
    }
    setViewport(next);
    return scrollParent;
  }, []);

  useEffect(() => {
    let frame = 0;
    let needsResolveParent = false;
    let scrollParent: ScrollParent | null = null;
    let resizeObserver: ResizeObserver | null = null;
    let lastContainerWidth = -1;

    const bindScrollParent = (next: ScrollParent) => {
      if (scrollParent === next) return;

      if (scrollParent) {
        scrollParent.removeEventListener("scroll", scheduleScrollUpdate);
        if (resizeObserver && !isWindowScrollParent(scrollParent)) {
          resizeObserver.unobserve(scrollParent);
        }
      }

      scrollParent = next;
      scrollParent.addEventListener("scroll", scheduleScrollUpdate, { passive: true });
      if (resizeObserver && !isWindowScrollParent(scrollParent)) {
        resizeObserver.observe(scrollParent);
      }
    };

    const refreshViewport = (resolveScrollParent: boolean) => {
      const nextScrollParent = updateViewport(resolveScrollParent);
      if (nextScrollParent) bindScrollParent(nextScrollParent);
    };

    const scheduleUpdate = (resolveScrollParent: boolean) => {
      if (resolveScrollParent) needsResolveParent = true;
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const shouldResolve = needsResolveParent;
        needsResolveParent = false;
        refreshViewport(shouldResolve);
      });
    };

    const scheduleScrollUpdate = () => scheduleUpdate(false);
    const scheduleLayoutUpdate = () => scheduleUpdate(true);

    window.addEventListener("resize", scheduleLayoutUpdate);
    if (typeof ResizeObserver !== "undefined") {
      resizeObserver = new ResizeObserver((entries) => {
        // Ignore pure self-height changes on containerRef (driven by heightIndex.totalSize)
        // so row measurements do not re-walk ancestors with getComputedStyle.
        let relevant = false;
        const containerNode = containerRef.current;
        for (const entry of entries) {
          if (entry.target === containerNode) {
            const nextWidth = Math.round(entry.contentRect.width);
            if (nextWidth !== lastContainerWidth) {
              lastContainerWidth = nextWidth;
              relevant = true;
            }
          } else {
            relevant = true;
          }
        }
        if (relevant) scheduleLayoutUpdate();
      });
      if (containerRef.current) {
        lastContainerWidth = Math.round(containerRef.current.clientWidth);
        resizeObserver.observe(containerRef.current);
      }
      if (document.body) resizeObserver.observe(document.body);
    }

    document.fonts?.addEventListener("loadingdone", scheduleLayoutUpdate);
    refreshViewport(true);

    return () => {
      if (frame) cancelAnimationFrame(frame);
      resizeObserver?.disconnect();
      document.fonts?.removeEventListener("loadingdone", scheduleLayoutUpdate);
      scrollParent?.removeEventListener("scroll", scheduleScrollUpdate);
      window.removeEventListener("resize", scheduleLayoutUpdate);
    };
  }, [updateViewport]);

  useEffect(() => {
    updateViewport(true);
  }, [messages, updateViewport]);

  useEffect(() => {
    return () => {
      if (pendingMeasureFrameRef.current) cancelAnimationFrame(pendingMeasureFrameRef.current);
      pendingMeasureFrameRef.current = 0;
      pendingHeightsRef.current = null;
    };
  }, []);

  const measureItem = useCallback(
    (index: number, height: number) => {
      if (!Number.isFinite(height) || height <= 0) return;
      let pending = pendingHeightsRef.current;
      if (!pending || pending.heightIndex !== heightIndex) {
        pending = { heightIndex, updates: new Map() };
        pendingHeightsRef.current = pending;
      }
      pending.updates.set(index, height);
      // Buffer row measurements until the rAF flush so heightIndex never mutates
      // mid-scroll before useTranscriptScroll captures the reading anchor.
      if (pendingMeasureFrameRef.current) return;
      pendingMeasureFrameRef.current = requestAnimationFrame(() => {
        pendingMeasureFrameRef.current = 0;
        const batch = pendingHeightsRef.current;
        if (!batch || batch.heightIndex !== heightIndex || batch.updates.size === 0) return;
        pendingHeightsRef.current = null;

        let minShiftedIndex = Infinity;
        for (const [idx, nextHeight] of batch.updates) {
          if (Math.abs(heightIndex.heightAt(idx) - Math.ceil(nextHeight)) > 1) {
            if (idx < minShiftedIndex) minShiftedIndex = idx;
          }
        }

        const scrollParent = scrollParentRef.current;
        const liveScrollTop = scrollParent
          ? getScrollTop(scrollParent)
          : viewportRef.current.scrollTop;
        const localStart = Math.max(0, liveScrollTop - viewportRef.current.listTop);
        const firstVisibleIndex = heightIndex.firstEndAfter(localStart);
        const affectsViewportOrAbove = minShiftedIndex <= firstVisibleIndex;

        let anchor: number | undefined;
        if (affectsViewportOrAbove) {
          anchor = onCommitMeasurements();
        }

        let anyChanged = false;
        for (const [idx, nextHeight] of batch.updates) {
          if (heightIndex.setHeight(idx, nextHeight)) {
            anyChanged = true;
            const message = messages[idx];
            if (message) measuredHeights.set(message.msg.id, nextHeight);
          }
        }
        if (!anyChanged) return;

        if (affectsViewportOrAbove) {
          setMeasurementAnchor(anchor);
        } else {
          // Height changes strictly below the top visible row cannot shift the reading anchor.
          setLocalMeasurementVersion((version) => version + 1);
        }
      });
    },
    [heightIndex, messages, measuredHeights, onCommitMeasurements],
  );

  const [rowObserverState] = useState(createSharedRowObserver);

  useEffect(() => {
    rowObserverState.setHandler(measureItem);
  }, [measureItem, rowObserverState]);

  useEffect(() => {
    return () => {
      rowObserverState.observer?.disconnect();
    };
  }, [rowObserverState]);

  const observeRow = useCallback(
    (node: HTMLElement, index: number) => {
      const { elements, observer } = rowObserverState;
      elements.set(node, index);
      observer?.observe(node);
      return () => {
        observer?.unobserve(node);
        elements.delete(node);
      };
    },
    [rowObserverState],
  );

  const virtualWindow = useMemo(
    () => {
      if (messages.length === 0) return { items: [], startIndex: 0, endIndex: 0 };
      void measurementVersion;
      void localMeasurementVersion;

      const localStart = Math.max(0, viewport.scrollTop - viewport.listTop);
      const localEnd = localStart + viewport.height;
      const startIndex = Math.max(
        0,
        heightIndex.firstEndAfter(localStart) - VIRTUALIZED_MESSAGE_OVERSCAN,
      );
      const endIndex = Math.min(
        messages.length,
        heightIndex.firstStartAfter(localEnd) + VIRTUALIZED_MESSAGE_OVERSCAN,
      );

      const items: Array<{ index: number; start: number }> = [];
      for (let index = startIndex; index < endIndex; index += 1) {
        items.push({ index, start: heightIndex.startAt(index) });
      }

      const forcedIndex = forcedItem?.heightIndex === heightIndex ? forcedItem.index : null;
      for (const index of [measurementAnchor, forcedIndex]) {
        if (index != null && index >= 0 && index < messages.length) {
          if (!items.some((item) => item.index === index)) {
            items.push({ index, start: heightIndex.startAt(index) });
            items.sort((a, b) => a.start - b.start);
          }
        }
      }
      return { items, startIndex, endIndex };
    },
    // oxlint-disable-next-line react-hooks/exhaustive-deps -- Display formatters read the active locale.
    [
      locale,
      forcedItem,
      measurementAnchor,
      heightIndex,
      localMeasurementVersion,
      measurementVersion,
      messages.length,
      viewport,
    ],
  );

  useEffect(() => {
    renderedRangeRef.current = {
      start: virtualWindow.startIndex,
      end: virtualWindow.endIndex,
      count: messages.length,
    };
  }, [messages.length, virtualWindow.endIndex, virtualWindow.startIndex]);

  useEffect(() => {
    if (measurementAnchor === undefined) return;
    updateViewport();
    const frame = requestAnimationFrame(() => setMeasurementAnchor(undefined));
    return () => cancelAnimationFrame(frame);
  }, [measurementVersion, measurementAnchor, updateViewport]);

  const scrollToIndex = useCallback(
    (index: number) => {
      if (typeof window === "undefined") return;
      if (index < 0 || index >= messages.length) return;

      setForcedItem({ heightIndex, index });
      const node = containerRef.current;
      const scrollParent = node ? findScrollParent(node) : (scrollParentRef.current ?? window);
      scrollParentRef.current = scrollParent;
      const listTop = node ? getElementTop(scrollParent, node) : 0;
      const nextTop = Math.max(0, listTop + heightIndex.startAt(index) - 24);
      scrollParentTo(scrollParent, nextTop);
      const nextViewport = {
        scrollTop: nextTop,
        height: getViewportHeight(scrollParent),
        listTop,
      };
      viewportRef.current = nextViewport;
      setViewport(nextViewport);
    },
    [heightIndex, messages.length],
  );

  useEffect(() => {
    apiRef.current = { scrollToIndex, captureAnchor };
    return () => {
      if (apiRef.current?.scrollToIndex === scrollToIndex) apiRef.current = null;
    };
  }, [apiRef, scrollToIndex, captureAnchor]);

  return (
    <TimelineAnchorRegistryProvider registry={anchorRegistry}>
      <div
        ref={containerRef}
        className="relative min-w-0"
        style={{ height: Math.max(1, heightIndex.totalSize) }}
      >
        {virtualWindow.items.map(({ index, start }) => {
          const item = messages[index];
          if (!item) return null;

          return (
            <VirtualizedMessageRow
              key={`${item.msg.id}:${item.index}`}
              index={index}
              top={start}
              onMeasure={measureItem}
              observeRow={observeRow}
            >
              <MessageItem
                messageIndex={item.index}
                previousMessageTime={messages[index - 1]?.msg.time_created}
                msg={item.msg}
                blocks={item.blocks}
                formatTokens={formatTokens}
                sessionAgentKey={sessionAgentKey}
                agent={agent}
                baseDirectory={baseDirectory}
                highlightQuery={highlightQuery}
                childSessionById={childSessionById}
              />
            </VirtualizedMessageRow>
          );
        })}
      </div>
    </TimelineAnchorRegistryProvider>
  );
}

function createSharedRowObserver() {
  const elements = new WeakMap<Element, number>();
  let onMeasure: ((index: number, height: number) => void) | null = null;
  const observer =
    typeof ResizeObserver === "undefined"
      ? null
      : new ResizeObserver((entries) => {
          const notify = onMeasure;
          if (!notify) return;
          for (const entry of entries) {
            const idx = elements.get(entry.target);
            if (idx === undefined) continue;
            const borderSize = entry.borderBoxSize?.[0]?.blockSize;
            const height =
              typeof borderSize === "number" && borderSize > 0
                ? borderSize
                : entry.contentRect.height;
            if (height > 0) notify(idx, height);
          }
        });
  return {
    elements,
    observer,
    setHandler(fn: (index: number, height: number) => void) {
      onMeasure = fn;
    },
  };
}

const VirtualizedMessageRow = memo(function VirtualizedMessageRow({
  index,
  top,
  onMeasure,
  observeRow,
  children,
}: {
  index: number;
  top: number;
  onMeasure: (index: number, height: number) => void;
  observeRow: (node: HTMLElement, index: number) => () => void;
  children: ReactNode;
}) {
  useLocale();

  const rowRef = useRef<HTMLDivElement | null>(null);

  useLayoutEffect(() => {
    const node = rowRef.current;
    if (!node) return;

    // Defer initial height measurement to the shared ResizeObserver after normal browser
    // layout to avoid forcing synchronous reflow inside React commit.
    if (typeof ResizeObserver === "undefined") {
      onMeasure(index, node.getBoundingClientRect().height);
      return;
    }
    return observeRow(node, index);
  }, [index, observeRow, onMeasure]);

  return (
    <div
      ref={rowRef}
      data-list-index={index}
      className="absolute left-0 top-0 w-full"
      style={{ transform: `translateY(${top}px)`, contain: "layout style" }}
    >
      {children}
    </div>
  );
});
