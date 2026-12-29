import type { Accessor } from "solid-js";
import { getActivationScrollBehavior, type SessionAnchorScrollBehavior } from "./scroll-behavior";
import { findTimelineIndexAtPointer, type SessionTimelineEntry } from "./timeline";

export interface TimelineNavigationOptions {
  entries: Accessor<SessionTimelineEntry[]>;
  track: Accessor<HTMLDivElement | null>;
  focusIndex: (index: number) => void;
  onNavigate: (entry: SessionTimelineEntry, behavior: SessionAnchorScrollBehavior) => void;
}

export function useSessionMessageTimelineNavigation(options: TimelineNavigationOptions) {
  let drag = { active: false, moved: false, startX: 0, lastIndex: -1 };
  let suppressClick = false;

  const navigateFromPointer = (clientX: number, behavior: SessionAnchorScrollBehavior) => {
    const track = options.track();
    if (!track) return;
    const entries = options.entries();
    const rect = track.getBoundingClientRect();
    const index = findTimelineIndexAtPointer(clientX, rect.left, rect.width, entries.length);
    if (index == null || index === drag.lastIndex) return;
    const entry = entries[index];
    if (!entry) return;
    drag.lastIndex = index;
    options.onNavigate(entry, behavior);
  };

  const handleKeyDown = (event: KeyboardEvent & { currentTarget: HTMLDivElement }) => {
    const indexValue = (event.target as HTMLElement).closest<HTMLButtonElement>(
      "[data-timeline-index]",
    )?.dataset.timelineIndex;
    const index = indexValue == null ? null : Number(indexValue);
    if (index == null || !Number.isInteger(index)) return;

    const entryCount = options.entries().length;
    let nextIndex: number | null = null;
    if (event.key === "ArrowLeft") nextIndex = Math.max(0, index - 1);
    if (event.key === "ArrowRight") nextIndex = Math.min(entryCount - 1, index + 1);
    if (event.key === "Home") nextIndex = 0;
    if (event.key === "End") nextIndex = entryCount - 1;
    if (nextIndex == null || nextIndex === index) return;

    event.preventDefault();
    options.focusIndex(nextIndex);
  };

  const handlePointerDown = (event: PointerEvent & { currentTarget: HTMLDivElement }) => {
    if (event.button !== 0) return;
    drag = { active: true, moved: false, startX: event.clientX, lastIndex: -1 };
  };

  const handlePointerMove = (event: PointerEvent & { currentTarget: HTMLDivElement }) => {
    if (!drag.active) return;
    if (!drag.moved) {
      if (Math.abs(event.clientX - drag.startX) < 3) return;
      drag.moved = true;
      event.currentTarget.setPointerCapture(event.pointerId);
    }
    suppressClick = true;
    navigateFromPointer(event.clientX, "auto");
  };

  const handlePointerUp = (event: PointerEvent & { currentTarget: HTMLDivElement }) => {
    drag.active = false;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    window.setTimeout(() => {
      suppressClick = false;
    }, 0);
  };

  const handlePointerCancel = () => {
    drag.active = false;
    suppressClick = false;
  };

  const handleClick = (event: MouseEvent & { currentTarget: HTMLDivElement }) => {
    if (suppressClick) return;
    const behavior = getActivationScrollBehavior(event.detail);
    const indexValue = (event.target as HTMLElement).closest<HTMLButtonElement>(
      "[data-timeline-index]",
    )?.dataset.timelineIndex;
    const index = indexValue == null ? null : Number(indexValue);
    const entries = options.entries();
    const entry = index == null || !Number.isInteger(index) ? undefined : entries[index];
    if (entry) {
      options.onNavigate(entry, behavior);
      return;
    }
    navigateFromPointer(event.clientX, behavior);
  };

  return {
    handleKeyDown,
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handlePointerCancel,
    handleClick,
  };
}
