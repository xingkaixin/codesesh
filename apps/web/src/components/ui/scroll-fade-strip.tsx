import { Show, createEffect, createSignal, onSettled } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { ChevronLeft, ChevronRight } from "./icons";

const EDGE_TOLERANCE_PX = 2;
const ACTIVE_SAFE_INSET_PX = 40;

function scrollBehavior(): ScrollBehavior {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return "smooth";
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
}

export function ScrollFadeStrip(props: {
  ariaLabel?: string;
  activeKey?: string;
  fadeBg?: string;
  class?: string;
  children: JSX.Element;
}): JSX.Element {
  let scrollEl: HTMLDivElement | undefined;
  const [edges, setEdges] = createSignal({ left: false, right: false });
  const fadeBg = () => props.fadeBg ?? "var(--console-bg)";

  const updateEdges = () => {
    const el = scrollEl;
    if (!el) return;
    const maxScroll = Math.max(0, el.scrollWidth - el.clientWidth);
    const nextLeft = el.scrollLeft > EDGE_TOLERANCE_PX;
    const nextRight = el.scrollLeft < maxScroll - EDGE_TOLERANCE_PX;
    setEdges((current) =>
      current.left === nextLeft && current.right === nextRight
        ? current
        : { left: nextLeft, right: nextRight },
    );
  };

  onSettled(() => {
    updateEdges();
    const el = scrollEl;
    if (!el) return;

    const observed = new Set<Element>();
    let ro: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(updateEdges);
      ro.observe(el);
    }

    const syncObserved = () => {
      if (!ro) return;
      const current = new Set(Array.from(el.children));
      for (const child of observed) {
        if (!current.has(child)) {
          ro.unobserve(child);
          observed.delete(child);
        }
      }
      for (const child of current) {
        if (!observed.has(child)) {
          ro.observe(child);
          observed.add(child);
        }
      }
    };
    syncObserved();

    let mo: MutationObserver | null = null;
    if (typeof MutationObserver !== "undefined") {
      mo = new MutationObserver(() => {
        syncObserved();
        updateEdges();
      });
      mo.observe(el, { childList: true });
    }

    return () => {
      ro?.disconnect();
      mo?.disconnect();
    };
  });

  createEffect(
    () => props.activeKey,
    (activeKey) => {
      if (activeKey === undefined) return;
      const el = scrollEl;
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
    },
  );

  const scrollByStep = (direction: -1 | 1) => {
    const el = scrollEl;
    if (!el) return;
    const step = Math.max(140, Math.round(el.clientWidth * 0.65));
    if (typeof el.scrollBy === "function") {
      el.scrollBy({ left: direction * step, behavior: scrollBehavior() });
    } else {
      el.scrollLeft += direction * step;
    }
  };

  return (
    <div class={cn("relative min-w-0 max-w-full", props.class)}>
      <div
        ref={(el) => {
          scrollEl = el;
        }}
        role={props.ariaLabel ? "group" : undefined}
        aria-label={props.ariaLabel}
        onScroll={updateEdges}
        class="session-timeline-viewport flex max-w-full items-center gap-1.5 overflow-x-auto overscroll-x-contain py-0.5"
      >
        {props.children}
      </div>

      <Show when={edges().left}>
        <div
          style={{
            background: `linear-gradient(to right, ${fadeBg()} 48%, transparent)`,
          }}
          class="pointer-events-none absolute inset-y-0 left-0 z-10 flex w-10 items-center justify-start"
        >
          <button
            type="button"
            aria-label={t("Scroll left")}
            onClick={() => scrollByStep(-1)}
            class="pointer-fine-only pointer-events-auto size-6 items-center justify-center rounded-full border border-[var(--console-border-strong)] bg-[var(--console-surface)] text-[var(--console-text-secondary)] shadow-[var(--shadow-raised)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronLeft class="size-3.5" aria-hidden="true" />
          </button>
        </div>
      </Show>

      <Show when={edges().right}>
        <div
          style={{
            background: `linear-gradient(to left, ${fadeBg()} 48%, transparent)`,
          }}
          class="pointer-events-none absolute inset-y-0 right-0 z-10 flex w-10 items-center justify-end"
        >
          <button
            type="button"
            aria-label={t("Scroll right")}
            onClick={() => scrollByStep(1)}
            class="pointer-fine-only pointer-events-auto size-6 items-center justify-center rounded-full border border-[var(--console-border-strong)] bg-[var(--console-surface)] text-[var(--console-text-secondary)] shadow-[var(--shadow-raised)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronRight class="size-3.5" aria-hidden="true" />
          </button>
        </div>
      </Show>
    </div>
  );
}
