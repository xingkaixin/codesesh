import {
  Match,
  Show,
  Switch,
  createEffect,
  createSignal,
  onCleanup,
  onSettled,
  type Accessor,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import { cn } from "../../lib/utils";
import {
  findScrollParent,
  isWindowScrollParent,
  type ScrollParent,
} from "../session-detail/scroll-behavior";

export type ScrollbarDisplayMode = "always" | "when-scrolling";

const MIN_THUMB_PX = 32;
const CAPPED_THUMB_RATIO = 0.4;
const TRACK_INSET_PX = 3;
const IDLE_FADE_MS = 800;
const TRACK_PAGE_MS = 260;

// ---------------------------------------------------------------------------
// System scrollbar display-mode probe (032 Section 2)
// Measures whether the browser allocates layout width to scrollbars rather than
// guessing by OS/UA, so custom bars stay in step with the user's system setting.
// ---------------------------------------------------------------------------

function measureScrollbarDisplayMode(): ScrollbarDisplayMode {
  if (typeof document === "undefined" || !document.body) return "when-scrolling";
  const probe = document.createElement("div");
  probe.style.cssText =
    "position:fixed;top:-9999px;left:-9999px;width:100px;height:100px;overflow:scroll;visibility:hidden;pointer-events:none;";
  document.body.appendChild(probe);
  const classicWidth = probe.offsetWidth - probe.clientWidth;
  probe.remove();
  return classicWidth > 0 ? "always" : "when-scrolling";
}

let hasMeasuredDisplayMode = typeof document !== "undefined" && Boolean(document.body);
const [displayModeSignal, setDisplayModeSignal] = createSignal<ScrollbarDisplayMode>(
  hasMeasuredDisplayMode ? measureScrollbarDisplayMode() : "when-scrolling",
);
let modeProbeBound = false;

function refreshDisplayMode(): void {
  hasMeasuredDisplayMode = true;
  const next = measureScrollbarDisplayMode();
  if (next === displayModeSignal()) return;
  setDisplayModeSignal(next);
}

function ensureDisplayModeListeners(): void {
  if (modeProbeBound || typeof window === "undefined") return;
  modeProbeBound = true;
  window.addEventListener("resize", refreshDisplayMode, { passive: true });
  window.addEventListener("focus", refreshDisplayMode, { passive: true });
}

export function useScrollbarDisplayMode(): Accessor<ScrollbarDisplayMode> {
  ensureDisplayModeListeners();
  if (!hasMeasuredDisplayMode && typeof document !== "undefined" && document.body) {
    onSettled(refreshDisplayMode);
  }
  return displayModeSignal;
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

export type ScrollViewportRef = JSX.Ref<HTMLElement> | { current: HTMLElement | null };

function assignRef<T extends Element>(
  ref: JSX.Ref<T> | { current: T | null } | undefined,
  value: T | null,
): void {
  if (!ref) return;
  if (typeof ref === "function") {
    if (value !== null) ref(value);
    return;
  }
  if (Array.isArray(ref)) {
    for (const item of ref) assignRef(item, value);
    return;
  }
  if (typeof ref === "object" && "current" in ref) {
    ref.current = value;
  }
}

function callEventHandler<T, E extends Event>(
  handler: JSX.EventHandlerUnion<T, E> | undefined,
  event: E & { currentTarget: T; target: Element },
): void {
  if (typeof handler === "function") {
    handler(event);
  } else if (Array.isArray(handler)) {
    handler[0](handler[1], event);
  }
}

// ---------------------------------------------------------------------------
// Single shared requestAnimationFrame loop across all mounted ScrollAreas (032 #9)
// ---------------------------------------------------------------------------

interface FrameSubscriber {
  read: (dtSeconds: number) => void;
  write: () => boolean;
}

const activeFrameSubscribers = new Set<FrameSubscriber>();
let sharedRafId = 0;
let lastFrameTime = 0;

function runSharedFrame(now: number): void {
  sharedRafId = 0;
  const dt = lastFrameTime ? Math.min(0.05, Math.max(0.001, (now - lastFrameTime) / 1000)) : 0.016;
  lastFrameTime = now;

  const batch = Array.from(activeFrameSubscribers);
  // Batch all DOM layout reads across mounted ScrollAreas before any writes to avoid reflow thrashing.
  for (let i = 0; i < batch.length; i += 1) {
    batch[i]!.read(dt);
  }
  for (let i = 0; i < batch.length; i += 1) {
    const subscriber = batch[i]!;
    if (!subscriber.write()) {
      activeFrameSubscribers.delete(subscriber);
    }
  }

  if (activeFrameSubscribers.size > 0) {
    sharedRafId = window.requestAnimationFrame(runSharedFrame);
  } else {
    lastFrameTime = 0;
  }
}

function scheduleSharedFrame(subscriber: FrameSubscriber): void {
  activeFrameSubscribers.add(subscriber);
  if (!sharedRafId && typeof window !== "undefined") {
    sharedRafId = window.requestAnimationFrame(runSharedFrame);
  }
}

function cancelSharedFrame(subscriber: FrameSubscriber): void {
  activeFrameSubscribers.delete(subscriber);
  if (activeFrameSubscribers.size === 0 && sharedRafId) {
    window.cancelAnimationFrame(sharedRafId);
    sharedRafId = 0;
    lastFrameTime = 0;
  }
}

// ---------------------------------------------------------------------------
// ScrollArea
// ---------------------------------------------------------------------------

export type OverlayScrollMetrics = {
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
  trackHeight: number;
};

export type OverlayScrollListener = (metrics: OverlayScrollMetrics) => void;

export type OverlayPointerListener = (pointerY: number | null) => void;

function createOverlayBus<T>() {
  const listeners = new Set<(value: T) => void>();
  return {
    subscribe: (listener: (value: T) => void) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    emit: (value: T) => {
      if (listeners.size === 0) return;
      listeners.forEach((listener) => listener(value));
    },
  };
}

export interface ScrollTrackOverlayContext {
  viewport: HTMLElement | null;
  trackHeight: number;
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
  zoneHovered: boolean;
  dragging: boolean;
  pointerY: number | null;
  subscribeScroll?: (listener: OverlayScrollListener) => () => void;
  subscribePointerY?: (listener: OverlayPointerListener) => () => void;
}

export interface ScrollAreaProps {
  as?: "div" | "section" | "aside" | "pre";
  class?: JSX.ClassValue;
  viewportClassName?: string;
  viewportRef?: ScrollViewportRef;
  viewportProps?: Omit<JSX.HTMLAttributes<HTMLElement>, "class" | "onScroll" | "children">;
  onScroll?: JSX.EventHandlerUnion<HTMLElement, Event>;
  capThumb?: boolean;
  menuLane?: boolean;
  horizontal?: boolean;
  resolveGroupLabel?: (
    scrollTop: number,
    thumbCenterRatio: number,
    viewport: HTMLElement,
  ) => string | null;
  renderTrackOverlay?: (context: ScrollTrackOverlayContext) => JSX.Element;
  children: JSX.Element;
}

export function ScrollArea(props: ScrollAreaProps): JSX.Element {
  const mode = useScrollbarDisplayMode();
  let localViewportEl: HTMLElement | null = null;
  let vZoneEl: HTMLDivElement | undefined;
  let vTrackEl: HTMLDivElement | undefined;
  let vThumbEl: HTMLDivElement | undefined;
  let hZoneEl: HTMLDivElement | undefined;
  let hTrackEl: HTMLDivElement | undefined;
  let hThumbEl: HTMLDivElement | undefined;
  let bubbleEl: HTMLDivElement | undefined;

  const metrics = {
    thumbTop: 0,
    thumbLength: MIN_THUMB_PX,
    targetLength: MIN_THUMB_PX,
    hasInitializedLength: false,
    hThumbLeft: 0,
    hThumbLength: MIN_THUMB_PX,
    draggingV: false,
    draggingH: false,
    dragStartPos: 0,
    dragStartScroll: 0,
    idleTimer: 0,
    pagingCancel: 0,
    isActive: false,
    lastVOverflow: "false" as "true" | "false",
    lastVThumbHeight: "",
    lastVThumbTransform: "",
    lastBubbleTop: "",
    lastHOverflow: "false" as "true" | "false",
    lastHThumbWidth: "",
    lastHThumbTransform: "",
  };

  const [viewportEl, setViewportEl] = createSignal<HTMLElement | null>(null);
  const [zoneHovered, setZoneHovered] = createSignal(false);
  const [draggingV, setDraggingV] = createSignal(false);
  const [bubbleLabel, setBubbleLabel] = createSignal<string | null>(null);
  const [overlayMetrics, setOverlayMetrics] = createSignal<{
    trackHeight: number;
    scrollHeight: number;
    clientHeight: number;
  }>({ trackHeight: 0, scrollHeight: 0, clientHeight: 0 });
  const overlayScrollBus = createOverlayBus<OverlayScrollMetrics>();
  const overlayPointerBus = createOverlayBus<number | null>();
  let pointerY: number | null = null;
  let pendingPointerY: number | null = null;
  let pointerFrame = 0;
  let trackTop: number | null = null;
  let pendingAllowLengthEase = false;

  const emitOverlayPointerY = (nextY: number | null) => {
    pendingPointerY = nextY;
    if (pointerFrame) return;
    pointerFrame = window.requestAnimationFrame(() => {
      pointerFrame = 0;
      const value = pendingPointerY;
      if (pointerY === value) return;
      pointerY = value;
      overlayPointerBus.emit(value);
    });
  };

  const setCombinedViewportRef = (node: HTMLElement) => {
    localViewportEl = node;
    setViewportEl(node);
    assignRef(props.viewportRef, node);
    assignRef(props.viewportProps?.ref, node);
  };

  const revealTemporary = () => {
    if (mode() !== "when-scrolling") return;
    if (!metrics.isActive) {
      metrics.isActive = true;
      vZoneEl?.classList.add("is-active");
      hZoneEl?.classList.add("is-active");
    }
    window.clearTimeout(metrics.idleTimer);
    metrics.idleTimer = window.setTimeout(() => {
      if (!metrics.draggingV) vZoneEl?.classList.remove("is-active");
      if (!metrics.draggingH) hZoneEl?.classList.remove("is-active");
      if (!metrics.draggingV && !metrics.draggingH) metrics.isActive = false;
    }, IDLE_FADE_MS);
  };

  let pendingSync: {
    hasV: boolean;
    vOverflow: boolean;
    vTrackH: number;
    vClientH: number;
    vScrollH: number;
    vScrollTop: number;
    vMaxScroll: number;
    hasH: boolean;
    hOverflow: boolean;
    hTrackW: number;
    hClientW: number;
    hScrollW: number;
    hScrollLeft: number;
    hMaxScroll: number;
    dt: number;
    valid: boolean;
  } = {
    hasV: false,
    vOverflow: false,
    vTrackH: 0,
    vClientH: 0,
    vScrollH: 0,
    vScrollTop: 0,
    vMaxScroll: 0,
    hasH: false,
    hOverflow: false,
    hTrackW: 0,
    hClientW: 0,
    hScrollW: 0,
    hScrollLeft: 0,
    hMaxScroll: 0,
    dt: 0.016,
    valid: false,
  };

  const syncSubscriber: FrameSubscriber = {
    read(dt) {
      const vp = localViewportEl;
      if (!vp) {
        pendingSync.valid = false;
        return;
      }
      pendingSync.valid = true;
      pendingSync.dt = dt;

      const hasV = Boolean(vZoneEl && vTrackEl && vThumbEl);
      pendingSync.hasV = hasV;
      if (hasV) {
        const clientH = vp.clientHeight;
        const scrollH = vp.scrollHeight;
        const maxScroll = Math.max(0, scrollH - clientH);
        const overflow = maxScroll > 1 && clientH > 0;
        pendingSync.vClientH = clientH;
        pendingSync.vScrollH = scrollH;
        pendingSync.vMaxScroll = maxScroll;
        pendingSync.vOverflow = overflow;
        if (overflow) {
          pendingSync.vTrackH = vTrackEl!.clientHeight;
          pendingSync.vScrollTop = vp.scrollTop;
        }
      }

      const hasH = Boolean(props.horizontal && hZoneEl && hTrackEl && hThumbEl);
      pendingSync.hasH = hasH;
      if (hasH) {
        const clientW = vp.clientWidth;
        const scrollW = vp.scrollWidth;
        const maxScrollX = Math.max(0, scrollW - clientW);
        const overflow = maxScrollX > 1 && clientW > 0;
        pendingSync.hClientW = clientW;
        pendingSync.hScrollW = scrollW;
        pendingSync.hMaxScroll = maxScrollX;
        pendingSync.hOverflow = overflow;
        if (overflow) {
          pendingSync.hTrackW = hTrackEl!.clientWidth;
          pendingSync.hScrollLeft = vp.scrollLeft;
        }
      }
    },
    write() {
      const vp = localViewportEl;
      if (!pendingSync.valid || !vp) return false;

      let needsMoreFrames = false;
      const allowLengthEase = pendingAllowLengthEase;

      if (pendingSync.hasV && vZoneEl && vThumbEl) {
        const nextOverflow: "true" | "false" = pendingSync.vOverflow ? "true" : "false";
        if (metrics.lastVOverflow !== nextOverflow) {
          metrics.lastVOverflow = nextOverflow;
          vZoneEl.dataset.overflow = nextOverflow;
        }

        if (!pendingSync.vOverflow) {
          metrics.hasInitializedLength = false;
        } else {
          const trackH = pendingSync.vTrackH;
          if (trackH > 0) {
            const clientH = pendingSync.vClientH;
            const scrollH = pendingSync.vScrollH;
            const rawRatio = clientH / scrollH;
            const ratio = props.capThumb ? Math.min(rawRatio, CAPPED_THUMB_RATIO) : rawRatio;
            const targetLen = Math.max(MIN_THUMB_PX, Math.min(trackH, trackH * ratio));
            metrics.targetLength = targetLen;

            if (!metrics.hasInitializedLength || !allowLengthEase || prefersReducedMotion()) {
              metrics.thumbLength = targetLen;
              metrics.hasInitializedLength = true;
            } else {
              const diff = targetLen - metrics.thumbLength;
              if (Math.abs(diff) > 0.35) {
                metrics.thumbLength += diff * (1 - Math.exp(-14 * pendingSync.dt));
                needsMoreFrames = true;
              } else {
                metrics.thumbLength = targetLen;
              }
            }

            const thumbLen = metrics.thumbLength;
            const travel = Math.max(1, trackH - thumbLen);
            const progress = Math.min(
              1,
              Math.max(0, pendingSync.vScrollTop / pendingSync.vMaxScroll),
            );
            const top = progress * travel;
            metrics.thumbTop = top;

            const heightStr = `${thumbLen.toFixed(1)}px`;
            if (metrics.lastVThumbHeight !== heightStr) {
              metrics.lastVThumbHeight = heightStr;
              vThumbEl.style.height = heightStr;
            }
            const transformStr = `translate3d(0, ${(top + TRACK_INSET_PX).toFixed(1)}px, 0)`;
            if (metrics.lastVThumbTransform !== transformStr) {
              metrics.lastVThumbTransform = transformStr;
              vThumbEl.style.transform = transformStr;
            }

            if (metrics.draggingV && props.resolveGroupLabel) {
              const centerY = top + TRACK_INSET_PX + thumbLen / 2;
              const clampedY = Math.max(20, Math.min(clientH - 20, centerY));
              const bubbleTopStr = `${clampedY.toFixed(1)}px`;
              if (bubbleEl && metrics.lastBubbleTop !== bubbleTopStr) {
                metrics.lastBubbleTop = bubbleTopStr;
                bubbleEl.style.top = bubbleTopStr;
              }
              const nextLabel = props.resolveGroupLabel(
                pendingSync.vScrollTop,
                centerY / Math.max(1, clientH),
                vp,
              );
              setBubbleLabel((prev) => (prev === nextLabel ? prev : nextLabel));
            }

            if (props.renderTrackOverlay) {
              overlayScrollBus.emit({
                scrollTop: pendingSync.vScrollTop,
                scrollHeight: scrollH,
                clientHeight: clientH,
                trackHeight: trackH,
              });
              setOverlayMetrics((prev) => {
                const significantScrollHeightChange =
                  (prev.scrollHeight === 0) !== (scrollH === 0) ||
                  Math.abs(prev.scrollHeight - scrollH) > Math.max(24, prev.scrollHeight * 0.05);
                if (
                  prev.trackHeight === trackH &&
                  prev.clientHeight === clientH &&
                  !significantScrollHeightChange
                ) {
                  return prev;
                }
                return {
                  trackHeight: trackH,
                  scrollHeight: scrollH,
                  clientHeight: clientH,
                };
              });
            }
          }
        }
      }

      if (pendingSync.hasH && hZoneEl && hThumbEl) {
        const nextOverflow: "true" | "false" = pendingSync.hOverflow ? "true" : "false";
        if (metrics.lastHOverflow !== nextOverflow) {
          metrics.lastHOverflow = nextOverflow;
          hZoneEl.dataset.overflow = nextOverflow;
        }

        if (pendingSync.hOverflow) {
          const trackW = pendingSync.hTrackW;
          if (trackW > 0) {
            const rawRatio = pendingSync.hClientW / pendingSync.hScrollW;
            const ratio = props.capThumb ? Math.min(rawRatio, CAPPED_THUMB_RATIO) : rawRatio;
            const thumbW = Math.max(MIN_THUMB_PX, Math.min(trackW, trackW * ratio));
            const travel = Math.max(1, trackW - thumbW);
            const progress = Math.min(
              1,
              Math.max(0, pendingSync.hScrollLeft / pendingSync.hMaxScroll),
            );
            const left = progress * travel;
            metrics.hThumbLength = thumbW;
            metrics.hThumbLeft = left;

            const widthStr = `${thumbW.toFixed(1)}px`;
            if (metrics.lastHThumbWidth !== widthStr) {
              metrics.lastHThumbWidth = widthStr;
              hThumbEl.style.width = widthStr;
            }
            const transformStr = `translate3d(${(left + TRACK_INSET_PX).toFixed(1)}px, 0, 0)`;
            if (metrics.lastHThumbTransform !== transformStr) {
              metrics.lastHThumbTransform = transformStr;
              hThumbEl.style.transform = transformStr;
            }
          }
        }
      }

      if (!needsMoreFrames) pendingAllowLengthEase = false;
      return needsMoreFrames;
    },
  };

  const syncScrollbars = (allowLengthEase: boolean) => {
    if (allowLengthEase) pendingAllowLengthEase = true;
    scheduleSharedFrame(syncSubscriber);
  };

  createEffect(
    () => ({
      vp: viewportEl(),
      capThumb: Boolean(props.capThumb),
      horizontal: Boolean(props.horizontal),
      hasOverlay: Boolean(props.renderTrackOverlay),
      hasGroupLabel: Boolean(props.resolveGroupLabel),
    }),
    ({ vp }) => {
      if (!vp) return;
      syncScrollbars(false);

      if (typeof ResizeObserver === "undefined") return;
      const ro = new ResizeObserver(() => syncScrollbars(true));
      const observedChildren = new Set<Element>();
      const syncObservedChildren = () => {
        const current = new Set(Array.from(vp.children));
        for (const el of observedChildren) {
          if (!current.has(el)) {
            ro.unobserve(el);
            observedChildren.delete(el);
          }
        }
        for (const el of current) {
          if (!observedChildren.has(el)) {
            ro.observe(el);
            observedChildren.add(el);
          }
        }
      };

      ro.observe(vp);
      syncObservedChildren();
      if (vTrackEl) ro.observe(vTrackEl);

      let mo: MutationObserver | null = null;
      if (typeof MutationObserver !== "undefined") {
        // Only observe direct children so virtualized subtree mutations inside the viewport
        // never trigger MutationObserver work; ResizeObserver tracks height changes directly.
        mo = new MutationObserver(() => {
          syncObservedChildren();
          syncScrollbars(true);
        });
        mo.observe(vp, { childList: true });
      }

      return () => {
        ro.disconnect();
        mo?.disconnect();
      };
    },
  );

  onCleanup(() => {
    window.clearTimeout(metrics.idleTimer);
    window.cancelAnimationFrame(metrics.pagingCancel);
    if (pointerFrame) window.cancelAnimationFrame(pointerFrame);
    cancelSharedFrame(syncSubscriber);
    assignRef(props.viewportRef, null);
    assignRef(props.viewportProps?.ref, null);
  });

  const handleViewportScroll: JSX.EventHandler<HTMLElement, Event> = (event) => {
    revealTemporary();
    syncScrollbars(false);
    callEventHandler(props.onScroll, event);
  };

  const handleVThumbPointerDown: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = localViewportEl;
    if (!vp) return;
    event.preventDefault();
    event.stopPropagation();
    metrics.draggingV = true;
    metrics.dragStartPos = event.clientY;
    metrics.dragStartScroll = vp.scrollTop;
    vZoneEl?.classList.add("is-dragging");
    setDraggingV(true);
    event.currentTarget.setPointerCapture?.(event.pointerId);
    syncScrollbars(false);
  };

  const handleVThumbPointerMove: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = localViewportEl;
    const vTrack = vTrackEl;
    if (!metrics.draggingV || !vp || !vTrack) return;
    const travel = Math.max(1, vTrack.clientHeight - metrics.thumbLength);
    const maxScroll = Math.max(1, vp.scrollHeight - vp.clientHeight);
    const delta = event.clientY - metrics.dragStartPos;
    vp.scrollTop = Math.max(
      0,
      Math.min(maxScroll, metrics.dragStartScroll + (delta / travel) * maxScroll),
    );
    syncScrollbars(false);
  };

  const endVDrag = () => {
    if (!metrics.draggingV) return;
    metrics.draggingV = false;
    vZoneEl?.classList.remove("is-dragging");
    setDraggingV(false);
    setBubbleLabel(null);
    revealTemporary();
  };

  const handleVTrackPointerDown: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = localViewportEl;
    const vTrack = vTrackEl;
    if (!vp || !vTrack || event.target === vThumbEl) return;
    event.preventDefault();
    const rect = vTrack.getBoundingClientRect();
    const clickY = event.clientY - rect.top;
    const direction = clickY < metrics.thumbTop ? -1 : 1;
    const page = vp.clientHeight * 0.9;
    const maxScroll = Math.max(0, vp.scrollHeight - vp.clientHeight);
    const target = Math.max(0, Math.min(maxScroll, vp.scrollTop + direction * page));

    window.cancelAnimationFrame(metrics.pagingCancel);
    if (prefersReducedMotion()) {
      vp.scrollTop = target;
      return;
    }
    const start = vp.scrollTop;
    const t0 = performance.now();
    const step = (now: number) => {
      const p = Math.min(1, (now - t0) / TRACK_PAGE_MS);
      const eased = 1 - Math.pow(1 - p, 3);
      vp.scrollTop = start + (target - start) * eased;
      if (p < 1) {
        metrics.pagingCancel = window.requestAnimationFrame(step);
      }
    };
    metrics.pagingCancel = window.requestAnimationFrame(step);
  };

  const handleHThumbPointerDown: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = localViewportEl;
    if (!vp) return;
    event.preventDefault();
    event.stopPropagation();
    metrics.draggingH = true;
    metrics.dragStartPos = event.clientX;
    metrics.dragStartScroll = vp.scrollLeft;
    hZoneEl?.classList.add("is-dragging");
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handleHThumbPointerMove: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = localViewportEl;
    const hTrack = hTrackEl;
    if (!metrics.draggingH || !vp || !hTrack) return;
    const travel = Math.max(1, hTrack.clientWidth - metrics.hThumbLength);
    const maxScrollX = Math.max(1, vp.scrollWidth - vp.clientWidth);
    const delta = event.clientX - metrics.dragStartPos;
    vp.scrollLeft = Math.max(
      0,
      Math.min(maxScrollX, metrics.dragStartScroll + (delta / travel) * maxScrollX),
    );
    syncScrollbars(false);
  };

  const endHDrag = () => {
    if (!metrics.draggingH) return;
    metrics.draggingH = false;
    hZoneEl?.classList.remove("is-dragging");
    revealTemporary();
  };

  const handleHTrackPointerDown: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = localViewportEl;
    const hTrack = hTrackEl;
    if (!vp || !hTrack || event.target === hThumbEl) return;
    event.preventDefault();
    const rect = hTrack.getBoundingClientRect();
    const clickX = event.clientX - rect.left;
    const direction = clickX < metrics.hThumbLeft ? -1 : 1;
    const page = vp.clientWidth * 0.9;
    const maxScrollX = Math.max(0, vp.scrollWidth - vp.clientWidth);
    const target = Math.max(0, Math.min(maxScrollX, vp.scrollLeft + direction * page));
    vp.scrollTo({ left: target, behavior: prefersReducedMotion() ? "auto" : "smooth" });
  };

  const viewportClass = () =>
    cn("cs-scroll-viewport min-h-0 min-w-0 flex-auto", props.viewportClassName);

  const overlayContext: ScrollTrackOverlayContext = {
    get viewport() {
      return viewportEl();
    },
    get trackHeight() {
      return overlayMetrics().trackHeight;
    },
    scrollTop: 0,
    get scrollHeight() {
      return overlayMetrics().scrollHeight;
    },
    get clientHeight() {
      return overlayMetrics().clientHeight;
    },
    get zoneHovered() {
      return zoneHovered();
    },
    get dragging() {
      return draggingV();
    },
    pointerY: null,
    subscribeScroll: overlayScrollBus.subscribe,
    subscribePointerY: overlayPointerBus.subscribe,
  };

  return (
    <div class={cn("relative flex min-h-0 flex-col", props.class)}>
      <Switch
        fallback={
          <div
            {...props.viewportProps}
            ref={setCombinedViewportRef}
            onScroll={handleViewportScroll}
            class={viewportClass()}
          >
            {props.children}
          </div>
        }
      >
        <Match when={props.as === "section"}>
          <section
            {...props.viewportProps}
            ref={setCombinedViewportRef}
            onScroll={handleViewportScroll}
            class={viewportClass()}
          >
            {props.children}
          </section>
        </Match>
        <Match when={props.as === "aside"}>
          <aside
            {...props.viewportProps}
            ref={setCombinedViewportRef}
            onScroll={handleViewportScroll}
            class={viewportClass()}
          >
            {props.children}
          </aside>
        </Match>
        <Match when={props.as === "pre"}>
          <pre
            {...props.viewportProps}
            ref={setCombinedViewportRef}
            onScroll={handleViewportScroll}
            class={viewportClass()}
          >
            {props.children}
          </pre>
        </Match>
      </Switch>

      <div
        ref={(el) => {
          vZoneEl = el;
        }}
        aria-hidden="true"
        data-mode={mode()}
        data-overflow="false"
        class={cn(
          "cs-sb-vzone",
          props.menuLane && "is-menu-lane",
          props.renderTrackOverlay && "has-overlay",
        )}
        onPointerEnter={(event) => {
          setZoneHovered(true);
          if (props.renderTrackOverlay && vTrackEl) {
            const top = vTrackEl.getBoundingClientRect().top;
            trackTop = top;
            emitOverlayPointerY(event.clientY - top);
          }
          revealTemporary();
        }}
        onPointerMove={(event) => {
          if (!props.renderTrackOverlay || !vTrackEl) return;
          const top = trackTop ?? vTrackEl.getBoundingClientRect().top;
          trackTop = top;
          emitOverlayPointerY(event.clientY - top);
        }}
        onPointerLeave={() => {
          setZoneHovered(false);
          trackTop = null;
          if (props.renderTrackOverlay) emitOverlayPointerY(null);
          revealTemporary();
        }}
      >
        <div
          ref={(el) => {
            vTrackEl = el;
          }}
          class="cs-sb-vtrack"
          onPointerDown={handleVTrackPointerDown}
        />
        <div
          ref={(el) => {
            vThumbEl = el;
          }}
          class="cs-sb-vthumb"
          onPointerDown={handleVThumbPointerDown}
          onPointerMove={handleVThumbPointerMove}
          onPointerUp={endVDrag}
          onPointerCancel={endVDrag}
        />
        <Show when={Boolean(props.renderTrackOverlay)}>
          {props.renderTrackOverlay?.(overlayContext)}
        </Show>
      </div>

      <Show when={Boolean(props.resolveGroupLabel)}>
        <div
          ref={(el) => {
            bubbleEl = el;
          }}
          aria-hidden="true"
          class={cn("cs-sb-bubble", draggingV() && bubbleLabel() && "is-visible")}
        >
          {bubbleLabel() ?? ""}
        </div>
      </Show>

      <Show when={props.horizontal}>
        <div
          ref={(el) => {
            hZoneEl = el;
          }}
          aria-hidden="true"
          data-mode={mode()}
          data-overflow="false"
          class="cs-sb-hzone"
          onPointerEnter={revealTemporary}
          onPointerLeave={revealTemporary}
        >
          <div
            ref={(el) => {
              hTrackEl = el;
            }}
            class="cs-sb-htrack"
            onPointerDown={handleHTrackPointerDown}
          />
          <div
            ref={(el) => {
              hThumbEl = el;
            }}
            class="cs-sb-hthumb"
            onPointerDown={handleHThumbPointerDown}
            onPointerMove={handleHThumbPointerMove}
            onPointerUp={endHDrag}
            onPointerCancel={endHDrag}
          />
        </div>
      </Show>
    </div>
  );
}

