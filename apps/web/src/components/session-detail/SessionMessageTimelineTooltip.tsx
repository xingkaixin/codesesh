import { Show, createEffect, createSignal } from "solid-js";
import { Portal, type JSX } from "@solidjs/web";
import type { SessionTimelineEntry } from "./timeline";

const TIMELINE_TOOLTIP_VIEWPORT_PADDING = 8;

export interface TimelineTooltip {
  entryId: string;
  id: string;
  text: string;
  anchorX: number;
  top: number;
  source: "focus" | "pointer";
}

export function useSessionMessageTimelineTooltip() {
  const [tooltipEl, setTooltipEl] = createSignal<HTMLSpanElement | null>(null, {
    ownedWrite: true,
  });
  let triggerEl: HTMLElement | null = null;
  const [tooltip, setTooltip] = createSignal<TimelineTooltip | null>(null);

  const tooltipRef = (el: HTMLSpanElement) => {
    setTooltipEl(el);
  };

  createEffect(
    () => ({ element: tooltipEl(), tooltip: tooltip() }),
    ({ element, tooltip: currentTooltip }) => {
      if (!element || !currentTooltip) return;
      const halfWidth = element.offsetWidth / 2;
      const left = Math.min(
        window.innerWidth - TIMELINE_TOOLTIP_VIEWPORT_PADDING - halfWidth,
        Math.max(TIMELINE_TOOLTIP_VIEWPORT_PADDING + halfWidth, currentTooltip.anchorX),
      );
      element.style.left = `${left}px`;
    },
  );

  const show = (
    entry: SessionTimelineEntry,
    trigger: HTMLElement,
    source: TimelineTooltip["source"],
  ) => {
    const rect = trigger.getBoundingClientRect();
    triggerEl = trigger;
    setTooltip({
      entryId: entry.id,
      id: `timeline-tooltip-${entry.id}`,
      text: entry.tooltip,
      anchorX: rect.left + rect.width / 2,
      top: rect.bottom + 8,
      source,
    });
  };

  const hide = (entryId: string) => {
    setTooltip((current) => {
      if (current?.entryId !== entryId) return current;
      triggerEl = null;
      return null;
    });
  };

  const handleScroll = () => {
    setTooltip((current) => {
      const trigger = triggerEl;
      if (
        !current ||
        current.source !== "focus" ||
        !trigger ||
        trigger !== document.activeElement
      ) {
        triggerEl = null;
        return null;
      }

      const rect = trigger.getBoundingClientRect();
      return {
        ...current,
        anchorX: rect.left + rect.width / 2,
        top: rect.bottom + 8,
      };
    });
  };

  return {
    get tooltip() {
      return tooltip();
    },
    tooltipRef,
    show,
    hide,
    handleScroll,
  };
}

export function SessionMessageTimelineTooltip(props: {
  tooltip: TimelineTooltip | null;
  tooltipRef: (el: HTMLSpanElement) => void;
}): JSX.Element {
  return (
    <Show when={props.tooltip}>
      {(tooltip) => (
        <Portal mount={document.body}>
          <span
            ref={props.tooltipRef}
            id={tooltip().id}
            role="tooltip"
            class="t-tt session-timeline-floating-tooltip console-mono text-[11px]"
            style={{ left: `${tooltip().anchorX}px`, top: `${tooltip().top}px` }}
          >
            {tooltip().text}
          </span>
        </Portal>
      )}
    </Show>
  );
}
