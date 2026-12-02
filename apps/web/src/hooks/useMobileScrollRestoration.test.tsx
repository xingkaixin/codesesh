import { useState } from "react";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useMobileScrollRestoration } from "./useMobileScrollRestoration";

let scrollYValue = 0;
let scrollHeightValue = 6000;

function setDocumentMetrics(scrollHeight: number, innerHeight = 844) {
  scrollHeightValue = scrollHeight;
  Object.defineProperty(document.documentElement, "scrollHeight", {
    configurable: true,
    get: () => scrollHeightValue,
  });
  Object.defineProperty(window, "innerHeight", {
    configurable: true,
    value: innerHeight,
  });
}

function AppShell() {
  const [ready, setReady] = useState(true);
  useMobileScrollRestoration(ready);
  return (
    <button type="button" onClick={() => setReady((current) => !current)}>
      {ready ? "ready" : "loading"}
    </button>
  );
}

beforeEach(() => {
  scrollYValue = 0;
  setDocumentMetrics(6000, 844);
  Object.defineProperty(window, "scrollY", {
    configurable: true,
    get: () => scrollYValue,
  });
  vi.spyOn(window, "scrollTo").mockImplementation((options?: ScrollToOptions | number) => {
    if (typeof options === "object" && options?.top != null) {
      scrollYValue = options.top;
    }
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("useMobileScrollRestoration", () => {
  it("opens new routes at top, preserves scroll on same-route replace, and restores async POP scroll once ready", async () => {
    const router = createMemoryRouter(
      [
        {
          path: "/",
          element: <AppShell />,
          children: [{ path: "*" }],
        },
      ],
      { initialEntries: ["/codex/s1"] },
    );
    render(<RouterProvider router={router} />);

    scrollYValue = 3500;
    act(() => {
      window.dispatchEvent(new Event("scroll"));
    });

    // Same-route replace (e.g. Clear highlights) preserves scroll position.
    await act(async () => {
      await router.navigate("/codex/s1", { replace: true, preventScrollReset: true, state: null });
    });
    expect(scrollYValue).toBe(3500);

    // Pushing a different route starts at top.
    await act(async () => {
      await router.navigate("/projects");
    });
    expect(scrollYValue).toBe(0);

    // POP back to session while skeleton is loading (ready = false, short document).
    fireEvent.click(screen.getByRole("button"));
    setDocumentMetrics(1022, 844);
    await act(async () => {
      await router.navigate(-1);
    });
    expect(scrollYValue).toBe(0);

    // Session finishes loading and expands -> restores saved 3500px offset.
    setDocumentMetrics(6000, 844);
    fireEvent.click(screen.getByRole("button"));
    expect(scrollYValue).toBe(3500);
  });
});
