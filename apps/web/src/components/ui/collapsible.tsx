import { Show, createEffect, createSignal, untrack } from "solid-js";
import type { JSX } from "@solidjs/web";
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
export function Collapsible(props: {
  open: boolean;
  children: () => JSX.Element;
  class?: string;
}): JSX.Element {
  let containerEl: HTMLDivElement | undefined;
  let isMounted = untrack(() => props.open);
  const [mounted, setMountedSignal] = createSignal(isMounted);
  const setMounted = (next: boolean) => {
    isMounted = next;
    setMountedSignal(next);
  };

  createEffect(
    () => props.open,
    (isOpen) => {
      if (isOpen) {
        setMounted(true);
        return;
      }
      if (!isMounted) return;

      const el = containerEl;
      const computedMs = el
        ? parseCssDurationMs(window.getComputedStyle(el).transitionDuration)
        : 0;
      const durationMs = computedMs || getCollapsibleDurationMs();
      if (durationMs <= 0) {
        setMounted(false);
        return;
      }

      let finished = false;
      const finish = () => {
        if (finished) return;
        finished = true;
        setMounted(false);
      };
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
    },
  );

  return (
    <div
      ref={(el) => {
        containerEl = el;
      }}
      class={cn("motion-collapsible", props.class)}
      data-open={props.open ? "" : undefined}
      aria-hidden={!props.open ? "true" : undefined}
      inert={!props.open}
    >
      <div class="motion-collapsible-inner">
        <Show when={props.open || mounted()}>{props.children()}</Show>
      </div>
    </div>
  );
}
