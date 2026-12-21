import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SearchControls, type SearchControlsHandle } from "./SearchControls";

afterEach(cleanup);

function getSearchInput(): HTMLInputElement {
  const input = screen.getByRole("searchbox");
  if (!(input instanceof HTMLInputElement)) {
    throw new Error("Expected searchbox to be an HTMLInputElement");
  }
  return input;
}

describe("SearchControls", () => {
  it("exposes clear, focusAndSelect, and getValue through an object ref", () => {
    const ref = createRef<SearchControlsHandle>();
    const onSubmit = vi.fn();

    const { unmount } = render(
      <SearchControls ref={ref} initialQuery="initial" onSubmit={onSubmit} />,
    );

    const input = getSearchInput();
    expect(ref.current).not.toBeNull();
    expect(ref.current?.getValue()).toBe("initial");

    fireEvent.change(input, { target: { value: "updated query" } });
    expect(ref.current?.getValue()).toBe("updated query");

    const selectSpy = vi.spyOn(input, "select");
    act(() => {
      ref.current?.focusAndSelect();
    });
    expect(document.activeElement).toBe(input);
    expect(selectSpy).toHaveBeenCalledTimes(1);

    act(() => {
      ref.current?.clear();
    });
    expect(input.value).toBe("");
    expect(ref.current?.getValue()).toBe("");

    unmount();
    expect(ref.current).toBeNull();
  });

  it("exposes clear, focusAndSelect, and getValue through a callback ref", () => {
    const seenHandles: Array<SearchControlsHandle | null> = [];
    const onSubmit = vi.fn();

    const { unmount } = render(
      <SearchControls
        ref={(handle) => {
          seenHandles.push(handle);
        }}
        initialQuery="callback"
        onSubmit={onSubmit}
      />,
    );

    const input = getSearchInput();
    const handle = seenHandles.at(-1) ?? null;
    expect(handle).not.toBeNull();
    if (!handle) {
      throw new Error("Expected callback ref to receive SearchControlsHandle");
    }
    expect(handle.getValue()).toBe("callback");

    fireEvent.change(input, { target: { value: "needle" } });
    expect(handle.getValue()).toBe("needle");

    const selectSpy = vi.spyOn(input, "select");
    act(() => {
      handle.focusAndSelect();
    });
    expect(document.activeElement).toBe(input);
    expect(selectSpy).toHaveBeenCalledTimes(1);

    act(() => {
      handle.clear();
    });
    expect(input.value).toBe("");
    expect(handle.getValue()).toBe("");

    unmount();
    expect(seenHandles.at(-1)).toBeNull();
  });

  it("renders without a ref, submits the current query, and syncs external initialQuery changes", () => {
    const onSubmit = vi.fn();

    const { rerender } = render(<SearchControls onSubmit={onSubmit} initialQuery="first" />);

    const input = getSearchInput();
    expect(input.value).toBe("first");

    fireEvent.change(input, { target: { value: "typed query" } });
    fireEvent.submit(screen.getByRole("search"));
    expect(onSubmit).toHaveBeenCalledWith("typed query");

    rerender(<SearchControls onSubmit={onSubmit} initialQuery="synced externally" />);
    expect(input.value).toBe("synced externally");

    fireEvent.submit(screen.getByRole("search"));
    expect(onSubmit).toHaveBeenLastCalledWith("synced externally");
  });
});
