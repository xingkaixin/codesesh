import { useLayoutEffect, useRef, useState } from "react";
import { cn } from "../../lib/utils";

type SplitResult = { head: string; tail: string } | null;

function splitPath(value: string, trailingSegments: 1 | 2): SplitResult {
  const separator = value.includes("/") ? "/" : value.includes("\\") ? "\\" : null;
  if (!separator) return null;

  let index = value.length;
  for (let count = 0; count < trailingSegments; count += 1) {
    const prev = value.lastIndexOf(separator, index - 1);
    if (prev <= 0) break;
    index = prev;
  }

  if (index <= 0 || index >= value.length - 1) return null;
  return { head: value.slice(0, index), tail: value.slice(index) };
}

function splitModelSuffix(value: string): SplitResult {
  if (value.length <= 16) return null;
  const lastDash = value.lastIndexOf("-");
  if (lastDash > 6 && value.length - lastDash <= 10) {
    return { head: value.slice(0, lastDash), tail: value.slice(lastDash) };
  }
  return { head: value.slice(0, -6), tail: value.slice(-6) };
}

function measureIntrinsicWidth(element: HTMLElement): number | null {
  if (element.getClientRects().length === 0) return null;
  if (typeof document.createRange === "function") {
    const range = document.createRange();
    range.selectNodeContents(element);
    return range.getBoundingClientRect().width;
  }
  return element.scrollWidth;
}

export function SmartMiddleText({
  value,
  mode = "path",
  trailingSegments = 1,
  emphasizeTail = false,
  className,
}: {
  value: string;
  mode?: "path" | "suffix";
  trailingSegments?: 1 | 2;
  emphasizeTail?: boolean;
  className?: string;
}) {
  const split = mode === "path" ? splitPath(value, trailingSegments) : splitModelSuffix(value);
  const headText = split?.head ?? null;
  const headRef = useRef<HTMLSpanElement | null>(null);
  const [headWidthPx, setHeadWidthPx] = useState<number | null>(null);

  useLayoutEffect(() => {
    if (!headText) return;
    const headEl = headRef.current;
    if (!headEl) return;

    let active = true;
    const measure = () => {
      if (!active) return;
      const width = measureIntrinsicWidth(headEl);
      if (width !== null) {
        setHeadWidthPx((current) => (current === width ? current : width));
      }
    };

    measure();
    void document.fonts?.ready.then(measure);
    return () => {
      active = false;
    };
  }, [className, headText]);

  if (!split) {
    return (
      <span data-overflow-check="" className={cn("block min-w-0 truncate", className)}>
        {value}
      </span>
    );
  }

  const tailMaxWidth =
    headWidthPx !== null ? `calc(100% - min(${headWidthPx}px, 2.5ch))` : "calc(100% - 2.5ch)";

  return (
    <span
      className={cn("flex w-full max-w-full min-w-0 overflow-hidden whitespace-nowrap", className)}
    >
      <span ref={headRef} data-overflow-check="" className="min-w-0 flex-initial truncate">
        {split.head}
      </span>
      <span
        data-overflow-check=""
        style={{ maxWidth: tailMaxWidth }}
        className={cn(
          "min-w-0 shrink-0 truncate whitespace-nowrap",
          emphasizeTail && "font-medium text-[var(--console-text)]",
        )}
      >
        {split.tail}
      </span>
    </span>
  );
}
