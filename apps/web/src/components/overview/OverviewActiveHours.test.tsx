import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setLanguagePreference } from "../../i18n/language";
import { OverviewActiveHours } from "./OverviewActiveHours";

const counts = Array<number>(84).fill(0);
counts[0] = 4;
counts[12] = 1;
const activity = { timeZone: "Asia/Shanghai", counts };
afterEach(() => {
  cleanup();
  setLanguagePreference("en");
});

describe("active hours chart", () => {
  const rowHeaders = () => screen.getAllByRole("rowheader").map((header) => header.textContent);

  it("reorders weekdays when language changes without moving message counts", () => {
    render(<OverviewActiveHours activity={activity} />);
    expect(rowHeaders()).toEqual(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
    act(() => setLanguagePreference("zh-CN"));
    expect(rowHeaders()[0]).toBe("周一");
    expect(screen.getByRole("button", { name: "周日 · 00:00–02:00 · 4 条用户消息" })).toBeTruthy();
    act(() => setLanguagePreference("ja"));
    expect(rowHeaders()[0]).toBe("日");
    expect(screen.getByText(/タイムゾーン：Asia\/Shanghai/)).toBeTruthy();
  });

  it("summarizes the busiest slot, period shares and weekend share", () => {
    render(<OverviewActiveHours activity={activity} />);
    expect(screen.getByText("Most active").parentElement!.textContent).toContain("Sun 00:00–02:00");
    const share = (term: string) => screen.getByText(term).nextElementSibling?.textContent;
    expect(share("Overnight")).toBe("100%");
    expect(share("Evening")).toBe("0%");
    expect(share("Weekend")).toBe("80%");
  });

  it("opens the slot tooltip on the first tap when focus precedes click", () => {
    render(<OverviewActiveHours activity={activity} />);
    const cell = screen.getByRole("button", { name: "Sun · 00:00–02:00 · 4 user messages" });
    vi.spyOn(cell, "matches").mockReturnValue(false);

    fireEvent.focus(cell);
    fireEvent.click(cell);

    expect(screen.getByRole("tooltip").textContent).toContain("4 user messages");
  });

  it("keeps the slot tooltip open when hovering the popup and dismisses on Escape without moving focus", () => {
    render(<OverviewActiveHours activity={activity} />);
    const cell = screen.getByRole("button", { name: "Sun · 00:00–02:00 · 4 user messages" });

    fireEvent.pointerEnter(cell, { pointerType: "mouse" });
    fireEvent.mouseEnter(cell);

    const tooltip = screen.getByRole("tooltip");
    expect(tooltip.textContent).toContain("4 user messages");
    expect(tooltip.className).not.toContain("pointer-events-none");
    expect(cell.getAttribute("aria-describedby")).toBe(tooltip.id);

    fireEvent.mouseLeave(cell, { relatedTarget: tooltip });
    fireEvent.mouseEnter(tooltip);
    expect(screen.getByRole("tooltip")).toBe(tooltip);

    cell.focus();
    fireEvent.keyDown(cell, { key: "Escape" });
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(document.activeElement).toBe(cell);
  });
});