// ---------------------------------------------------------------------------
// StickyHorizontalScroll (032 Section 4)
// Keeps the horizontal scrollbar pinned to the bottom of the vertical viewport
// while a wide table or code block is taller than the screen, drawing an opaque
// light/dark thumb with a 2px surface ring while stuck over content.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Batched rAF coordinator for StickyHorizontalScroll
// Separates all DOM reads from DOM writes across all mounted instances and shares
// one passive scroll listener per scroll parent to eliminate layout thrashing.
// ---------------------------------------------------------------------------

interface StickyScrollInstance {
  host: HTMLDivElement;
  viewport: HTMLDivElement;
  zone: HTMLDivElement;
  track: HTMLDivElement;
  thumb: HTMLDivElement;
  scrollParent: ScrollParent;
  drag: {
    dragging: boolean;
    startX: number;
    startScroll: number;
    thumbW: number;
    thumbLeft: number;
    idleTimer: number;
    wasStuck: boolean;
  };
  revealTemporary: () => void;
  hasOverflow: boolean;
  needsOverflowMeasure: boolean;
  lastOverflowAttr: string;
  lastThumbW: number;
  lastThumbLeft: number;
}

interface StickyReadSnapshot {
  instance: StickyScrollInstance;
  hasOverflow: boolean;
  thumbW: number;
  thumbLeft: number;
  updateThumb: boolean;
  isStuck: boolean;
}

