import { createEffect, createSignal, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import type { SessionTimelineEntry, SessionTimelineEntryKind } from "./timeline";

export interface MinimapWindow {
  start: number;
  size: number;
}

export interface SessionMessageTimelineMinimapProps {
  entries: SessionTimelineEntry[];
  viewport: Accessor<HTMLDivElement | null>;
  visibleWindow: MinimapWindow;
}

const KIND_TOKEN: Record<SessionTimelineEntryKind, string> = {
  user: "--timeline-user",
  agent: "--timeline-agent",
  "tool-read": "--timeline-tool-read",
  "tool-write": "--timeline-tool-write",
  "tool-execute": "--timeline-tool-execute",
};

export function SessionMessageTimelineMinimap(
  props: SessionMessageTimelineMinimapProps,
): JSX.Element {
  const [canvasEl, setCanvasEl] = createSignal<HTMLCanvasElement | null>(null, {
    ownedWrite: true,
  });
  let drag: { pointerId: number; grabOffset: number } | null = null;

  createEffect(
    () => ({ canvas: canvasEl(), entries: props.entries }),
    ({ canvas, entries }) => {
      if (!canvas) return;

      const draw = () => {
        const context = canvas.getContext("2d");
        const width = canvas.clientWidth;
        const height = canvas.clientHeight;
        if (!context || !width || !height || entries.length === 0) return;
        const ratio = window.devicePixelRatio || 1;
        canvas.width = Math.round(width * ratio);
        canvas.height = Math.round(height * ratio);
        context.scale(ratio, ratio);
        context.clearRect(0, 0, width, height);
        const styles = window.getComputedStyle(canvas);
        const fallbackColor = styles.color;
        const colors: Record<SessionTimelineEntryKind, string> = {
          user: styles.getPropertyValue(KIND_TOKEN.user).trim() || fallbackColor,
          agent: styles.getPropertyValue(KIND_TOKEN.agent).trim() || fallbackColor,
          "tool-read": styles.getPropertyValue(KIND_TOKEN["tool-read"]).trim() || fallbackColor,
          "tool-write": styles.getPropertyValue(KIND_TOKEN["tool-write"]).trim() || fallbackColor,
          "tool-execute":
            styles.getPropertyValue(KIND_TOKEN["tool-execute"]).trim() || fallbackColor,
        };
        const total = entries.length;
        const pixelCount = Math.max(1, Math.ceil(width));
        if (total <= pixelCount) {
          let runKind = entries[0]!.kind;
          let runStart = 0;
          for (let index = 1; index <= total; index += 1) {
            const nextKind = index < total ? entries[index]!.kind : null;
            if (nextKind !== runKind) {
              const x0 = (runStart / total) * width;
              const x1 = (index / total) * width;
              context.fillStyle = colors[runKind];
              context.fillRect(x0, 0, Math.max(x1 - x0, 0.5), height);
              if (nextKind !== null) {
                runKind = nextKind;
                runStart = index;
              }
            }
          }
        } else {
          // Downsample to CSS pixel columns and merge contiguous same-kind runs to avoid O(N) fillRect overdraw.
          const step = total / pixelCount;
          const colWidth = width / pixelCount;
          let runKind: SessionTimelineEntryKind =
            entries[Math.min(total - 1, Math.floor(step) - 1 < 0 ? 0 : Math.floor(step) - 1)]!.kind;
          let runStart = 0;
          for (let px = 1; px <= pixelCount; px += 1) {
            let nextKind: SessionTimelineEntryKind | null = null;
            if (px < pixelCount) {
              const sampleIdx = Math.min(total - 1, Math.max(0, Math.floor((px + 1) * step) - 1));
              nextKind = entries[sampleIdx]!.kind;
            }
            if (nextKind !== runKind) {
              const x0 = runStart * colWidth;
              const x1 = px * colWidth;
              context.fillStyle = colors[runKind];
              context.fillRect(x0, 0, Math.max(x1 - x0, 0.5), height);
              if (nextKind !== null) {
                runKind = nextKind;
                runStart = px;
              }
            }
          }
        }
      };

      draw();
      const themeObserver = new MutationObserver(draw);
      themeObserver.observe(document.documentElement, {
        attributes: true,
        attributeFilter: ["class"],
      });
      if (typeof ResizeObserver === "undefined") return () => themeObserver.disconnect();
      const resizeObserver = new ResizeObserver(draw);
      resizeObserver.observe(canvas);
      return () => {
        themeObserver.disconnect();
        resizeObserver.disconnect();
      };
    },
  );

  const scrollToRatio = (ratio: number, grabOffset: number) => {
    const viewport = props.viewport();
    if (!viewport) return;
    viewport.scrollLeft = (ratio - grabOffset) * viewport.scrollWidth;
  };

  const handleKeyDown = (event: KeyboardEvent & { currentTarget: HTMLDivElement }) => {
    const viewport = props.viewport();
    if (!viewport) return;
    const maxScrollLeft = Math.max(0, viewport.scrollWidth - viewport.clientWidth);
    const step = Math.max(40, viewport.clientWidth * 0.1);
    const page = Math.max(120, viewport.clientWidth * 0.75);
    let next: number | null = null;

    if (event.key === "ArrowLeft") next = viewport.scrollLeft - step;
    if (event.key === "ArrowRight") next = viewport.scrollLeft + step;
    if (event.key === "PageUp") next = viewport.scrollLeft - page;
    if (event.key === "PageDown") next = viewport.scrollLeft + page;
    if (event.key === "Home") next = 0;
    if (event.key === "End") next = maxScrollLeft;
    if (next == null) return;

    event.preventDefault();
    viewport.scrollLeft = Math.min(maxScrollLeft, Math.max(0, next));
  };

  return (
    <div
      data-testid="session-timeline-minimap"
      role="scrollbar"
      aria-controls="session-timeline-viewport"
      aria-orientation="horizontal"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round((props.visibleWindow.start / (1 - props.visibleWindow.size)) * 100)}
      aria-label={t("Timeline scroll position")}
      tabindex={0}
      class="session-timeline-minimap relative mt-2 h-2.5 cursor-pointer touch-none select-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--brand)]"
      onKeyDown={handleKeyDown}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        const rect = event.currentTarget.getBoundingClientRect();
        if (rect.width <= 0) return;
        const visibleWindow = props.visibleWindow;
        const ratio = (event.clientX - rect.left) / rect.width;
        const withinWindow =
          ratio >= visibleWindow.start && ratio <= visibleWindow.start + visibleWindow.size;
        const grabOffset = withinWindow ? ratio - visibleWindow.start : visibleWindow.size / 2;
        drag = { pointerId: event.pointerId, grabOffset };
        event.currentTarget.setPointerCapture(event.pointerId);
        scrollToRatio(ratio, grabOffset);
      }}
      onPointerMove={(event) => {
        if (!drag || drag.pointerId !== event.pointerId) return;
        const rect = event.currentTarget.getBoundingClientRect();
        if (rect.width <= 0) return;
        scrollToRatio((event.clientX - rect.left) / rect.width, drag.grabOffset);
      }}
      onPointerUp={(event) => {
        drag = null;
        if (event.currentTarget.hasPointerCapture(event.pointerId)) {
          event.currentTarget.releasePointerCapture(event.pointerId);
        }
      }}
      onPointerCancel={() => {
        drag = null;
      }}
    >
      <div class="relative h-full w-full overflow-hidden rounded-[2px]">
        <canvas
          ref={(el) => setCanvasEl(el)}
          aria-hidden="true"
          class="absolute inset-0 h-full w-full"
        />
        <div
          data-testid="session-timeline-minimap-window"
          class="session-timeline-minimap-window absolute inset-y-0"
          style={{
            left: `${props.visibleWindow.start * 100}%`,
            width: `${props.visibleWindow.size * 100}%`,
          }}
        />
      </div>
    </div>
  );
}
