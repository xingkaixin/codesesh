import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type ComponentPropsWithoutRef,
  type HTMLAttributes,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
  type Ref,
  type UIEventHandler,
} from "react";
import { cn } from "../../lib/utils";
import { findScrollParent, isWindowScrollParent } from "../session-detail/scroll-behavior";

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

let cachedDisplayMode: ScrollbarDisplayMode | null = null;
const modeListeners = new Set<() => void>();
let modeProbeBound = false;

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

function refreshDisplayMode(): void {
  const next = measureScrollbarDisplayMode();
  if (next === cachedDisplayMode) return;
  cachedDisplayMode = next;
  modeListeners.forEach((listener) => listener());
}

function ensureDisplayModeListeners(): void {
  if (modeProbeBound || typeof window === "undefined") return;
  modeProbeBound = true;
  window.addEventListener("resize", refreshDisplayMode, { passive: true });
  window.addEventListener("focus", refreshDisplayMode, { passive: true });
}

function subscribeDisplayMode(listener: () => void): () => void {
  ensureDisplayModeListeners();
  modeListeners.add(listener);
  return () => modeListeners.delete(listener);
}

function getDisplayModeSnapshot(): ScrollbarDisplayMode {
  if (cachedDisplayMode === null) {
    cachedDisplayMode = measureScrollbarDisplayMode();
  }
  return cachedDisplayMode;
}

