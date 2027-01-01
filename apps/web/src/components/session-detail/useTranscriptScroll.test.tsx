import { createEffect, createSignal, flush } from "solid-js";
import { cleanup, fireEvent, render } from "@solidjs/testing-library";
import { afterEach, expect, it, vi } from "vitest";
import { useTranscriptScroll } from "./useTranscriptScroll";

function Transcript(props: {
  revision: number;
  followTail?: boolean;
  layoutVersion?: number;
  onCaptureReady?: (capture: () => void) => void;
}) {
  const { containerRef, captureAnchor } = useTranscriptScroll(
    () => props.revision,
    () => props.followTail ?? true,
    () => props.layoutVersion ?? 0,
  );
  createEffect(
    () => props.onCaptureReady,
    (onCaptureReady) => {
      onCaptureReady?.(captureAnchor);
    },
  );
  return (
    <div ref={containerRef}>
      <div data-message-id="first">First {props.revision}</div>
      <div data-message-id="second">Second {props.revision}</div>
    </div>
  );
}

afterEach(() => {
  cleanup();
  // Unstub globals before restoring real timers so stubbed rAF does not restore Sinon's fake rAF.
  vi.unstubAllGlobals();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("coalesces rapid scroll events into one animation-frame anchor capture", () => {
  vi.useFakeTimers();
  const rafQueue: FrameRequestCallback[] = [];
  vi.stubGlobal(
    "requestAnimationFrame",
    vi.fn((callback: FrameRequestCallback) => {
      rafQueue.push(callback);
      return rafQueue.length;
    }),
  );
  vi.stubGlobal("cancelAnimationFrame", vi.fn());

  const parent = document.createElement("div");
  parent.style.overflowY = "auto";
  document.body.append(parent);
  Object.defineProperty(parent, "scrollHeight", { value: 2000 });
  Object.defineProperty(parent, "clientHeight", { value: 400 });

  const view = render(() => <Transcript revision={0} />, { container: parent });
  const container = view.container.firstElementChild as HTMLElement;
  const querySpy = vi.spyOn(container, "querySelectorAll");

  fireEvent.scroll(parent);
  fireEvent.scroll(parent);
  fireEvent.scroll(parent);

  expect(querySpy).not.toHaveBeenCalled();
  expect(rafQueue).toHaveLength(1);

  rafQueue.shift()?.(16);

  expect(querySpy).toHaveBeenCalledTimes(1);
  view.unmount();
  parent.remove();
});

it("does not fight user scrolling on ResizeObserver height changes, while compensating shifts above the anchor", () => {
  let resizeCallback: ResizeObserverCallback | null = null;
  const triggerResize = () => resizeCallback?.([], {} as ResizeObserver);
  class StubResizeObserver {
    constructor(callback: ResizeObserverCallback) {
      resizeCallback = callback;
    }
    observe() {}
    unobserve() {}
    disconnect() {}
  }
  vi.stubGlobal("ResizeObserver", StubResizeObserver);

  const rafQueue: FrameRequestCallback[] = [];
  vi.stubGlobal(
    "requestAnimationFrame",
    vi.fn((callback: FrameRequestCallback) => {
      rafQueue.push(callback);
      return rafQueue.length;
    }),
  );
  vi.stubGlobal("cancelAnimationFrame", vi.fn());

  const parent = document.createElement("div");
  parent.style.overflowY = "auto";
  document.body.append(parent);
  let height = 2000;
  Object.defineProperty(parent, "scrollHeight", { get: () => height });
  Object.defineProperty(parent, "clientHeight", { value: 400 });
  const scrollTo = vi.fn((options?: ScrollToOptions | number) => {
    if (typeof options === "object") parent.scrollTop = options.top ?? parent.scrollTop;
  });
  parent.scrollTo = scrollTo;

  const view = render(() => <Transcript revision={0} />, { container: parent });
  const firstRow = view.getByText("First 0");
  let contentTop = 0;
  // Simulate real browser geometry where viewport top = contentTop - parent.scrollTop.
  vi.spyOn(firstRow, "getBoundingClientRect").mockImplementation(
    () =>
      ({
        top: contentTop - parent.scrollTop,
        bottom: contentTop - parent.scrollTop + 400,
      }) as DOMRect,
  );

  // User scrolls down while rows below grow container height (contentTop of firstRow unchanged).
  parent.scrollTop = 300;
  fireEvent.scroll(parent);
  height = 2400;
  triggerResize();

  expect(scrollTo).not.toHaveBeenCalled();

  // When rows above the visible anchor shrink (e.g. virtualized row measurements after a hash jump),
  // scrollTop adjusts by the exact delta so the anchor stays in the viewport.
  contentTop = -140;
  triggerResize();

  expect(scrollTo).toHaveBeenCalledWith({ top: 160, behavior: "auto" });
  view.unmount();
  parent.remove();
});

it("keeps history pages in place and follows live appends after reaching the end", () => {
  const parent = document.createElement("div");
  parent.style.overflowY = "auto";
  document.body.append(parent);
  let height = 1000;
  Object.defineProperty(parent, "scrollHeight", { get: () => height });
  Object.defineProperty(parent, "clientHeight", { value: 200 });
  parent.scrollTop = 800;
  const scroll = vi.fn((options?: ScrollToOptions | number) => {
    if (typeof options === "object") parent.scrollTop = options.top ?? parent.scrollTop;
  });
  parent.scrollTo = scroll;

  const [revision, setRevision] = createSignal(0);
  const [followTail, setFollowTail] = createSignal(false);
  const view = render(() => <Transcript revision={revision()} followTail={followTail()} />, {
    container: parent,
  });
  scroll.mockClear();
  height = 1400;
  setRevision(1);
  flush();
  expect(scroll).not.toHaveBeenCalled();

  parent.scrollTop = 1200;
  fireEvent.scroll(parent);
  height = 1800;
  setRevision(2);
  setFollowTail(true);
  flush();
  expect(scroll).not.toHaveBeenCalled();

  parent.scrollTop = 1600;
  fireEvent.scroll(parent);
  height = 2000;
  setRevision(3);
  flush();
  expect(scroll).toHaveBeenLastCalledWith({ top: 1800, behavior: "auto" });
  view.unmount();
  parent.remove();
});

it("keeps a jumped-to virtualized target in view when newly mounted rows above shrink", () => {
  const rafQueue: FrameRequestCallback[] = [];
  vi.stubGlobal(
    "requestAnimationFrame",
    vi.fn((callback: FrameRequestCallback) => {
      rafQueue.push(callback);
      return rafQueue.length;
    }),
  );
  vi.stubGlobal("cancelAnimationFrame", vi.fn());

  const parent = document.createElement("div");
  parent.style.overflowY = "auto";
  document.body.append(parent);
  let height = 140000;
  Object.defineProperty(parent, "scrollHeight", { get: () => height });
  Object.defineProperty(parent, "clientHeight", { value: 720 });
  parent.scrollTo = (options?: ScrollToOptions | number) => {
    if (typeof options === "object" && options.top != null) parent.scrollTop = options.top;
  };

  let flushCapture = () => {};
  let targetContentTop = 131000;
  const [layoutVersion, setLayoutVersion] = createSignal(0);
  const view = render(
    () => (
      <Transcript
        revision={0}
        layoutVersion={layoutVersion()}
        onCaptureReady={(fn) => {
          flushCapture = fn;
        }}
      />
    ),
    { container: parent },
  );
  const firstRow = view.getByText("First 0");
  vi.spyOn(firstRow, "getBoundingClientRect").mockImplementation(
    () =>
      ({
        top: targetContentTop - parent.scrollTop,
        bottom: targetContentTop - parent.scrollTop + 90,
      }) as DOMRect,
  );

  // Jump to distant row (simulating scrollToIndex + scrollIntoView) before rAF capture runs.
  parent.scrollTop = 130700;
  fireEvent.scroll(parent);
  expect(targetContentTop - parent.scrollTop).toBe(300);

  // Measurement commit flushes capture before updating row positions (-1140px shrink above).
  flushCapture();
  targetContentTop -= 1140;
  height -= 1140;
  setLayoutVersion(1);
  flush();

  // Target stays at the exact same viewport offset (300px) inside the 720px viewport.
  expect(parent.scrollTop).toBe(129560);
  expect(targetContentTop - parent.scrollTop).toBe(300);
  view.unmount();
  parent.remove();
});

it("restores viewport anchor if browser unclamps scrollTop when pagination grows scrollHeight", () => {
  const parent = document.createElement("div");
  parent.style.overflowY = "auto";
  document.body.append(parent);
  let height = 59355;
  Object.defineProperty(parent, "scrollHeight", { get: () => height });
  Object.defineProperty(parent, "clientHeight", { value: 659 });
  parent.scrollTop = 58696;
  parent.scrollTo = (options?: ScrollToOptions | number) => {
    if (typeof options === "object" && options.top != null) parent.scrollTop = options.top;
  };

  const rowContentTop = 58957;
  const [revision, setRevision] = createSignal(0);
  const view = render(() => <Transcript revision={revision()} followTail={false} />, {
    container: parent,
  });
  const firstRow = view.getByText("First 0");
  vi.spyOn(firstRow, "getBoundingClientRect").mockImplementation(
    () =>
      ({
        top: rowContentTop - parent.scrollTop,
        bottom: rowContentTop - parent.scrollTop + 109,
      }) as DOMRect,
  );

  // Establish initial anchor at clamped bottom (viewport top = 261).
  setRevision(1);
  flush();
  expect(rowContentTop - parent.scrollTop).toBe(261);

  // Pagination appends rows and Chromium unclamps scrollTop back to a prior higher offset
  // without firing a user scroll event.
  height = 121755;
  parent.scrollTop = 60406;
  setRevision(2);
  flush();

  expect(parent.scrollTop).toBe(58696);
  expect(rowContentTop - parent.scrollTop).toBe(261);
  view.unmount();
  parent.remove();
});
