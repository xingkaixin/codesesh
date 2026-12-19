import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { DashboardDailyBucket } from "@codesesh/contract";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { OverviewDailyTokens } from "./OverviewDailyTokens";

const daily: DashboardDailyBucket[] = [
  {
    date: "2026-09-01",
    sessions: 2,
    messages: 10,
    cost: 0.15,
    input: 2_000,
    output: 3_000,
    cache_read: 1_000,
    cache_create: 0,
  },
  {
    date: "2026-09-02",
    sessions: 4,
    messages: 20,
    cost: 0.35,
    input: 4_000,
    output: 6_000,
    cache_read: 4_000,
    cache_create: 0,
  },
];

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("OverviewDailyTokens tooltip", () => {
  it("stays open when moving the pointer from a column onto the tooltip popup and closes on leave", () => {
    render(<OverviewDailyTokens daily={daily} />);

    const columns = screen.getAllByTestId("overview-daily-column");
    fireEvent.pointerEnter(columns[0]!, { pointerType: "mouse" });

    const tooltip = screen.getByRole("tooltip");
    expect(tooltip.className).not.toContain("pointer-events-none");
    expect(tooltip.textContent).toContain("2 sessions");

    fireEvent.pointerLeave(columns[0]!, { pointerType: "mouse", relatedTarget: tooltip });
    fireEvent.pointerEnter(tooltip, { pointerType: "mouse" });

    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(screen.getByRole("tooltip")).toBe(tooltip);

    fireEvent.pointerLeave(tooltip, { pointerType: "mouse", relatedTarget: document.body });
    act(() => {
      vi.advanceTimersByTime(200);
    });
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("dismisses a pointer-hovered chart tooltip immediately on window Escape", () => {
    render(<OverviewDailyTokens daily={daily} />);

    const columns = screen.getAllByTestId("overview-daily-column");
    fireEvent.pointerEnter(columns[1]!, { pointerType: "mouse" });
    expect(screen.getByRole("tooltip").textContent).toContain("4 sessions");

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});
