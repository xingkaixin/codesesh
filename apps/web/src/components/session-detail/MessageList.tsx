import { For, Show, createEffect, createMemo, createSignal, onSettled } from "solid-js";
import type { JSX } from "@solidjs/web";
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

export function MessageList(props: MessageListProps): JSX.Element {
  const [measurementVersion, setMeasurementVersion] = createSignal(0);
  const { containerRef: transcriptRef, captureAnchor } = useTranscriptScroll(
    () => props.messages,
    () => props.followTail ?? true,
    () => measurementVersion(),
  );
  const commitMeasurements = () => {
    const anchor = captureAnchor();
    setMeasurementVersion((version) => version + 1);
    return anchor;
  };
  const shouldVirtualize = createMemo(() => props.messages.length > VIRTUALIZED_MESSAGE_THRESHOLD);

  createEffect(
    () => ({ virtualized: shouldVirtualize(), apiRef: props.apiRef }),
    ({ virtualized, apiRef }) => {
      if (virtualized) return;
      const handle: MessageListHandle = { scrollToIndex: () => {}, captureAnchor };
      apiRef.current = handle;
      return () => {
        if (apiRef.current === handle) apiRef.current = null;
      };
    },
  );

  return (
    <div ref={transcriptRef} class="[overflow-anchor:none]">
      <Show
        when={shouldVirtualize()}
        fallback={
          <TimelineAnchorRegistryProvider registry={props.anchorRegistry}>
            <div class="flex min-w-0 flex-col gap-8">
              <For each={props.messages} keyed={(item) => `${item.msg.id}:${item.index}`}>
                {(item, position) => (
                  <MessageItem
                    messageIndex={item().index}
                    previousMessageTime={props.messages[position() - 1]?.msg.time_created}
                    msg={item().msg}
                    blocks={item().blocks}
                    formatTokens={formatTokens}
                    sessionAgentKey={props.sessionAgentKey}
                    agent={props.agent}
                    baseDirectory={props.baseDirectory}
                    highlightQuery={props.highlightQuery}
                    childSessionById={props.childSessionById}
                  />
                )}
              </For>
            </div>
          </TimelineAnchorRegistryProvider>
        }
      >
        <VirtualizedMessageList
          messages={props.messages}
          sessionAgentKey={props.sessionAgentKey}
          agent={props.agent}
          baseDirectory={props.baseDirectory}
          highlightQuery={props.highlightQuery}
          childSessionById={props.childSessionById}
          apiRef={props.apiRef}
          anchorRegistry={props.anchorRegistry}
          measurementVersion={measurementVersion()}
          onCommitMeasurements={commitMeasurements}
          captureAnchor={captureAnchor}
        />
      </Show>
    </div>
  );
}

