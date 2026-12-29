import { SAMPLE_SESSIONS_UPDATED_EVENT } from "@codesesh/contract/test-fixtures";
import { cleanup, renderHook } from "@solidjs/testing-library";
import { flush } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SessionsUpdatedEvent } from "@codesesh/contract";
import { useLiveSync } from "./useLiveSync";

let sessionsCallback: ((event: SessionsUpdatedEvent) => void) | undefined;
let reconnectCallback: (() => void) | undefined;
let disconnectCallback: (() => void) | undefined;

// oxlint-disable-next-line anti-slop/no-module-mocking -- Drive subscription events and observe telemetry without a live SSE server.
vi.mock("../lib/api", () => ({
  reconcileLiveSnapshotRevision: vi.fn(() => () => {}),
  resetLiveSnapshotRevision: vi.fn(),
  subscribeSessionUpdates: vi.fn(
    (
      onSessions: (event: SessionsUpdatedEvent) => void,
      _onScanStatus?: unknown,
      onReconnect?: () => void,
      onDisconnect?: () => void,
    ) => {
      sessionsCallback = onSessions;
      reconnectCallback = onReconnect;
      disconnectCallback = onDisconnect;
      return () => {};
    },
  ),
}));

function makeDeps(visibleNewSessions = 0) {
  return {
    applyLiveEvent: vi.fn().mockResolvedValue({
      visibleNewSessions,
    }),
    resyncLiveState: vi.fn().mockResolvedValue(undefined),
    setScanStatus: vi.fn(),
  };
}

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.clearAllMocks();
  sessionsCallback = undefined;
  reconnectCallback = undefined;
  disconnectCallback = undefined;
});

describe("useLiveSync", () => {
  it("holds session events while the page is hidden and applies them once visible", async () => {
    vi.useFakeTimers();
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const deps = makeDeps();
    renderHook(() => useLiveSync(deps));

    sessionsCallback?.(SAMPLE_SESSIONS_UPDATED_EVENT);
    sessionsCallback?.(SAMPLE_SESSIONS_UPDATED_EVENT);
    await vi.advanceTimersByTimeAsync(5_000);
    flush();
    expect(deps.applyLiveEvent).not.toHaveBeenCalled();

    visibility.mockReturnValue("visible");
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(500);
    flush();
    expect(deps.applyLiveEvent).toHaveBeenCalledOnce();
  });

  it("caps hidden-tab delta accumulation and triggers a single resync when visible", async () => {
    vi.useFakeTimers();
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    const deps = makeDeps();
    renderHook(() => useLiveSync(deps));

    for (let i = 0; i < 25; i += 1) {
      sessionsCallback?.({
        ...SAMPLE_SESSIONS_UPDATED_EVENT,
        timestamp: SAMPLE_SESSIONS_UPDATED_EVENT.timestamp + i,
      });
    }
    await vi.advanceTimersByTimeAsync(5_000);
    flush();
    expect(deps.applyLiveEvent).not.toHaveBeenCalled();
    expect(deps.resyncLiveState).not.toHaveBeenCalled();

    visibility.mockReturnValue("visible");
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(0);
    flush();
    expect(deps.applyLiveEvent).not.toHaveBeenCalled();
    expect(deps.resyncLiveState).toHaveBeenCalledOnce();
  });

  it("merges events that arrive during a slow update into one follow-up", async () => {
    vi.useFakeTimers();
    const deps = makeDeps();
    let finishUpdate!: () => void;
    deps.applyLiveEvent.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishUpdate = () => resolve({ visibleNewSessions: 0 });
        }),
    );
    renderHook(() => useLiveSync(deps));
    const refs = ["first", "second", "third"].map((sessionId) => ({
      agentName: "claudecode",
      sessionId,
    }));

    for (const [index, reference] of refs.entries()) {
      sessionsCallback?.({
        ...SAMPLE_SESSIONS_UPDATED_EVENT,
        newSessionRefs: [reference],
        changedSessionHeads: [],
        timestamp: SAMPLE_SESSIONS_UPDATED_EVENT.timestamp + index,
      });
      await vi.advanceTimersByTimeAsync(500);
      flush();
    }
    expect(deps.applyLiveEvent).toHaveBeenCalledOnce();

    finishUpdate();
    await vi.advanceTimersByTimeAsync(500);
    flush();
    expect(deps.applyLiveEvent).toHaveBeenCalledTimes(2);
    expect(deps.applyLiveEvent).toHaveBeenLastCalledWith(
      expect.objectContaining({ newSessionRefs: refs.slice(1) }),
    );
  });

  it("clears the notice and explicitly resyncs the store on reconnect", async () => {
    const deps = makeDeps();
    const { result } = renderHook(() => useLiveSync(deps));
    disconnectCallback?.();
    flush();

    reconnectCallback?.();
    await Promise.resolve();
    await Promise.resolve();
    await Promise.resolve();
    flush();

    expect(result.liveNotice).toBeNull();
    expect(deps.resyncLiveState).toHaveBeenCalledOnce();
    expect(deps.applyLiveEvent).not.toHaveBeenCalled();
  });
  it.each(["reconnect", "event-failure"])(
    "retries a failed resync after %s until recovery succeeds",
    async (trigger) => {
      vi.useFakeTimers();
      vi.spyOn(console, "error").mockImplementation(() => {});
      const deps = makeDeps();
      let finishRecovery!: () => void;
      deps.resyncLiveState
        .mockRejectedValueOnce(new Error("HTTP unavailable"))
        .mockImplementationOnce(
          () =>
            new Promise<void>((resolve) => {
              finishRecovery = resolve;
            }),
        );
      const { result } = renderHook(() => useLiveSync(deps));

      if (trigger === "reconnect") {
        reconnectCallback?.();
        await vi.advanceTimersByTimeAsync(0);
      } else {
        deps.applyLiveEvent.mockRejectedValueOnce(new Error("Event apply failed"));
        sessionsCallback?.(SAMPLE_SESSIONS_UPDATED_EVENT);
        await vi.advanceTimersByTimeAsync(500);
      }
      flush();
      expect(result.liveNotice).toBe("Live data may be out of date; synchronizing…");

      await vi.advanceTimersByTimeAsync(5_000);
      flush();
      expect(deps.resyncLiveState).toHaveBeenCalledTimes(2);
      expect(result.liveNotice).toBe("Live data may be out of date; synchronizing…");

      finishRecovery();
      await vi.advanceTimersByTimeAsync(0);
      flush();
      expect(result.liveNotice).toBeNull();
      await vi.advanceTimersByTimeAsync(15_000);
      flush();
      expect(deps.resyncLiveState).toHaveBeenCalledTimes(2);
    },
  );
});
