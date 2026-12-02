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

function AppShell({ onReadRestoring }: { onReadRestoring?: (restoring: boolean) => void }) {
  const [ready, setReady] = useState(true);
  const isRestoringSavedScroll = useMobileScrollRestoration(ready);
  return (
    <div>
      <button type="button" onClick={() => setReady((current) => !current)}>
        {ready ? "ready" : "loading"}
      </button>
      <button type="button" onClick={() => onReadRestoring?.(isRestoringSavedScroll())}>
        check-restoring
      </button>
    </div>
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
  it("opens new routes at top, preserves scroll on same-route replace, and migrates pending POP restore across same-path replace", async () => {
    let restoringFlag = false;
    const router = createMemoryRouter(
      [
        {
          path: "/",
          element: <AppShell onReadRestoring={(value) => (restoringFlag = value)} />,
          children: [{ path: "*" }],
        },
      ],
      { initialEntries: ["/codex/s1#message-2"] },
    );
    render(<RouterProvider router={router} />);

    scrollYValue = 3500;
    act(() => {
      window.dispatchEvent(new Event("scroll"));
    });

    // Same-route replace (e.g. Clear highlights) preserves scroll position.
    await act(async () => {
      await router.navigate("/codex/s1#message-2", {
        replace: true,
        preventScrollReset: true,
        state: null,
      });
    });
    expect(scrollYValue).toBe(3500);

    // Pushing a different route starts at top.
    await act(async () => {
      await router.navigate("/projects");
    });
    expect(scrollYValue).toBe(0);

    // POP back to session while skeleton is loading (ready = false, short document).
    fireEvent.click(screen.getByRole("button", { name: "ready" }));
    setDocumentMetrics(1022, 844);
    await act(async () => {
      await router.navigate(-1);
    });
    expect(scrollYValue).toBe(0);

    // Same-path REPLACE (e.g. useTimeWindow syncing ?range=7d) must keep the pending restore
    // and keep suppressing hash anchor jumps.
    await act(async () => {
      await router.navigate("/codex/s1?range=7d#message-2", { replace: true });
    });
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(true);

    // Session finishes loading and expands -> restores saved 3500px offset.
    setDocumentMetrics(6000, 844);
    fireEvent.click(screen.getByRole("button", { name: "loading" }));
    expect(scrollYValue).toBe(3500);

    // Explicit PUSH to a new hash anchor on the same session stops suppressing anchor jumps.
    await act(async () => {
      await router.navigate("/codex/s1?range=7d#message-5");
    });
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(false);
  });

  it("resets scroll to top and allows hash anchor jumps on POP to an unsaved entry", async () => {
    let restoringFlag = true;
    const router = createMemoryRouter(
      [
        {
          path: "/",
          element: <AppShell onReadRestoring={(value) => (restoringFlag = value)} />,
          children: [{ path: "*" }],
        },
      ],
      { initialEntries: ["/projects"] },
    );
    render(<RouterProvider router={router} />);

    // Open session from a scrolled page while ready = true; programmatic scrollTo(0) fires
    // an async scroll event at scrollY === 0, which must not create a saved position.
    scrollYValue = 3500;
    act(() => {
      window.dispatchEvent(new Event("scroll"));
    });
    await act(async () => {
      await router.navigate("/codex/s2#message-2");
    });
    expect(scrollYValue).toBe(0);
    act(() => {
      window.dispatchEvent(new Event("scroll"));
    });
    await act(async () => {
      await router.navigate(-1);
    });
    expect(scrollYValue).toBe(3500);
    await act(async () => {
      await router.navigate(1);
    });
    expect(scrollYValue).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(false);
    // Repeated round-trip after programmatic scrollTo(0) on unsaved POP must also stay false.
    act(() => {
      window.dispatchEvent(new Event("scroll"));
    });
    await act(async () => {
      await router.navigate(-1);
    });
    await act(async () => {
      await router.navigate(1);
    });
    expect(scrollYValue).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(false);
  });
});
