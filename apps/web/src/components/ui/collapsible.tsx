import { useEffect, useRef, useState, type ReactNode } from "react";
import { cn } from "../../lib/utils";

function parseCssDurationMs(raw: string): number {
  let max = 0;
  for (const part of raw.split(",")) {
    const token = part.trim();
    const value = Number.parseFloat(token);
    if (!Number.isFinite(value) || value <= 0) continue;
    const ms = token.endsWith("ms") ? value : value * 1000;
    if (ms > max) max = ms;
  }
  return max;
}

function getCollapsibleDurationMs(): number {
  if (typeof window === "undefined") return 0;
  if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return 0;
  const token = window.getComputedStyle(document.documentElement).getPropertyValue("--dur-base");
  return parseCssDurationMs(token);
}

/**
 * Animates open and close with grid-rows 0fr <-> 1fr + opacity while keeping
 * collapsed content unmounted after the closing transition finishes (or
 * immediately when reduced motion / zero transition duration applies).
 */
export function Collapsible({
  open,
  children,
  className,
}: {
  open: boolean;
  children: () => ReactNode;
  className?: string;
}) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [prevOpen, setPrevOpen] = useState(open);
  const [closing, setClosing] = useState(false);

  if (open !== prevOpen) {
    setPrevOpen(open);
    setClosing(!open && getCollapsibleDurationMs() > 0);
  }

  useEffect(() => {
    if (!closing) return;
    const el = containerRef.current;
    const computedMs = el ? parseCssDurationMs(window.getComputedStyle(el).transitionDuration) : 0;
    const durationMs = computedMs || getCollapsibleDurationMs();
    const finish = () => setClosing(false);
    const onTransitionEnd = (event: TransitionEvent) => {
      if (event.target === el && event.propertyName === "grid-template-rows") {
        finish();
      }
    };
    el?.addEventListener("transitionend", onTransitionEnd);
    const timer = window.setTimeout(finish, durationMs + 60);
    return () => {
      el?.removeEventListener("transitionend", onTransitionEnd);
      window.clearTimeout(timer);
    };
  }, [closing]);

  const mounted = open || closing;

  return (
    <div
      ref={containerRef}
      className={cn("motion-collapsible", className)}
      data-open={open || undefined}
      aria-hidden={!open || undefined}
      inert={!open}
    >
      <div className="motion-collapsible-inner">{mounted ? children() : null}</div>
    </div>
  );
}
