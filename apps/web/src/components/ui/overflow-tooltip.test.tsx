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

  it("keeps the tooltip open when moving the pointer onto the popup and omits pointer-events-none", () => {
    render(
      <OverflowTooltip text="Full truncated tooltip text" always>
        <span data-testid="label">Truncated...</span>
      </OverflowTooltip>,
    );

    const trigger = screen.getByTestId("label").parentElement!;
    fireEvent.pointerEnter(trigger, { pointerType: "mouse" });
    act(() => {
      vi.advanceTimersByTime(300);
    });

    const tooltip = screen.getByRole("tooltip");
    expect(tooltip.textContent).toBe("Full truncated tooltip text");
    expect(tooltip.className).not.toContain("pointer-events-none");

    fireEvent.pointerLeave(trigger, { relatedTarget: tooltip });
    fireEvent.pointerEnter(tooltip, { pointerType: "mouse" });
    expect(screen.getByRole("tooltip")).toBe(tooltip);

    fireEvent.pointerLeave(tooltip, { relatedTarget: document.body });
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("does not nest button elements inside an outer button and attaches openOnPress to a real button", () => {
    render(
      <>
        <button type="button" data-testid="outer-wrapper">
          <OverflowTooltip text="Outer button tooltip" always>
            <span>Outer label</span>
          </OverflowTooltip>
        </button>
        <OverflowTooltip text="Press tooltip for span" always openOnPress>
          <span data-testid="press-span">Tap me</span>
        </OverflowTooltip>
      </>,
    );

    const outerWrapper = screen.getByTestId("outer-wrapper");
    expect(outerWrapper.querySelector("button")).toBeNull();

    const pressButton = screen.getByTestId("press-span").closest("button")!;
    expect(pressButton).toBeTruthy();
    expect(pressButton.tagName).toBe("BUTTON");

    fireEvent.click(pressButton);
    expect(screen.getByRole("tooltip").textContent).toBe("Press tooltip for span");

    fireEvent.click(pressButton);
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});