export function useScrollbarDisplayMode(): ScrollbarDisplayMode {
  return useSyncExternalStore(subscribeDisplayMode, getDisplayModeSnapshot, () => "when-scrolling");
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function assignRef<T>(ref: Ref<T> | undefined, value: T | null): void {
  if (!ref) return;
  if (typeof ref === "function") ref(value);
  else ref.current = value;
}

// ---------------------------------------------------------------------------
// Single shared requestAnimationFrame loop across all mounted ScrollAreas (032 #9)
// ---------------------------------------------------------------------------

type FrameSubscriber = (dtSeconds: number) => boolean;

const activeFrameSubscribers = new Set<FrameSubscriber>();
let sharedRafId = 0;
let lastFrameTime = 0;

function runSharedFrame(now: number): void {
  sharedRafId = 0;
  const dt = lastFrameTime ? Math.min(0.05, Math.max(0.001, (now - lastFrameTime) / 1000)) : 0.016;
  lastFrameTime = now;

  for (const subscriber of activeFrameSubscribers) {
    if (!subscriber(dt)) {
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

export interface ScrollTrackOverlayContext {
  viewport: HTMLElement | null;
  trackHeight: number;
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
  zoneHovered: boolean;
  dragging: boolean;
  pointerY: number | null;
}

export interface ScrollAreaProps {
  as?: "div" | "section" | "aside" | "pre";
  className?: string;
  viewportClassName?: string;
  viewportRef?: Ref<HTMLElement>;
  viewportProps?: Omit<HTMLAttributes<HTMLElement>, "className" | "onScroll" | "children">;
  onScroll?: UIEventHandler<HTMLElement>;
  capThumb?: boolean;
  menuLane?: boolean;
  horizontal?: boolean;
  resolveGroupLabel?: (
    scrollTop: number,
    thumbCenterRatio: number,
    viewport: HTMLElement,
  ) => string | null;
  renderTrackOverlay?: (context: ScrollTrackOverlayContext) => ReactNode;
  children: ReactNode;
}

export function ScrollArea({
  as = "div",
  className,
  viewportClassName,
  viewportRef,
  viewportProps,
  onScroll,
  capThumb = false,
  menuLane = false,
  horizontal = false,
  resolveGroupLabel,
  renderTrackOverlay,
  children,
}: ScrollAreaProps) {
  const mode = useScrollbarDisplayMode();
  const localViewportRef = useRef<HTMLElement | null>(null);
  const vZoneRef = useRef<HTMLDivElement | null>(null);
  const vTrackRef = useRef<HTMLDivElement | null>(null);
  const vThumbRef = useRef<HTMLDivElement | null>(null);
  const hZoneRef = useRef<HTMLDivElement | null>(null);
  const hTrackRef = useRef<HTMLDivElement | null>(null);
  const hThumbRef = useRef<HTMLDivElement | null>(null);
  const bubbleRef = useRef<HTMLDivElement | null>(null);

  const metricsRef = useRef({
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
  });

  const [viewportEl, setViewportEl] = useState<HTMLElement | null>(null);
  const [zoneHovered, setZoneHovered] = useState(false);
  const [draggingV, setDraggingV] = useState(false);
  const [pointerY, setPointerY] = useState<number | null>(null);
  const [bubbleLabel, setBubbleLabel] = useState<string | null>(null);
  const [overlayMetrics, setOverlayMetrics] = useState<{
    trackHeight: number;
    scrollTop: number;
    scrollHeight: number;
    clientHeight: number;
  }>({ trackHeight: 0, scrollTop: 0, scrollHeight: 0, clientHeight: 0 });

  const setCombinedViewportRef = useCallback(
    (node: HTMLElement | null) => {
      localViewportRef.current = node;
      setViewportEl(node);
      assignRef(viewportRef, node);
    },
    [viewportRef],
  );

  const revealTemporary = useCallback(() => {
    const vZone = vZoneRef.current;
    const hZone = hZoneRef.current;
    if (mode !== "when-scrolling") return;
    vZone?.classList.add("is-active");
    hZone?.classList.add("is-active");
    window.clearTimeout(metricsRef.current.idleTimer);
    metricsRef.current.idleTimer = window.setTimeout(() => {
      if (!metricsRef.current.draggingV) vZoneRef.current?.classList.remove("is-active");
      if (!metricsRef.current.draggingH) hZoneRef.current?.classList.remove("is-active");
    }, IDLE_FADE_MS);
  }, [mode]);

  const syncFrameRef = useRef<FrameSubscriber | null>(null);

  const syncScrollbars = useCallback(
    (allowLengthEase: boolean) => {
      const subscriber: FrameSubscriber = (dt) => {
        const vp = localViewportRef.current;
        const vZone = vZoneRef.current;
        const vTrack = vTrackRef.current;
        const vThumb = vThumbRef.current;
        if (!vp) return false;

        let needsMoreFrames = false;

        // Vertical axis
        if (vZone && vTrack && vThumb) {
          const clientH = vp.clientHeight;
          const scrollH = vp.scrollHeight;
          const maxScroll = Math.max(0, scrollH - clientH);

          if (maxScroll <= 1 || clientH <= 0) {
            vZone.dataset.overflow = "false";
            metricsRef.current.hasInitializedLength = false;
          } else {
            vZone.dataset.overflow = "true";
            const trackH = vTrack.clientHeight;
            if (trackH > 0) {
              const rawRatio = clientH / scrollH;
              const ratio = capThumb ? Math.min(rawRatio, CAPPED_THUMB_RATIO) : rawRatio;
              const targetLen = Math.max(MIN_THUMB_PX, Math.min(trackH, trackH * ratio));
              metricsRef.current.targetLength = targetLen;

              if (
                !metricsRef.current.hasInitializedLength ||
                !allowLengthEase ||
                prefersReducedMotion()
              ) {
                metricsRef.current.thumbLength = targetLen;
                metricsRef.current.hasInitializedLength = true;
              } else {
                const diff = targetLen - metricsRef.current.thumbLength;
                if (Math.abs(diff) > 0.35) {
                  metricsRef.current.thumbLength += diff * (1 - Math.exp(-14 * dt));
                  needsMoreFrames = true;
                } else {
                  metricsRef.current.thumbLength = targetLen;
                }
              }

              const thumbLen = metricsRef.current.thumbLength;
              const travel = Math.max(1, trackH - thumbLen);
              const progress = Math.min(1, Math.max(0, vp.scrollTop / maxScroll));
              const top = progress * travel;
              metricsRef.current.thumbTop = top;

              vThumb.style.height = `${thumbLen.toFixed(1)}px`;
              vThumb.style.transform = `translate3d(0, ${(top + TRACK_INSET_PX).toFixed(1)}px, 0)`;

              if (metricsRef.current.draggingV && resolveGroupLabel) {
                const centerY = top + TRACK_INSET_PX + thumbLen / 2;
                const clampedY = Math.max(20, Math.min(clientH - 20, centerY));
                if (bubbleRef.current) {
                  bubbleRef.current.style.top = `${clampedY.toFixed(1)}px`;
                }
                const nextLabel = resolveGroupLabel(
                  vp.scrollTop,
                  centerY / Math.max(1, clientH),
                  vp,
                );
                setBubbleLabel((prev) => (prev === nextLabel ? prev : nextLabel));
              }

              if (renderTrackOverlay) {
                setOverlayMetrics((prev) =>
                  prev.trackHeight === trackH &&
                  Math.abs(prev.scrollTop - vp.scrollTop) < 1 &&
                  prev.scrollHeight === scrollH &&
                  prev.clientHeight === clientH
                    ? prev
                    : {
                        trackHeight: trackH,
                        scrollTop: vp.scrollTop,
                        scrollHeight: scrollH,
                        clientHeight: clientH,
                      },
                );
              }
            }
          }
        }

        // Optional horizontal axis
        if (horizontal && hZoneRef.current && hTrackRef.current && hThumbRef.current) {
          const hZone = hZoneRef.current;
          const hTrack = hTrackRef.current;
          const hThumb = hThumbRef.current;
          const clientW = vp.clientWidth;
          const scrollW = vp.scrollWidth;
          const maxScrollX = Math.max(0, scrollW - clientW);

          if (maxScrollX <= 1 || clientW <= 0) {
            hZone.dataset.overflow = "false";
          } else {
            hZone.dataset.overflow = "true";
            const trackW = hTrack.clientWidth;
            if (trackW > 0) {
              const rawRatio = clientW / scrollW;
              const ratio = capThumb ? Math.min(rawRatio, CAPPED_THUMB_RATIO) : rawRatio;
              const thumbW = Math.max(MIN_THUMB_PX, Math.min(trackW, trackW * ratio));
              const travel = Math.max(1, trackW - thumbW);
              const progress = Math.min(1, Math.max(0, vp.scrollLeft / maxScrollX));
              const left = progress * travel;
              metricsRef.current.hThumbLength = thumbW;
              metricsRef.current.hThumbLeft = left;
              hThumb.style.width = `${thumbW.toFixed(1)}px`;
              hThumb.style.transform = `translate3d(${(left + TRACK_INSET_PX).toFixed(1)}px, 0, 0)`;
            }
          }
        }

        return needsMoreFrames;
      };

      if (syncFrameRef.current) cancelSharedFrame(syncFrameRef.current);
      syncFrameRef.current = subscriber;
      scheduleSharedFrame(subscriber);
    },
    [capThumb, horizontal, renderTrackOverlay, resolveGroupLabel],
  );

  useLayoutEffect(() => {
    const vp = localViewportRef.current;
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
    if (vTrackRef.current) ro.observe(vTrackRef.current);

    let mo: MutationObserver | null = null;
    if (typeof MutationObserver !== "undefined") {
      mo = new MutationObserver(() => {
        syncObservedChildren();
        syncScrollbars(true);
      });
      mo.observe(vp, { childList: true, subtree: Boolean(renderTrackOverlay) });
    }

    return () => {
      ro.disconnect();
      mo?.disconnect();
    };
  }, [renderTrackOverlay, syncScrollbars]);

  useEffect(() => {
    const metrics = metricsRef.current;
    return () => {
      window.clearTimeout(metrics.idleTimer);
      window.cancelAnimationFrame(metrics.pagingCancel);
      if (syncFrameRef.current) cancelSharedFrame(syncFrameRef.current);
    };
  }, []);

  const handleViewportScroll: UIEventHandler<HTMLElement> = (event) => {
    revealTemporary();
    syncScrollbars(false);
    onScroll?.(event);
  };

  const handleVThumbPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = localViewportRef.current;
    if (!vp) return;
    event.preventDefault();
    event.stopPropagation();
    metricsRef.current.draggingV = true;
    metricsRef.current.dragStartPos = event.clientY;
    metricsRef.current.dragStartScroll = vp.scrollTop;
    vZoneRef.current?.classList.add("is-dragging");
    setDraggingV(true);
    event.currentTarget.setPointerCapture?.(event.pointerId);
    syncScrollbars(false);
  };

  const handleVThumbPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = localViewportRef.current;
    const vTrack = vTrackRef.current;
    if (!metricsRef.current.draggingV || !vp || !vTrack) return;
    const travel = Math.max(1, vTrack.clientHeight - metricsRef.current.thumbLength);
    const maxScroll = Math.max(1, vp.scrollHeight - vp.clientHeight);
    const delta = event.clientY - metricsRef.current.dragStartPos;
    vp.scrollTop = Math.max(
      0,
      Math.min(maxScroll, metricsRef.current.dragStartScroll + (delta / travel) * maxScroll),
    );
    syncScrollbars(false);
  };

  const endVDrag = () => {
    if (!metricsRef.current.draggingV) return;
    metricsRef.current.draggingV = false;
    vZoneRef.current?.classList.remove("is-dragging");
    setDraggingV(false);
    setBubbleLabel(null);
    revealTemporary();
  };

  const handleVTrackPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = localViewportRef.current;
    const vTrack = vTrackRef.current;
    if (!vp || !vTrack || event.target === vThumbRef.current) return;
    event.preventDefault();
    const rect = vTrack.getBoundingClientRect();
    const clickY = event.clientY - rect.top;
    const direction = clickY < metricsRef.current.thumbTop ? -1 : 1;
    const page = vp.clientHeight * 0.9;
    const maxScroll = Math.max(0, vp.scrollHeight - vp.clientHeight);
    const target = Math.max(0, Math.min(maxScroll, vp.scrollTop + direction * page));

    window.cancelAnimationFrame(metricsRef.current.pagingCancel);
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
        metricsRef.current.pagingCancel = window.requestAnimationFrame(step);
      }
    };
    metricsRef.current.pagingCancel = window.requestAnimationFrame(step);
  };

  const handleHThumbPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = localViewportRef.current;
    if (!vp) return;
    event.preventDefault();
    event.stopPropagation();
    metricsRef.current.draggingH = true;
    metricsRef.current.dragStartPos = event.clientX;
    metricsRef.current.dragStartScroll = vp.scrollLeft;
    hZoneRef.current?.classList.add("is-dragging");
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handleHThumbPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = localViewportRef.current;
    const hTrack = hTrackRef.current;
    if (!metricsRef.current.draggingH || !vp || !hTrack) return;
    const travel = Math.max(1, hTrack.clientWidth - metricsRef.current.hThumbLength);
    const maxScrollX = Math.max(1, vp.scrollWidth - vp.clientWidth);
    const delta = event.clientX - metricsRef.current.dragStartPos;
    vp.scrollLeft = Math.max(
      0,
      Math.min(maxScrollX, metricsRef.current.dragStartScroll + (delta / travel) * maxScrollX),
    );
    syncScrollbars(false);
  };

  const endHDrag = () => {
    if (!metricsRef.current.draggingH) return;
    metricsRef.current.draggingH = false;
    hZoneRef.current?.classList.remove("is-dragging");
    revealTemporary();
  };

  const handleHTrackPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = localViewportRef.current;
    const hTrack = hTrackRef.current;
    if (!vp || !hTrack || event.target === hThumbRef.current) return;
    event.preventDefault();
    const rect = hTrack.getBoundingClientRect();
    const clickX = event.clientX - rect.left;
    const direction = clickX < metricsRef.current.hThumbLeft ? -1 : 1;
    const page = vp.clientWidth * 0.9;
    const maxScrollX = Math.max(0, vp.scrollWidth - vp.clientWidth);
    const target = Math.max(0, Math.min(maxScrollX, vp.scrollLeft + direction * page));
    vp.scrollTo({ left: target, behavior: prefersReducedMotion() ? "auto" : "smooth" });
  };

  const sharedViewportProps = {
    ...viewportProps,
    ref: setCombinedViewportRef,
    onScroll: handleViewportScroll,
    className: cn("cs-scroll-viewport min-h-0 min-w-0 flex-auto", viewportClassName),
  };

  const viewportElement =
    as === "section" ? (
      <section {...sharedViewportProps}>{children}</section>
    ) : as === "aside" ? (
      <aside {...sharedViewportProps}>{children}</aside>
    ) : as === "pre" ? (
      <pre {...sharedViewportProps}>{children}</pre>
    ) : (
      <div {...sharedViewportProps}>{children}</div>
    );

  return (
    <div className={cn("relative flex min-h-0 flex-col", className)}>
      {viewportElement}

      <div
        ref={vZoneRef}
        aria-hidden="true"
        data-mode={mode}
        data-overflow="false"
        className={cn(
          "cs-sb-vzone",
          menuLane && "is-menu-lane",
          renderTrackOverlay && "has-overlay",
        )}
        onPointerEnter={(event) => {
          setZoneHovered(true);
          if (renderTrackOverlay && vTrackRef.current) {
            setPointerY(event.clientY - vTrackRef.current.getBoundingClientRect().top);
          }
          revealTemporary();
        }}
        onPointerMove={
          renderTrackOverlay
            ? (event) => {
                if (!vTrackRef.current) return;
                setPointerY(event.clientY - vTrackRef.current.getBoundingClientRect().top);
              }
            : undefined
        }
        onPointerLeave={() => {
          setZoneHovered(false);
          if (renderTrackOverlay) setPointerY(null);
          revealTemporary();
        }}
      >
        <div ref={vTrackRef} className="cs-sb-vtrack" onPointerDown={handleVTrackPointerDown} />
        <div
          ref={vThumbRef}
          className="cs-sb-vthumb"
          onPointerDown={handleVThumbPointerDown}
          onPointerMove={handleVThumbPointerMove}
          onPointerUp={endVDrag}
          onPointerCancel={endVDrag}
        />
        {renderTrackOverlay
          ? renderTrackOverlay({
              viewport: viewportEl,
              trackHeight: overlayMetrics.trackHeight,
              scrollTop: overlayMetrics.scrollTop,
              scrollHeight: overlayMetrics.scrollHeight,
              clientHeight: overlayMetrics.clientHeight,
              zoneHovered,
              dragging: draggingV,
              pointerY,
            })
          : null}
      </div>

      {resolveGroupLabel ? (
        <div
          ref={bubbleRef}
          aria-hidden="true"
          className={cn("cs-sb-bubble", draggingV && bubbleLabel && "is-visible")}
        >
          {bubbleLabel ?? ""}
        </div>
      ) : null}

      {horizontal ? (
        <div
          ref={hZoneRef}
          aria-hidden="true"
          data-mode={mode}
          data-overflow="false"
          className="cs-sb-hzone"
          onPointerEnter={revealTemporary}
          onPointerLeave={revealTemporary}
        >
          <div ref={hTrackRef} className="cs-sb-htrack" onPointerDown={handleHTrackPointerDown} />
          <div
            ref={hThumbRef}
            className="cs-sb-hthumb"
            onPointerDown={handleHThumbPointerDown}
            onPointerMove={handleHThumbPointerMove}
            onPointerUp={endHDrag}
            onPointerCancel={endHDrag}
          />
        </div>
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------------------
// StickyHorizontalScroll (032 Section 4)
// Keeps the horizontal scrollbar pinned to the bottom of the vertical viewport
// while a wide table or code block is taller than the screen, drawing an opaque
// light/dark thumb with a 2px surface ring while stuck over content.
// ---------------------------------------------------------------------------

export function StickyHorizontalScroll({
  className,
  viewportClassName,
  viewportProps,
  children,
}: {
  className?: string;
  viewportClassName?: string;
  viewportProps?: Omit<ComponentPropsWithoutRef<"div">, "className" | "onScroll" | "children">;
  children: ReactNode;
}) {
  const mode = useScrollbarDisplayMode();
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const zoneRef = useRef<HTMLDivElement | null>(null);
  const trackRef = useRef<HTMLDivElement | null>(null);
  const thumbRef = useRef<HTMLDivElement | null>(null);

  const dragRef = useRef({
    dragging: false,
    startX: 0,
    startScroll: 0,
    thumbW: MIN_THUMB_PX,
    thumbLeft: 0,
    idleTimer: 0,
    wasStuck: false,
  });

  const revealTemporary = useCallback(() => {
    if (mode !== "when-scrolling") return;
    zoneRef.current?.classList.add("is-active");
    window.clearTimeout(dragRef.current.idleTimer);
    dragRef.current.idleTimer = window.setTimeout(() => {
      if (!dragRef.current.dragging) zoneRef.current?.classList.remove("is-active");
    }, IDLE_FADE_MS);
  }, [mode]);

  const sync = useCallback(() => {
    const vp = viewportRef.current;
    const host = hostRef.current;
    const zone = zoneRef.current;
    const track = trackRef.current;
    const thumb = thumbRef.current;
    if (!vp || !host || !zone || !track || !thumb) return;

    const maxScrollX = Math.max(0, vp.scrollWidth - vp.clientWidth);
    if (maxScrollX <= 1 || vp.clientWidth <= 0) {
      zone.dataset.overflow = "false";
      zone.classList.remove("is-stuck");
      dragRef.current.wasStuck = false;
      return;
    }

    zone.dataset.overflow = "true";
    const trackW = track.clientWidth;
    if (trackW > 0) {
      const ratio = vp.clientWidth / vp.scrollWidth;
      const thumbW = Math.max(MIN_THUMB_PX, Math.min(trackW, trackW * ratio));
      const travel = Math.max(1, trackW - thumbW);
      const progress = Math.min(1, Math.max(0, vp.scrollLeft / maxScrollX));
      const left = progress * travel;
      dragRef.current.thumbW = thumbW;
      dragRef.current.thumbLeft = left;
      thumb.style.width = `${thumbW.toFixed(1)}px`;
      thumb.style.transform = `translate3d(${(left + TRACK_INSET_PX).toFixed(1)}px, 0, 0)`;
    }

    const scrollParent = findScrollParent(host);
    const parentBottom = isWindowScrollParent(scrollParent)
      ? window.innerHeight
      : scrollParent.getBoundingClientRect().bottom;
    const hostRect = host.getBoundingClientRect();
    const isStuck = hostRect.bottom > parentBottom - 2 && hostRect.top < parentBottom - 24;
    zone.classList.toggle("is-stuck", isStuck);
    if (isStuck && !dragRef.current.wasStuck) {
      revealTemporary();
    }
    dragRef.current.wasStuck = isStuck;
  }, [revealTemporary]);

  useLayoutEffect(() => {
    const host = hostRef.current;
    const vp = viewportRef.current;
    if (!host || !vp) return;
    sync();

    const scrollParent = findScrollParent(host);
    const onParentScroll = () => sync();
    scrollParent.addEventListener("scroll", onParentScroll, { passive: true });
    window.addEventListener("resize", onParentScroll, { passive: true });

    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(sync);
      ro.observe(vp);
      if (vp.firstElementChild) ro.observe(vp.firstElementChild);
    }

    return () => {
      scrollParent.removeEventListener("scroll", onParentScroll);
      window.removeEventListener("resize", onParentScroll);
      ro?.disconnect();
    };
  }, [sync]);

  useEffect(() => {
    const drag = dragRef.current;
    return () => window.clearTimeout(drag.idleTimer);
  }, []);

  const handleThumbPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = viewportRef.current;
    if (!vp) return;
    event.preventDefault();
    event.stopPropagation();
    dragRef.current.dragging = true;
    dragRef.current.startX = event.clientX;
    dragRef.current.startScroll = vp.scrollLeft;
    zoneRef.current?.classList.add("is-dragging");
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handleThumbPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = viewportRef.current;
    const track = trackRef.current;
    if (!dragRef.current.dragging || !vp || !track) return;
    const travel = Math.max(1, track.clientWidth - dragRef.current.thumbW);
    const maxScrollX = Math.max(1, vp.scrollWidth - vp.clientWidth);
    const delta = event.clientX - dragRef.current.startX;
    vp.scrollLeft = Math.max(
      0,
      Math.min(maxScrollX, dragRef.current.startScroll + (delta / travel) * maxScrollX),
    );
    sync();
  };

  const endDrag = () => {
    if (!dragRef.current.dragging) return;
    dragRef.current.dragging = false;
    zoneRef.current?.classList.remove("is-dragging");
    revealTemporary();
  };

  const handleTrackPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const vp = viewportRef.current;
    const track = trackRef.current;
    if (!vp || !track || event.target === thumbRef.current) return;
    event.preventDefault();
    const rect = track.getBoundingClientRect();
    const clickX = event.clientX - rect.left;
    const direction = clickX < dragRef.current.thumbLeft ? -1 : 1;
    const page = vp.clientWidth * 0.9;
    const maxScrollX = Math.max(0, vp.scrollWidth - vp.clientWidth);
    const target = Math.max(0, Math.min(maxScrollX, vp.scrollLeft + direction * page));
    vp.scrollTo({ left: target, behavior: prefersReducedMotion() ? "auto" : "smooth" });
  };

  return (
    <div ref={hostRef} className={cn("relative min-w-0", className)}>
      <div
        {...viewportProps}
        ref={viewportRef}
        onScroll={() => {
          revealTemporary();
          sync();
        }}
        className={cn("cs-scroll-viewport overflow-x-auto", viewportClassName)}
      >
        {children}
      </div>
      <div
        ref={zoneRef}
        aria-hidden="true"
        data-mode={mode}
        data-overflow="false"
        className="cs-sb-hzone is-sticky"
        onPointerEnter={revealTemporary}
        onPointerLeave={revealTemporary}
      >
        <div ref={trackRef} className="cs-sb-htrack" onPointerDown={handleTrackPointerDown} />
        <div
          ref={thumbRef}
          className="cs-sb-hthumb"
          onPointerDown={handleThumbPointerDown}
          onPointerMove={handleThumbPointerMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
        />
      </div>
    </div>
  );
}