function VirtualizedMessageList(
  props: MessageListProps & {
    measurementVersion: number;
    onCommitMeasurements: () => number | undefined;
    captureAnchor: () => void;
  },
): JSX.Element {
  let containerEl: HTMLDivElement | null = null;
  let scrollParentRef: ScrollParent | null = null;
  let pendingMeasureFrame = 0;
  let pendingHeights: {
    heightIndex: HeightIndex;
    updates: Map<number, number>;
  } | null = null;
  const [localMeasurementVersion, setLocalMeasurementVersion] = createSignal(0);
  const [forcedItem, setForcedItem] = createSignal<{
    heightIndex: HeightIndex;
    index: number;
  } | null>(null);
  let currentViewport = { scrollTop: 0, height: 900, listTop: 0 };
  const [viewport, setViewport] = createSignal(currentViewport);
  const [measurementAnchor, setMeasurementAnchor] = createSignal<number | undefined>(undefined);
  const measuredHeights = new Map<string, number>();
  let prevHeightMessages: FilteredSessionMessage[] | null = null;
  let prevHeightIndex: HeightIndex | null = null;
  const heightIndex = createMemo(
    () => {
      const nextMessages = props.messages;
      const prevMessages = prevHeightMessages;
      const existing = prevHeightIndex;
      if (
        prevMessages !== null &&
        existing !== null &&
        prevMessages.length > 0 &&
        nextMessages.length >= prevMessages.length
      ) {
        let isAppend = true;
        for (let i = 0; i < prevMessages.length; i += 1) {
          if (nextMessages[i] !== prevMessages[i]) {
            isAppend = false;
            break;
          }
        }
        if (isAppend) {
          const added = nextMessages.length - prevMessages.length;
          if (added > 0) {
            existing.append(added);
            for (let pos = prevMessages.length; pos < nextMessages.length; pos += 1) {
              const height = measuredHeights.get(nextMessages[pos]!.msg.id);
              if (height != null) existing.setHeight(pos, height);
            }
          }
          prevHeightMessages = nextMessages;
          return existing;
        }
      }

      const index = new HeightIndex(
        nextMessages.length,
        VIRTUALIZED_MESSAGE_ESTIMATE_PX,
        MESSAGE_LIST_GAP_PX,
      );
      for (let position = 0; position < nextMessages.length; position += 1) {
        const height = measuredHeights.get(nextMessages[position]!.msg.id);
        if (height != null) index.setHeight(position, height);
      }
      prevHeightMessages = nextMessages;
      prevHeightIndex = index;
      return index;
    },
    // Same HeightIndex instance is extended in place on tail-append; notify dependents explicitly.
    { equals: false },
  );
  let renderedRange = { start: -1, end: -1, count: -1 };

  const updateViewport = (resolveScrollParent = false) => {
    if (typeof window === "undefined") return null;

    const node = containerEl;
    const cached = scrollParentRef;
    const canReuseCached =
      !resolveScrollParent &&
      cached != null &&
      (isWindowScrollParent(cached) || cached.isConnected);
    const scrollParent = canReuseCached ? cached : node ? findScrollParent(node) : window;
    const parentChanged = scrollParent !== cached;
    scrollParentRef = scrollParent;
    const current = currentViewport;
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

    currentViewport = next;
    // Skip reactive updates during scroll when the visible + overscan item window is unchanged.
    if (
      !resolveScrollParent &&
      !parentChanged &&
      Math.abs(current.height - next.height) < 1 &&
      Math.abs(current.listTop - next.listTop) < 1
    ) {
      const index = heightIndex();
      const count = renderedRange.count;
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
        if (nextStart === renderedRange.start && nextEnd === renderedRange.end) {
          return scrollParent;
        }
      }
    }
    setViewport(next);
    return scrollParent;
  };

  const measureItem = (index: number, height: number) => {
    if (!Number.isFinite(height) || height <= 0) return;
    const activeHeightIndex = heightIndex();
    let pending = pendingHeights;
    if (!pending || pending.heightIndex !== activeHeightIndex) {
      pending = { heightIndex: activeHeightIndex, updates: new Map() };
      pendingHeights = pending;
    }
    pending.updates.set(index, height);
    // Buffer row measurements until the rAF flush so heightIndex never mutates
    // mid-scroll before useTranscriptScroll captures the reading anchor.
    if (pendingMeasureFrame) return;
    pendingMeasureFrame = requestAnimationFrame(() => {
      pendingMeasureFrame = 0;
      const batch = pendingHeights;
      const currentIndex = heightIndex();
      if (!batch || batch.heightIndex !== currentIndex || batch.updates.size === 0) return;
      pendingHeights = null;

      let minShiftedIndex = Infinity;
      for (const [idx, nextHeight] of batch.updates) {
        if (Math.abs(currentIndex.heightAt(idx) - Math.ceil(nextHeight)) > 1) {
          if (idx < minShiftedIndex) minShiftedIndex = idx;
        }
      }

      const scrollParent = scrollParentRef;
      const liveScrollTop = scrollParent ? getScrollTop(scrollParent) : currentViewport.scrollTop;
      const localStart = Math.max(0, liveScrollTop - currentViewport.listTop);
      const firstVisibleIndex = currentIndex.firstEndAfter(localStart);
      const affectsViewportOrAbove = minShiftedIndex <= firstVisibleIndex;

      let anchor: number | undefined;
      if (affectsViewportOrAbove) {
        anchor = props.onCommitMeasurements();
      }

      let anyChanged = false;
      const messages = props.messages;
      for (const [idx, nextHeight] of batch.updates) {
        if (currentIndex.setHeight(idx, nextHeight)) {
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
  };

  const rowObserverState = createSharedRowObserver();
  rowObserverState.setHandler(measureItem);

  const observeRow = (node: HTMLElement, index: number) => {
    const { elements, observer } = rowObserverState;
    elements.set(node, index);
    observer?.observe(node);
    return () => {
      observer?.unobserve(node);
      elements.delete(node);
    };
  };

  onSettled(() => {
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
        // Ignore pure self-height changes on containerEl (driven by heightIndex.totalSize)
        // so row measurements do not re-walk ancestors with getComputedStyle.
        let relevant = false;
        const containerNode = containerEl;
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
      if (containerEl) {
        lastContainerWidth = Math.round(containerEl.clientWidth);
        resizeObserver.observe(containerEl);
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
      if (pendingMeasureFrame) cancelAnimationFrame(pendingMeasureFrame);
      pendingMeasureFrame = 0;
      pendingHeights = null;
      rowObserverState.observer?.disconnect();
    };
  });

  createEffect(
    () => props.messages,
    () => {
      updateViewport(true);
    },
    { defer: true },
  );

  const totalHeightPx = createMemo(() => {
    void props.measurementVersion;
    void localMeasurementVersion();
    return Math.max(1, heightIndex().totalSize);
  });

  const virtualWindow = createMemo(() => {
    const messages = props.messages;
    if (messages.length === 0) return { items: [], startIndex: 0, endIndex: 0 };
    void props.measurementVersion;
    void localMeasurementVersion();

    const activeHeightIndex = heightIndex();
    const currentVp = viewport();
    const localStart = Math.max(0, currentVp.scrollTop - currentVp.listTop);
    const localEnd = localStart + currentVp.height;
    const startIndex = Math.max(
      0,
      activeHeightIndex.firstEndAfter(localStart) - VIRTUALIZED_MESSAGE_OVERSCAN,
    );
    const endIndex = Math.min(
      messages.length,
      activeHeightIndex.firstStartAfter(localEnd) + VIRTUALIZED_MESSAGE_OVERSCAN,
    );

    const rawItems: Array<{ index: number; start: number }> = [];
    for (let index = startIndex; index < endIndex; index += 1) {
      rawItems.push({ index, start: activeHeightIndex.startAt(index) });
    }

    const forced = forcedItem();
    const forcedIndex = forced?.heightIndex === activeHeightIndex ? forced.index : null;
    for (const index of [measurementAnchor(), forcedIndex]) {
      if (index != null && index >= 0 && index < messages.length) {
        if (!rawItems.some((item) => item.index === index)) {
          rawItems.push({ index, start: activeHeightIndex.startAt(index) });
          rawItems.sort((a, b) => a.start - b.start);
        }
      }
    }

    const items: Array<{
      key: string;
      index: number;
      start: number;
      item: FilteredSessionMessage;
    }> = [];
    for (const { index, start } of rawItems) {
      const item = messages[index];
      if (!item) continue;
      items.push({ key: `${item.msg.id}:${item.index}`, index, start, item });
    }
    return { items, startIndex, endIndex };
  });

  createEffect(
    () => ({
      start: virtualWindow().startIndex,
      end: virtualWindow().endIndex,
      count: props.messages.length,
    }),
    (range) => {
      renderedRange = range;
    },
  );

  createEffect(
    () => ({
      version: props.measurementVersion,
      anchor: measurementAnchor(),
    }),
    ({ anchor }) => {
      if (anchor === undefined) return;
      updateViewport();
      const frame = requestAnimationFrame(() => setMeasurementAnchor(undefined));
      return () => cancelAnimationFrame(frame);
    },
  );

  const scrollToIndex = (index: number) => {
    if (typeof window === "undefined") return;
    if (index < 0 || index >= props.messages.length) return;

    const activeHeightIndex = heightIndex();
    setForcedItem({ heightIndex: activeHeightIndex, index });
    const node = containerEl;
    const scrollParent = node ? findScrollParent(node) : (scrollParentRef ?? window);
    scrollParentRef = scrollParent;
    const listTop = node ? getElementTop(scrollParent, node) : 0;
    const nextTop = Math.max(0, listTop + activeHeightIndex.startAt(index) - 24);
    scrollParentTo(scrollParent, nextTop);
    const nextViewport = {
      scrollTop: nextTop,
      height: getViewportHeight(scrollParent),
      listTop,
    };
    currentViewport = nextViewport;
    setViewport(nextViewport);
  };

  createEffect(
    () => props.apiRef,
    (apiRef) => {
      const handle: MessageListHandle = {
        scrollToIndex,
        captureAnchor: () => props.captureAnchor(),
      };
      apiRef.current = handle;
      return () => {
        if (apiRef.current === handle) apiRef.current = null;
      };
    },
  );

  return (
    <TimelineAnchorRegistryProvider registry={props.anchorRegistry}>
      <div
        ref={(el) => (containerEl = el)}
        class="relative min-w-0"
        style={{ height: `${totalHeightPx()}px` }}
      >
        <For each={virtualWindow().items} keyed={(entry) => entry.key}>
          {(entry) => (
            <VirtualizedMessageRow
              index={entry().index}
              top={entry().start}
              onMeasure={measureItem}
              observeRow={observeRow}
            >
              <MessageItem
                messageIndex={entry().item.index}
                previousMessageTime={props.messages[entry().index - 1]?.msg.time_created}
                msg={entry().item.msg}
                blocks={entry().item.blocks}
                formatTokens={formatTokens}
                sessionAgentKey={props.sessionAgentKey}
                agent={props.agent}
                baseDirectory={props.baseDirectory}
                highlightQuery={props.highlightQuery}
                childSessionById={props.childSessionById}
              />
            </VirtualizedMessageRow>
          )}
        </For>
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

function VirtualizedMessageRow(props: {
  index: number;
  top: number;
  onMeasure: (index: number, height: number) => void;
  observeRow: (node: HTMLElement, index: number) => () => void;
  children: JSX.Element;
}): JSX.Element {
  let rowEl: HTMLDivElement | undefined;

  createEffect(
    () => props.index,
    (index) => {
      const node = rowEl;
      if (!node) return;

      // Defer initial height measurement to the shared ResizeObserver after normal browser
      // layout to avoid forcing synchronous reflow inside commit.
      if (typeof ResizeObserver === "undefined") {
        props.onMeasure(index, node.getBoundingClientRect().height);
        return;
      }
      return props.observeRow(node, index);
    },
  );

  return (
    <div
      ref={(el) => (rowEl = el)}
      data-list-index={props.index}
      class="absolute left-0 top-0 w-full"
      style={{ transform: `translateY(${props.top}px)`, contain: "layout style" }}
    >
      {props.children}
    </div>
  );
}