const dirtyStickyInstances = new Set<StickyScrollInstance>();
let stickyFlushRafId = 0;

const stickyParentSubscriptions = new WeakMap<
  ScrollParent,
  {
    instances: Set<StickyScrollInstance>;
    onScroll: () => void;
  }
>();

function flushStickyInstances(): void {
  stickyFlushRafId = 0;
  if (dirtyStickyInstances.size === 0) return;

  const pending = Array.from(dirtyStickyInstances);
  dirtyStickyInstances.clear();

  // Phase 1: Batch all DOM reads (getBoundingClientRect, scrollWidth, clientWidth).
  const parentBottoms = new Map<ScrollParent, number>();
  const reads: StickyReadSnapshot[] = [];

  for (const instance of pending) {
    const { host, viewport: vp, track, scrollParent } = instance;
    if (!host.isConnected || !vp.isConnected) continue;

    let hasOverflow = instance.hasOverflow;
    let thumbW = instance.drag.thumbW;
    let thumbLeft = instance.drag.thumbLeft;
    let updateThumb = false;

    if (instance.needsOverflowMeasure) {
      instance.needsOverflowMeasure = false;
      const clientW = vp.clientWidth;
      const scrollW = vp.scrollWidth;
      const maxScrollX = Math.max(0, scrollW - clientW);
      hasOverflow = maxScrollX > 1 && clientW > 0;
      instance.hasOverflow = hasOverflow;

      if (hasOverflow) {
        const trackW = track.clientWidth;
        if (trackW > 0) {
          const ratio = clientW / scrollW;
          thumbW = Math.max(MIN_THUMB_PX, Math.min(trackW, trackW * ratio));
          const travel = Math.max(1, trackW - thumbW);
          const progress = Math.min(1, Math.max(0, vp.scrollLeft / maxScrollX));
          thumbLeft = progress * travel;
          updateThumb = true;
        }
      }
    }

    let isStuck = false;
    if (hasOverflow) {
      let parentBottom = parentBottoms.get(scrollParent);
      if (parentBottom === undefined) {
        parentBottom = isWindowScrollParent(scrollParent)
          ? window.innerHeight
          : scrollParent.getBoundingClientRect().bottom;
        parentBottoms.set(scrollParent, parentBottom);
      }
      const hostRect = host.getBoundingClientRect();
      isStuck = hostRect.bottom > parentBottom - 2 && hostRect.top < parentBottom - 24;
    }

    reads.push({
      instance,
      hasOverflow,
      thumbW,
      thumbLeft,
      updateThumb,
      isStuck,
    });
  }

  // Phase 2: Batch all DOM writes (zero layout reads after this point).
  for (const snapshot of reads) {
    const { instance, hasOverflow, thumbW, thumbLeft, updateThumb, isStuck } = snapshot;
    const { zone, thumb, drag } = instance;
    const overflowAttr = hasOverflow ? "true" : "false";

    if (instance.lastOverflowAttr !== overflowAttr) {
      instance.lastOverflowAttr = overflowAttr;
      zone.dataset.overflow = overflowAttr;
    }

    if (!hasOverflow) {
      if (drag.wasStuck) {
        zone.classList.remove("is-stuck");
        drag.wasStuck = false;
      }
      continue;
    }

    if (updateThumb) {
      drag.thumbW = thumbW;
      drag.thumbLeft = thumbLeft;
      const roundedW = Math.round(thumbW * 10) / 10;
      const roundedLeft = Math.round(thumbLeft * 10) / 10;
      if (instance.lastThumbW !== roundedW) {
        instance.lastThumbW = roundedW;
        thumb.style.width = `${roundedW.toFixed(1)}px`;
      }
      if (instance.lastThumbLeft !== roundedLeft) {
        instance.lastThumbLeft = roundedLeft;
        thumb.style.transform = `translate3d(${(roundedLeft + TRACK_INSET_PX).toFixed(1)}px, 0, 0)`;
      }
    }

    if (drag.wasStuck !== isStuck) {
      zone.classList.toggle("is-stuck", isStuck);
      if (isStuck) instance.revealTemporary();
      drag.wasStuck = isStuck;
    }
  }
}

