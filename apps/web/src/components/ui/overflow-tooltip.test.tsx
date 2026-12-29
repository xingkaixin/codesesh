import { createSignal, flush } from "solid-js";
import { cleanup, fireEvent, render, screen } from "@solidjs/testing-library";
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
    render(() => (
      <OverflowTooltipGroup>
        <OverflowTooltip text="Short label">
          <span data-testid="short">Short label</span>
        </OverflowTooltip>
        <OverflowTooltip text="First very long label">
          <span data-testid="first" class="block truncate">
            First very long label
          </span>
        </OverflowTooltip>
        <OverflowTooltip text="Second very long label">
          <span data-testid="second" data-overflow-check="">
            Second very long label
          </span>
        </OverflowTooltip>
      </OverflowTooltipGroup>
    ));

    const shortTrigger = screen.getByTestId("short").parentElement!;
    setDimensions(shortTrigger, 120, 80);

    fireEvent.pointerEnter(shortTrigger, { pointerType: "mouse" });
    vi.advanceTimersByTime(400);
    flush();
    expect(screen.queryByRole("tooltip")).toBeNull();

    const firstTarget = screen.getByTestId("first");
    const firstTrigger = firstTarget.parentElement!;
    setDimensions(firstTarget, 100, 220);

    fireEvent.pointerEnter(firstTrigger, { pointerType: "mouse" });
    flush();
    expect(screen.queryByRole("tooltip")).toBeNull();
    vi.advanceTimersByTime(300);
    flush();
    expect(screen.getByRole("tooltip").textContent).toBe("First very long label");

    fireEvent.pointerLeave(firstTrigger);
    flush();
    expect(screen.queryByRole("tooltip")).toBeNull();

    const secondTarget = screen.getByTestId("second");
    const secondTrigger = secondTarget.parentElement!;
    setDimensions(secondTarget, 100, 240);

    fireEvent.pointerEnter(secondTrigger, { pointerType: "mouse" });
    flush();
    expect(screen.getByRole("tooltip").textContent).toBe("Second very long label");
  });

  it("binds keyboard focus, aria-describedby, and Escape dismissal to the focus owner", () => {
    render(() => (
      <button type="button" data-testid="outer-btn">
        <OverflowTooltip text="Outer button long label" always>
          <span>Outer button long label</span>
        </OverflowTooltip>
      </button>
    ));

    const outerButton = screen.getByTestId("outer-btn");
    vi.spyOn(outerButton, "matches").mockReturnValue(true);

    fireEvent.focus(outerButton);
    vi.advanceTimersByTime(300);
    flush();
    const tooltip = screen.getByRole("tooltip");
    expect(tooltip.textContent).toBe("Outer button long label");
    expect(outerButton.getAttribute("aria-describedby")).toBe(tooltip.id);

    fireEvent.keyDown(window, { key: "Escape" });
    flush();
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(outerButton.getAttribute("aria-describedby")).toBeNull();
  });

  it("closes and clears aria-describedby when text becomes empty and stays closed if text returns", () => {
    const [text, setText] = createSignal<string | undefined>("$1,234,567.89");
    const [label, setLabel] = createSignal("$1.23M");
    render(() => (
      <OverflowTooltip text={text()} always>
        <span data-testid="val">{label()}</span>
      </OverflowTooltip>
    ));

    const trigger = screen.getByTestId("val").parentElement!;
    fireEvent.pointerEnter(trigger, { pointerType: "mouse" });
    vi.advanceTimersByTime(300);
    flush();
    expect(screen.getByRole("tooltip").textContent).toBe("$1,234,567.89");
    expect(trigger.getAttribute("aria-describedby")).toBeTruthy();

    setText(undefined);
    setLabel("$1,234,567.89");
    flush();
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(trigger.getAttribute("aria-describedby")).toBeNull();

    setText("$1,234,567.89");
    setLabel("$1.23M");
    flush();
    expect(screen.queryByRole("tooltip")).toBeNull();
  });
});
