import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TriStateCheckbox, type CheckState } from "./tri-state-checkbox";

afterEach(cleanup);

function getIndicator(checkbox: HTMLElement): HTMLElement {
  const indicator = checkbox.nextElementSibling;
  if (!(indicator instanceof HTMLElement)) {
    throw new Error("Expected visible checkbox indicator sibling");
  }
  return indicator;
}

describe("TriStateCheckbox", () => {
  it.each<CheckState>(["unchecked", "checked", "indeterminate"])(
    "wires peer keyboard focus ring classes in %s state",
    (state) => {
      render(<TriStateCheckbox state={state} onToggle={vi.fn()} label={`Option ${state}`} />);

      const input = screen.getByRole("checkbox", { name: `Option ${state}` });
      expect(input).toBeInstanceOf(HTMLInputElement);
      expect(input.className).toContain("peer");
      expect(input.className).toContain("opacity-0");

      const indicator = getIndicator(input);
      expect(indicator.getAttribute("aria-hidden")).toBe("true");
      expect(indicator.className).toContain("peer-focus-visible:outline-2");
      expect(indicator.className).toContain("peer-focus-visible:outline-offset-2");
      expect(indicator.className).toContain("peer-focus-visible:outline-[var(--focus-ring)]");
      expect(indicator.className).toContain(
        "peer-focus-visible:shadow-[0_0_0_2px_var(--console-surface)]",
      );
    },
  );

  it("syncs checked, unchecked, and mixed states and invokes onToggle", () => {
    const onToggle = vi.fn();
    const { rerender } = render(
      <TriStateCheckbox state="unchecked" onToggle={onToggle} label="All tools" />,
    );

    const input = screen.getByRole("checkbox", { name: "All tools" });
    if (!(input instanceof HTMLInputElement)) {
      throw new Error("Expected HTMLInputElement");
    }

    expect(input.checked).toBe(false);
    expect(input.indeterminate).toBe(false);
    expect(input.getAttribute("aria-checked")).toBe("false");

    fireEvent.click(input);
    expect(onToggle).toHaveBeenCalledTimes(1);

    rerender(<TriStateCheckbox state="checked" onToggle={onToggle} label="All tools" />);
    expect(input.checked).toBe(true);
    expect(input.indeterminate).toBe(false);
    expect(input.getAttribute("aria-checked")).toBe("true");

    rerender(<TriStateCheckbox state="indeterminate" onToggle={onToggle} label="All tools" />);
    expect(input.checked).toBe(false);
    expect(input.indeterminate).toBe(true);
    expect(input.getAttribute("aria-checked")).toBe("mixed");

    fireEvent.click(input);
    expect(onToggle).toHaveBeenCalledTimes(2);
  });
});