function scheduleStickySync(instance: StickyScrollInstance, measureOverflow: boolean): void {
  if (measureOverflow) instance.needsOverflowMeasure = true;
  if (!measureOverflow && !instance.hasOverflow) return;
  dirtyStickyInstances.add(instance);
  if (!stickyFlushRafId && typeof window !== "undefined") {
    stickyFlushRafId = window.requestAnimationFrame(flushStickyInstances);
  }
}

function subscribeStickyParent(
  scrollParent: ScrollParent,
  instance: StickyScrollInstance,
): () => void {
  let group = stickyParentSubscriptions.get(scrollParent);
  if (!group) {
    const instances = new Set<StickyScrollInstance>();
    const onScroll = () => {
      instances.forEach((item) => {
        if (item.hasOverflow) scheduleStickySync(item, false);
      });
    };
    group = { instances, onScroll };
    stickyParentSubscriptions.set(scrollParent, group);
    scrollParent.addEventListener("scroll", onScroll, { passive: true });
  }
  group.instances.add(instance);
  return () => {
    const current = stickyParentSubscriptions.get(scrollParent);
    if (!current) return;
    current.instances.delete(instance);
    if (current.instances.size === 0) {
      scrollParent.removeEventListener("scroll", current.onScroll);
      stickyParentSubscriptions.delete(scrollParent);
    }
  };
}

