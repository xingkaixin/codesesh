import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import {
  getInitialTimelineRenderRange,
  getTimelineRenderRange,
  scrollTimelineIndexIntoView,
  VIRTUALIZED_TIMELINE_THRESHOLD,
  type TimelineRenderRange,
} from "./session-message-timeline-layout";
import type { MinimapWindow } from "./SessionMessageTimelineMinimap";

const TIMELINE_SCROLL_EDGE_TOLERANCE = 1;

export interface TimelineViewportOptions {
  activeIndex: Accessor<number>;
  entryCount: Accessor<number>;
  gapWidth: Accessor<number>;
}

export function useSessionMessageTimelineViewport(options: TimelineViewportOptions) {
  const [scrollEl, setScrollEl] = createSignal<HTMLDivElement | null>(null, { ownedWrite: true });
  const [trackEl, setTrackEl] = createSignal<HTMLDivElement | null>(null, { ownedWrite: true });
  let pendingFocusIndex: number | null = null;

  const [scrollAvailability, setScrollAvailability] = createSignal({ left: false, right: false });
  const [minimapWindow, setMinimapWindow] = createSignal<MinimapWindow | null>(null);
  const [renderRange, setRenderRange] = createSignal<TimelineRenderRange>(() =>
    getInitialTimelineRenderRange(options.entryCount()),
  );

  const virtualized = createMemo(() => options.entryCount() > VIRTUALIZED_TIMELINE_THRESHOLD);
  const renderStart = createMemo(() =>
    virtualized() ? Math.min(renderRange().start, options.entryCount()) : 0,
  );
  const renderEnd = createMemo(() =>
    virtualized()
      ? Math.max(renderStart(), Math.min(renderRange().end, options.entryCount()))
      : options.entryCount(),
  );

  const scrollRef = (el: HTMLDivElement) => {
    setScrollEl(el);
  };

  const trackRef = (el: HTMLDivElement) => {
    setTrackEl(el);
  };

  const updateWith = (viewport: HTMLDivElement | null, entryCount: number) => {
    if (!viewport) return;
    const nextRenderRange = getTimelineRenderRange(
      entryCount,
      viewport.scrollLeft,
      viewport.clientWidth,
      viewport.scrollWidth,
    );
    setRenderRange((current) =>
      current.start === nextRenderRange.start && current.end === nextRenderRange.end
        ? current
        : nextRenderRange,
    );
    const maxScrollLeft = Math.max(0, viewport.scrollWidth - viewport.clientWidth);
    const nextAvailability = {
      left: viewport.scrollLeft > TIMELINE_SCROLL_EDGE_TOLERANCE,
      right: viewport.scrollLeft < maxScrollLeft - TIMELINE_SCROLL_EDGE_TOLERANCE,
    };
    setScrollAvailability((current) =>
      current.left === nextAvailability.left && current.right === nextAvailability.right
        ? current
        : nextAvailability,
    );
    if (maxScrollLeft <= 0) {
      setMinimapWindow(null);
      return;
    }
    const nextWindow = {
      start: viewport.scrollLeft / viewport.scrollWidth,
      size: viewport.clientWidth / viewport.scrollWidth,
    };
    setMinimapWindow((current) =>
      current?.start === nextWindow.start && current.size === nextWindow.size
        ? current
        : nextWindow,
    );
  };

  const update = () => {
    updateWith(scrollEl(), options.entryCount());
  };

  createEffect(
    () => ({
      viewport: scrollEl(),
      track: trackEl(),
      entryCount: options.entryCount(),
    }),
    ({ viewport, track, entryCount }) => {
      updateWith(viewport, entryCount);
      if (!viewport || !track || typeof ResizeObserver === "undefined") return;

      const observer = new ResizeObserver(() => updateWith(viewport, entryCount));
      observer.observe(viewport);
      observer.observe(track);
      return () => observer.disconnect();
    },
  );

  createEffect(
    () => ({
      viewport: scrollEl(),
      track: trackEl(),
      activeIndex: options.activeIndex(),
      entryCount: options.entryCount(),
      gapWidth: options.gapWidth(),
    }),
    ({ viewport, track, activeIndex, entryCount, gapWidth }) => {
      if (!viewport || !track) return;
      if (scrollTimelineIndexIntoView(viewport, track, activeIndex, entryCount, gapWidth)) {
        updateWith(viewport, entryCount);
      }
    },
  );

  createEffect(
    () => ({
      track: trackEl(),
      start: renderStart(),
      end: renderEnd(),
    }),
    ({ track }) => {
      const pendingIndex = pendingFocusIndex;
      if (pendingIndex == null || !track) return;
      const segment = track.querySelector<HTMLButtonElement>(
        `[data-timeline-index="${pendingIndex}"]`,
      );
      if (!segment) return;
      pendingFocusIndex = null;
      segment.focus();
    },
  );

  const scrollByPage = (direction: -1 | 1) => {
    const viewport = scrollEl();
    if (!viewport) return;
    viewport.scrollLeft += direction * Math.max(120, viewport.clientWidth * 0.75);
  };

  const focusIndex = (index: number) => {
    const viewport = scrollEl();
    const track = trackEl();
    if (!viewport || !track) return;
    const segment = track.querySelector<HTMLButtonElement>(`[data-timeline-index="${index}"]`);
    if (segment) {
      segment.focus();
      return;
    }

    pendingFocusIndex = index;
    scrollTimelineIndexIntoView(viewport, track, index, options.entryCount(), options.gapWidth());
    update();
  };

  return {
    scrollRef,
    trackRef,
    scrollEl,
    trackEl,
    get virtualized() {
      return virtualized();
    },
    get renderStart() {
      return renderStart();
    },
    get renderEnd() {
      return renderEnd();
    },
    get scrollAvailability() {
      return scrollAvailability();
    },
    get minimapWindow() {
      return minimapWindow();
    },
    update,
    scrollByPage,
    focusIndex,
  };
}
