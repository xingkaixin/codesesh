import { createSignal, flush, onSettled } from "solid-js";
import { cleanup, fireEvent, render, screen } from "@solidjs/testing-library";
import { useNavigate, type Navigator } from "@solidjs/router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createTestRouter } from "../test/router-helper";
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

function AppShell(props: {
  onReadRestoring?: (restoring: boolean) => void;
  onMountNavigate?: (navigate: Navigator) => void;
}) {
  const [ready, setReady] = createSignal(true);
  const navigate = useNavigate();
  onSettled(() => props.onMountNavigate?.(navigate));
  const isRestoringSavedScroll = useMobileScrollRestoration(ready);
  return (
    <div>
      <button type="button" onClick={() => setReady((current) => !current)}>
        {ready() ? "ready" : "loading"}
      </button>
      <button type="button" onClick={() => props.onReadRestoring?.(isRestoringSavedScroll())}>
        check-restoring
      </button>
    </div>
  );
}

function renderMobileScrollTest(initialPath: string, onReadRestoring: (value: boolean) => void) {
  let navigate!: Navigator;
  const { Router } = createTestRouter(initialPath);
  render(() => (
    <Router>
      {() => (
        <AppShell
          onReadRestoring={onReadRestoring}
          onMountNavigate={(nav) => {
            navigate = nav;
          }}
        />
      )}
    </Router>
  ));
  flush();
  return { navigate };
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
  it("opens new routes at top, preserves scroll on same-route replace, and migrates pending POP restore across same-path replace", () => {
    let restoringFlag = false;
    const { navigate } = renderMobileScrollTest("/codex/s1#message-2", (value) => {
      restoringFlag = value;
    });

    scrollYValue = 3500;
    window.dispatchEvent(new Event("scroll"));

    // Same-route replace (e.g. Clear highlights) preserves scroll position.
    navigate("/codex/s1#message-2", {
      replace: true,
      scroll: false,
      state: null,
    });
    flush();
    expect(scrollYValue).toBe(3500);

    // Pushing a different route starts at top.
    navigate("/projects", { scroll: false });
    flush();
    expect(scrollYValue).toBe(0);

    // POP back to session while skeleton is loading (ready = false, short document).
    fireEvent.click(screen.getByRole("button", { name: "ready" }));
    flush();
    setDocumentMetrics(1022, 844);
    navigate(-1);
    flush();
    expect(scrollYValue).toBe(0);

    // Same-path REPLACE (e.g. useTimeWindow syncing ?range=7d) must keep the pending restore
    // and keep suppressing hash anchor jumps.
    navigate("/codex/s1?range=7d#message-2", { replace: true, scroll: false });
    flush();
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(true);

    // Session finishes loading and expands -> restores saved 3500px offset.
    setDocumentMetrics(6000, 844);
    fireEvent.click(screen.getByRole("button", { name: "loading" }));
    flush();
    expect(scrollYValue).toBe(3500);

    // Explicit PUSH to a new hash anchor on the same session stops suppressing anchor jumps.
    navigate("/codex/s1?range=7d#message-5", { scroll: false });
    flush();
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(false);
  });

  it("resets scroll to top and allows hash anchor jumps on POP to an unsaved entry", () => {
    let restoringFlag = true;
    const { navigate } = renderMobileScrollTest("/projects", (value) => {
      restoringFlag = value;
    });

    // Open session from a scrolled page while ready = true; programmatic scrollTo(0) fires
    // an async scroll event at scrollY === 0, which must not create a saved position.
    scrollYValue = 3500;
    window.dispatchEvent(new Event("scroll"));
    navigate("/codex/s2#message-2", { scroll: false });
    flush();
    expect(scrollYValue).toBe(0);
    window.dispatchEvent(new Event("scroll"));
    navigate(-1);
    flush();
    expect(scrollYValue).toBe(3500);
    navigate(1);
    flush();
    expect(scrollYValue).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(false);
    // Repeated round-trip after programmatic scrollTo(0) on unsaved POP must also stay false.
    window.dispatchEvent(new Event("scroll"));
    navigate(-1);
    flush();
    navigate(1);
    flush();
    expect(scrollYValue).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "check-restoring" }));
    expect(restoringFlag).toBe(false);
  });
});