export interface StickyHorizontalScrollProps {
  class?: JSX.ClassValue;
  viewportClassName?: string;
  viewportProps?: Omit<JSX.HTMLAttributes<HTMLDivElement>, "class" | "onScroll" | "children">;
  children: JSX.Element;
}

export function StickyHorizontalScroll(props: StickyHorizontalScrollProps): JSX.Element {
  const mode = useScrollbarDisplayMode();
  let hostEl: HTMLDivElement | undefined;
  let viewportEl: HTMLDivElement | undefined;
  let zoneEl: HTMLDivElement | undefined;
  let trackEl: HTMLDivElement | undefined;
  let thumbEl: HTMLDivElement | undefined;
  let instance: StickyScrollInstance | null = null;

  const drag = {
    dragging: false,
    startX: 0,
    startScroll: 0,
    thumbW: MIN_THUMB_PX,
    thumbLeft: 0,
    idleTimer: 0,
    wasStuck: false,
  };

  const revealTemporary = () => {
    if (mode() !== "when-scrolling") return;
    zoneEl?.classList.add("is-active");
    window.clearTimeout(drag.idleTimer);
    drag.idleTimer = window.setTimeout(() => {
      if (!drag.dragging) zoneEl?.classList.remove("is-active");
    }, IDLE_FADE_MS);
  };

  const scheduleMeasure = () => {
    if (instance) {
      scheduleStickySync(instance, true);
    }
  };

  onSettled(() => {
    const host = hostEl;
    const vp = viewportEl;
    const zone = zoneEl;
    const track = trackEl;
    const thumb = thumbEl;
    if (!host || !vp || !zone || !track || !thumb) return;

    const scrollParent = findScrollParent(host);
    const nextInstance: StickyScrollInstance = {
      host,
      viewport: vp,
      zone,
      track,
      thumb,
      scrollParent,
      drag,
      revealTemporary,
      hasOverflow: false,
      needsOverflowMeasure: true,
      lastOverflowAttr: "false",
      lastThumbW: -1,
      lastThumbLeft: -1,
    };
    instance = nextInstance;

    let unsubscribeParent = subscribeStickyParent(scrollParent, nextInstance);
    scheduleStickySync(nextInstance, true);

    const onResize = () => {
      const nextParent = findScrollParent(host);
      if (nextParent !== nextInstance.scrollParent) {
        unsubscribeParent();
        nextInstance.scrollParent = nextParent;
        unsubscribeParent = subscribeStickyParent(nextParent, nextInstance);
      }
      scheduleStickySync(nextInstance, true);
    };
    window.addEventListener("resize", onResize, { passive: true });

    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(() => scheduleStickySync(nextInstance, true));
      ro.observe(vp);
      if (vp.firstElementChild) ro.observe(vp.firstElementChild);
    }

    return () => {
      unsubscribeParent();
      dirtyStickyInstances.delete(nextInstance);
      instance = null;
      window.removeEventListener("resize", onResize);
      ro?.disconnect();
    };
  });

  onCleanup(() => {
    window.clearTimeout(drag.idleTimer);
    assignRef(props.viewportProps?.ref, null);
  });

  const handleThumbPointerDown: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = viewportEl;
    if (!vp) return;
    event.preventDefault();
    event.stopPropagation();
    drag.dragging = true;
    drag.startX = event.clientX;
    drag.startScroll = vp.scrollLeft;
    zoneEl?.classList.add("is-dragging");
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handleThumbPointerMove: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = viewportEl;
    const track = trackEl;
    if (!drag.dragging || !vp || !track) return;
    const travel = Math.max(1, track.clientWidth - drag.thumbW);
    const maxScrollX = Math.max(1, vp.scrollWidth - vp.clientWidth);
    const delta = event.clientX - drag.startX;
    vp.scrollLeft = Math.max(
      0,
      Math.min(maxScrollX, drag.startScroll + (delta / travel) * maxScrollX),
    );
    scheduleMeasure();
  };

  const endDrag = () => {
    if (!drag.dragging) return;
    drag.dragging = false;
    zoneEl?.classList.remove("is-dragging");
    revealTemporary();
  };

  const handleTrackPointerDown: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const vp = viewportEl;
    const track = trackEl;
    if (!vp || !track || event.target === thumbEl) return;
    event.preventDefault();
    const rect = track.getBoundingClientRect();
    const clickX = event.clientX - rect.left;
    const direction = clickX < drag.thumbLeft ? -1 : 1;
    const page = vp.clientWidth * 0.9;
    const maxScrollX = Math.max(0, vp.scrollWidth - vp.clientWidth);
    const target = Math.max(0, Math.min(maxScrollX, vp.scrollLeft + direction * page));
    vp.scrollTo({ left: target, behavior: prefersReducedMotion() ? "auto" : "smooth" });
  };

  return (
    <div
      ref={(el) => {
        hostEl = el;
      }}
      class={cn("relative min-w-0", props.class)}
    >
      <div
        {...props.viewportProps}
        ref={(node) => {
          viewportEl = node;
          assignRef(props.viewportProps?.ref, node);
        }}
        onScroll={() => {
          revealTemporary();
          scheduleMeasure();
        }}
        class={cn("cs-scroll-viewport overflow-x-auto", props.viewportClassName)}
      >
        {props.children}
      </div>
      <div
        ref={(el) => {
          zoneEl = el;
        }}
        aria-hidden="true"
        data-mode={mode()}
        data-overflow="false"
        class="cs-sb-hzone is-sticky"
        onPointerEnter={revealTemporary}
        onPointerLeave={revealTemporary}
      >
        <div
          ref={(el) => {
            trackEl = el;
          }}
          class="cs-sb-htrack"
          onPointerDown={handleTrackPointerDown}
        />
        <div
          ref={(el) => {
            thumbEl = el;
          }}
          class="cs-sb-hthumb"
          onPointerDown={handleThumbPointerDown}
          onPointerMove={handleThumbPointerMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
        />
      </div>
    </div>
  );
}
