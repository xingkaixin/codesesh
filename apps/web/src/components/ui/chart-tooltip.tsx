import { useLayoutEffect, useRef, type PointerEventHandler, type ReactNode } from "react";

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

export function ChartTooltip({
  index,
  count,
  position = ((index + 0.5) / count) * 100,
  pointer = null,
  onPointerEnter,
  onPointerLeave,
  children,
}: {
  index: number;
  count: number;
  position?: number;
  pointer?: ChartTooltipPointer | null;
  onPointerEnter?: PointerEventHandler<HTMLDivElement>;
  onPointerLeave?: PointerEventHandler<HTMLDivElement>;
  children: ReactNode;
}) {
  const tipRef = useRef<HTMLDivElement | null>(null);
  const sideRef = useRef<"right" | "left">("right");

  useLayoutEffect(() => {
    const el = tipRef.current;
    if (!el || !pointer) return;

    const tipWidth = el.offsetWidth;
    const tipHeight = el.offsetHeight;
    const minVisibleX = pointer.visibleLeft ?? 0;
    const maxVisibleX = pointer.visibleRight ?? pointer.plotWidth;
    const flipThreshold = maxVisibleX - tipWidth - CURSOR_OFFSET - EDGE_PADDING;

    if (sideRef.current === "right" && pointer.x > flipThreshold) {
      sideRef.current = "left";
    } else if (sideRef.current === "left" && pointer.x < flipThreshold - HYSTERESIS_PX) {
      sideRef.current = "right";
    }

    const rawLeft =
      sideRef.current === "right"
        ? pointer.x + CURSOR_OFFSET
        : pointer.x - tipWidth - CURSOR_OFFSET;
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
  }, [pointer]);

  const fallbackStyle = pointer
    ? undefined
    : { left: `${position}%`, top: "8px", transform: `translateX(-${position}%)` };

  return (
    <div
      ref={tipRef}
      role="tooltip"
      className="console-mono absolute z-10 w-max max-w-full rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-2 text-[10.5px] break-words text-[var(--console-text)] shadow-[var(--shadow-overlay)]"
      style={fallbackStyle}
      onPointerEnter={onPointerEnter}
      onPointerLeave={onPointerLeave}
    >
      {children}
    </div>
  );
}
