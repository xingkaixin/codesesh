import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { DashboardDailyBucket } from "@codesesh/contract";
import { afterEach, describe, expect, it } from "vitest";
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

afterEach(() => {
  cleanup();
});

describe("OverviewDailyTokens tooltip", () => {
  it("keeps pointer-events-none and closes immediately on column pointerLeave", () => {
    render(<OverviewDailyTokens daily={daily} />);

    const columns = screen.getAllByTestId("overview-daily-column");
    fireEvent.pointerEnter(columns[0]!, { pointerType: "mouse" });

    const tooltip = screen.getByRole("tooltip");
    expect(tooltip.className).toContain("pointer-events-none");
    expect(tooltip.textContent).toContain("2 sessions");

    fireEvent.pointerLeave(columns[0]!, { pointerType: "mouse" });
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
