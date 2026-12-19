import { cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SessionMessageTimeline } from "./SessionMessageTimeline";
import type { SessionTimelineEntry } from "./timeline";
import { createTimelineAnchorRegistry } from "./TimelineAnchorRegistry";

const entries: SessionTimelineEntry[] = [
  {
    id: "user-1",
    kind: "user",
    anchorId: "user-1",
    messageIndex: 0,
    tooltip: "User · First",
  },
  {
    id: "agent-1",
    kind: "agent",
    anchorId: "agent-1",
    messageIndex: 1,
    tooltip: "Agent · Second",
  },
  {
    id: "tool-1",
    kind: "tool-read",
    anchorId: "tool-1",
    messageIndex: 2,
    tooltip: "Read · Read",
  },
];

afterEach(cleanup);

function renderTimeline(timelineEntries = entries) {
  const onNavigate = vi.fn();
  const view = render(
    <SessionMessageTimeline
      entries={timelineEntries}
      anchorRegistry={createTimelineAnchorRegistry()}
      onNavigate={onNavigate}
    />,
  );
  const track = view.getByTestId("session-timeline-track");
  Object.defineProperties(track, {
    getBoundingClientRect: {
      configurable: true,
      value: () => ({ left: 0, width: 300 }),
    },
    hasPointerCapture: { value: () => false },
    releasePointerCapture: { value: vi.fn() },
    setPointerCapture: { value: vi.fn() },
  });
  return { ...view, onNavigate };
}

describe("SessionMessageTimeline", () => {
  it("keeps a color block clickable after a pointer press", () => {
    const { getAllByRole, onNavigate } = renderTimeline();
    const target = getAllByRole("button")[2]!;

    fireEvent.pointerDown(target, { button: 0, clientX: 250, pointerId: 1 });
    fireEvent.pointerUp(target, { button: 0, clientX: 250, pointerId: 1 });
    fireEvent.click(target, { clientX: 250, detail: 1 });

    expect(onNavigate).toHaveBeenCalledOnce();
    expect(onNavigate).toHaveBeenCalledWith(entries[2], "smooth");
  });

  it("keeps the timeline tooltip open while hovering the popup and exposes aria-describedby", () => {
    const { getAllByRole, getByRole, queryByRole } = renderTimeline();
    const firstSegment = getAllByRole("button")[0]!;

    fireEvent.pointerEnter(firstSegment, { pointerType: "mouse" });
    fireEvent.mouseEnter(firstSegment);

    const tooltip = getByRole("tooltip");
    expect(tooltip.textContent).toBe("User · First");
    expect(tooltip.className).not.toContain("pointer-events-none");
    expect(firstSegment.getAttribute("aria-describedby")).toBe(tooltip.id);

    fireEvent.mouseLeave(firstSegment, { relatedTarget: tooltip });
    fireEvent.mouseEnter(tooltip);
    expect(getByRole("tooltip")).toBe(tooltip);

    fireEvent(
      tooltip.parentElement!,
      new MouseEvent("mouseleave", {
        bubbles: false,
        clientX: 500,
        clientY: 500,
        relatedTarget: document.body,
      }),
    );
    expect(queryByRole("tooltip")).toBeNull();
    expect(firstSegment.getAttribute("aria-describedby")).toBeNull();
  });

  it("dismisses an open timeline tooltip on Escape without moving keyboard focus", () => {
    const { getAllByRole, getByRole, queryByRole } = renderTimeline();
    const secondSegment = getAllByRole("button")[1]!;

    secondSegment.focus();
    fireEvent.focus(secondSegment);
    expect(getByRole("tooltip").textContent).toBe("Agent · Second");
    expect(document.activeElement).toBe(secondSegment);

    fireEvent.keyDown(secondSegment, { key: "Escape" });
    expect(queryByRole("tooltip")).toBeNull();
    expect(document.activeElement).toBe(secondSegment);
  });
});
