import { createEffect } from "solid-js";
import type { JSX } from "@solidjs/web";

const CURSOR_OFFSET = 14;
const EDGE_PADDING = 8;
const HYSTERESIS_PX = 24;

export interface ChartTooltipPointer {
  x: number;
  y: number;
  plotWidth: number;
  plotHeight: number;
  visibleLeft?: number;
  visibleRight?: number;
}

export function ChartTooltip(props: {
  index: number;
  count: number;
  position?: number;
  pointer?: ChartTooltipPointer | null;
  children: JSX.Element;
}): JSX.Element {
  let tipEl: HTMLDivElement | undefined;
  let side: "right" | "left" = "right";

  const position = () => props.position ?? ((props.index + 0.5) / props.count) * 100;

  createEffect(
    () => props.pointer ?? null,
    (pointer) => {
      const el = tipEl;
      if (!el || !pointer) return;

      const tipWidth = el.offsetWidth;
      const tipHeight = el.offsetHeight;
      const minVisibleX = pointer.visibleLeft ?? 0;
      const maxVisibleX = pointer.visibleRight ?? pointer.plotWidth;
      const flipThreshold = maxVisibleX - tipWidth - CURSOR_OFFSET - EDGE_PADDING;

      if (side === "right" && pointer.x > flipThreshold) {
        side = "left";
      } else if (side === "left" && pointer.x < flipThreshold - HYSTERESIS_PX) {
        side = "right";
      }

      const rawLeft =
        side === "right" ? pointer.x + CURSOR_OFFSET : pointer.x - tipWidth - CURSOR_OFFSET;
      const minLeft = minVisibleX + EDGE_PADDING;
      const maxLeft = Math.max(minLeft, maxVisibleX - tipWidth - EDGE_PADDING);
      const left = Math.max(minLeft, Math.min(rawLeft, maxLeft));

      const rawTop = pointer.y + CURSOR_OFFSET;
      const top =
        rawTop + tipHeight <= pointer.plotHeight - EDGE_PADDING
          ? rawTop
          : Math.max(EDGE_PADDING, pointer.y - tipHeight - CURSOR_OFFSET);

      el.style.left = `${left}px`;
      el.style.top = `${top}px`;
      el.style.transform = "none";
    },
  );

  const fallbackStyle = (): JSX.CSSProperties | undefined =>
    props.pointer
      ? undefined
      : {
          left: `${position()}%`,
          top: "8px",
          transform: `translateX(-${position()}%)`,
        };

  return (
    <div
      ref={(el) => {
        tipEl = el;
      }}
      role="tooltip"
      class="console-mono pointer-events-none absolute z-10 w-max max-w-full rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-2 text-[10.5px] break-words text-[var(--console-text)] shadow-[var(--shadow-overlay)]"
      style={fallbackStyle()}
    >
      {props.children}
    </div>
  );
}
