import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { OverflowTooltip, OverflowTooltipGroup } from "./overflow-tooltip";

function setDimensions(element: HTMLElement, clientWidth: number, scrollWidth: number) {
  Object.defineProperty(element, "clientWidth", { configurable: true, value: clientWidth });
  Object.defineProperty(element, "scrollWidth", { configurable: true, value: scrollWidth });
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("OverflowTooltip", () => {
  it("stays silent when text fits, opens after warmup when overflowing, and switches immediately within a group", () => {
    render(
      <OverflowTooltipGroup>
        <OverflowTooltip text="Short label">
          <span data-testid="short">Short label</span>
        </OverflowTooltip>
        <OverflowTooltip text="First very long label">
          <span data-testid="first" className="block truncate">
            First very long label
          </span>
        </OverflowTooltip>
        <OverflowTooltip text="Second very long label">
          <span data-testid="second" data-overflow-check="">
            Second very long label
          </span>
        </OverflowTooltip>
      </OverflowTooltipGroup>,
    );

    const shortTrigger = screen.getByTestId("short").parentElement!;
    setDimensions(shortTrigger, 120, 80);

    fireEvent.pointerEnter(shortTrigger, { pointerType: "mouse" });
    act(() => {
      vi.advanceTimersByTime(400);
    });
    expect(screen.queryByRole("tooltip")).toBeNull();

    const firstTarget = screen.getByTestId("first");
    const firstTrigger = firstTarget.parentElement!;
    setDimensions(firstTarget, 100, 220);

    fireEvent.pointerEnter(firstTrigger, { pointerType: "mouse" });
    expect(screen.queryByRole("tooltip")).toBeNull();
    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(screen.getByRole("tooltip").textContent).toBe("First very long label");

    fireEvent.pointerLeave(firstTrigger);
    expect(screen.queryByRole("tooltip")).toBeNull();

    const secondTarget = screen.getByTestId("second");
    const secondTrigger = secondTarget.parentElement!;
    setDimensions(secondTarget, 100, 240);

    fireEvent.pointerEnter(secondTrigger, { pointerType: "mouse" });
    expect(screen.getByRole("tooltip").textContent).toBe("Second very long label");
  });

  it("binds keyboard focus, aria-describedby, and Escape dismissal to the focus owner", () => {
    render(
      <button type="button" data-testid="outer-btn">
        <OverflowTooltip text="Outer button long label" always>
          <span>Outer button long label</span>
        </OverflowTooltip>
      </button>,
    );

    const outerButton = screen.getByTestId("outer-btn");
    vi.spyOn(outerButton, "matches").mockReturnValue(true);

    fireEvent.focus(outerButton);
    act(() => {
      vi.advanceTimersByTime(300);
    });
    const tooltip = screen.getByRole("tooltip");
    expect(tooltip.textContent).toBe("Outer button long label");
    expect(outerButton.getAttribute("aria-describedby")).toBe(tooltip.id);

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(outerButton.getAttribute("aria-describedby")).toBeNull();
  });

  it("closes and clears aria-describedby when text becomes empty and stays closed if text returns", () => {
    const { rerender } = render(
      <OverflowTooltip text="$1,234,567.89" always>
        <span data-testid="val">$1.23M</span>
      </OverflowTooltip>,
    );

    const trigger = screen.getByTestId("val").parentElement!;
    fireEvent.pointerEnter(trigger, { pointerType: "mouse" });
    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(screen.getByRole("tooltip").textContent).toBe("$1,234,567.89");
    expect(trigger.getAttribute("aria-describedby")).toBeTruthy();

    rerender(
      <OverflowTooltip text={undefined} always>
        <span data-testid="val">$1,234,567.89</span>
      </OverflowTooltip>,
    );
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(trigger.getAttribute("aria-describedby")).toBeNull();

    rerender(
      <OverflowTooltip text="$1,234,567.89" always>
        <span data-testid="val">$1.23M</span>
      </OverflowTooltip>,
    );
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});
