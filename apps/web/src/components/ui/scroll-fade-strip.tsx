import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { ChevronLeft, ChevronRight } from "./icons";

const EDGE_TOLERANCE_PX = 2;
const ACTIVE_SAFE_INSET_PX = 40;

function scrollBehavior(): ScrollBehavior {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return "smooth";
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
}

export function ScrollFadeStrip({
  ariaLabel,
  activeKey,
  fadeBg = "var(--console-bg)",
  className,
  contentClassName,
  children,
}: {
  ariaLabel?: string;
  activeKey?: string;
  fadeBg?: string;
  className?: string;
  contentClassName?: string;
  children: ReactNode;
}) {
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const [edges, setEdges] = useState({ left: false, right: false });

  const updateEdges = useCallback(() => {
    const el = scrollRef.current;
    if (!el) return;
    const maxScroll = Math.max(0, el.scrollWidth - el.clientWidth);
    const nextLeft = el.scrollLeft > EDGE_TOLERANCE_PX;
    const nextRight = el.scrollLeft < maxScroll - EDGE_TOLERANCE_PX;
    setEdges((current) =>
      current.left === nextLeft && current.right === nextRight
        ? current
        : { left: nextLeft, right: nextRight },
    );
  }, []);

  useLayoutEffect(() => {
    updateEdges();
    const el = scrollRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(updateEdges);
    observer.observe(el);
    if (el.firstElementChild) observer.observe(el.firstElementChild);
    return () => observer.disconnect();
  }, [children, updateEdges]);

  useEffect(() => {
    if (activeKey === undefined) return;
    const el = scrollRef.current;
    if (!el || el.scrollWidth <= el.clientWidth + EDGE_TOLERANCE_PX) return;
    const active = el.querySelector<HTMLElement>('[aria-pressed="true"], [data-active="true"]');
    if (!active) return;

    const itemLeft = active.offsetLeft;
    const itemRight = itemLeft + active.offsetWidth;
    if (itemLeft < el.scrollLeft + ACTIVE_SAFE_INSET_PX) {
      el.scrollTo?.({
        left: Math.max(0, itemLeft - ACTIVE_SAFE_INSET_PX),
        behavior: scrollBehavior(),
      });
    } else if (itemRight > el.scrollLeft + el.clientWidth - ACTIVE_SAFE_INSET_PX) {
      el.scrollTo?.({
        left: itemRight - el.clientWidth + ACTIVE_SAFE_INSET_PX,
        behavior: scrollBehavior(),
      });
    }
  }, [activeKey]);

  const scrollByStep = (direction: -1 | 1) => {
    const el = scrollRef.current;
    if (!el) return;
    const step = Math.max(140, Math.round(el.clientWidth * 0.65));
    if (typeof el.scrollBy === "function") {
      el.scrollBy({ left: direction * step, behavior: scrollBehavior() });
    } else {
      el.scrollLeft += direction * step;
    }
  };

  return (
    <div className={cn("relative min-w-0 max-w-full", className)}>
      <div
        ref={scrollRef}
        role={ariaLabel ? "group" : undefined}
        aria-label={ariaLabel}
        onScroll={updateEdges}
        className={cn(
          "session-timeline-viewport flex max-w-full items-center gap-1.5 overflow-x-auto overscroll-x-contain py-0.5",
          contentClassName,
        )}
      >
        {children}
      </div>

      {edges.left ? (
        <div
          style={{
            background: `linear-gradient(to right, ${fadeBg} 48%, transparent)`,
          }}
          className="pointer-events-none absolute inset-y-0 left-0 z-10 flex w-10 items-center justify-start"
        >
          <button
            type="button"
            aria-label={t("Scroll left")}
            onClick={() => scrollByStep(-1)}
            className="pointer-fine-only pointer-events-auto size-6 items-center justify-center rounded-full border border-[var(--console-border-strong)] bg-[var(--console-surface)] text-[var(--console-text-secondary)] shadow-[var(--shadow-raised)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronLeft className="size-3.5" aria-hidden="true" />
          </button>
        </div>
      ) : null}

      {edges.right ? (
        <div
          style={{
            background: `linear-gradient(to left, ${fadeBg} 48%, transparent)`,
          }}
          className="pointer-events-none absolute inset-y-0 right-0 z-10 flex w-10 items-center justify-end"
        >
          <button
            type="button"
            aria-label={t("Scroll right")}
            onClick={() => scrollByStep(1)}
            className="pointer-fine-only pointer-events-auto size-6 items-center justify-center rounded-full border border-[var(--console-border-strong)] bg-[var(--console-surface)] text-[var(--console-text-secondary)] shadow-[var(--shadow-raised)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronRight className="size-3.5" aria-hidden="true" />
          </button>
        </div>
      ) : null}
    </div>
  );
}
