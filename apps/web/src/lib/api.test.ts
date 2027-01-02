// vitest: isolated (verifies module-level live snapshot revision state in api-client)
import { flush } from "solid-js";
import { cleanup, renderHook } from "@solidjs/testing-library";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SAMPLE_DASHBOARD_DATA, SAMPLE_SESSION_HEAD } from "@codesesh/contract/test-fixtures";
import { useLiveSync } from "../hooks/useLiveSync";
import type { DashboardFilters } from "./api";
import {
  fetchDashboard,
  fetchProjects,
  fetchSessionData,
  fetchSessions,
  reconcileLiveSnapshotRevision,
  subscribeSessionUpdates,
} from "./api";
import { createApiClient } from "./api-client";
import { resolveRemoteAccess } from "./remote-access";
import { createSessionUpdateSubscriber } from "./session-updates";

describe("fetchSessions", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("collects cursor pages and publishes the first page", async () => {
    const nextSession = {
      ...SAMPLE_SESSION_HEAD,
    };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve({ sessions: [SAMPLE_SESSION_HEAD], nextCursor: "next-page" }),
      })
      .mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve({ sessions: [nextSession] }),
      });
    vi.stubGlobal("fetch", fetchMock);
    const onFirstPage = vi.fn();

    const result = await fetchSessions({}, undefined, { onFirstPage });

    expect(result.sessions).toEqual([SAMPLE_SESSION_HEAD, nextSession]);
    expect(onFirstPage).toHaveBeenCalledWith([SAMPLE_SESSION_HEAD]);
    expect(fetchMock.mock.calls.map(([url]) => url)).toEqual([
      "/api/sessions?limit=500",
      "/api/sessions?limit=500&cursor=next-page",
    ]);
  });

  it("restarts pagination when the server snapshot changes", async () => {
    const latestSession = {
      ...SAMPLE_SESSION_HEAD,
    };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve({ sessions: [SAMPLE_SESSION_HEAD], nextCursor: "stale" }),
      })
      .mockResolvedValueOnce({ ok: false, status: 409, statusText: "Conflict" })
      .mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve({ sessions: [latestSession] }),
      });
    vi.stubGlobal("fetch", fetchMock);
    const onFirstPage = vi.fn();

    const result = await fetchSessions({}, undefined, { onFirstPage });

    expect(result.sessions).toEqual([latestSession]);
    expect(onFirstPage).toHaveBeenNthCalledWith(1, [SAMPLE_SESSION_HEAD]);
    expect(onFirstPage).toHaveBeenNthCalledWith(2, [latestSession]);
    expect(fetchMock.mock.calls[2]?.[0]).toBe("/api/sessions?limit=500");
  });

  it("retries a transient page failure in place without restarting from page 1", async () => {
    vi.useFakeTimers();
    const secondSession = {
      ...SAMPLE_SESSION_HEAD,
      reference: { ...SAMPLE_SESSION_HEAD.reference, sessionId: "page-2-session" },
    };
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve({ sessions: [SAMPLE_SESSION_HEAD], nextCursor: "page-2" }),
      })
      .mockResolvedValueOnce({ ok: false, status: 503, statusText: "Service Unavailable" })
      .mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve({ sessions: [secondSession] }),
      });
    vi.stubGlobal("fetch", fetchMock);

    const promise = fetchSessions({});
    await vi.advanceTimersByTimeAsync(1_000);
    const result = await promise;

    expect(result.sessions).toEqual([SAMPLE_SESSION_HEAD, secondSession]);
    expect(fetchMock.mock.calls.map(([url]) => url)).toEqual([
      "/api/sessions?limit=500",
      "/api/sessions?limit=500&cursor=page-2",
      "/api/sessions?limit=500&cursor=page-2",
    ]);
    vi.useRealTimers();
  });
});

describe("remote access", () => {
  beforeEach(() => {
    window.sessionStorage.clear();
    window.history.replaceState(null, "", "/");
    FakeEventSource.instances = [];
  });

  afterEach(() => {
    window.sessionStorage.clear();
    window.history.replaceState(null, "", "/");
    vi.unstubAllGlobals();
  });

  it("stores the startup token, removes it from the URL, and authorizes fetch", async () => {
    window.history.replaceState(null, "", "/?access_token=remote-secret");
    const client = createApiClient(resolveRemoteAccess());
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      json: () => Promise.resolve(SAMPLE_DASHBOARD_DATA),
    });
    vi.stubGlobal("fetch", fetchMock);

    await client.fetchDashboard(undefined, {});

    expect(window.location.search).toBe("");
    expect(window.sessionStorage.getItem("codesesh:remote-access-token")).toBe("remote-secret");
    const init = fetchMock.mock.calls[0]![1] as RequestInit;
    expect(new Headers(init.headers).get("Authorization")).toBe("Bearer remote-secret");
  });

  it("adds the startup token to the EventSource URL", () => {
    vi.stubGlobal("EventSource", FakeEventSource);
    window.history.replaceState(null, "", "/?access_token=remote-secret");
    const subscribe = createSessionUpdateSubscriber(resolveRemoteAccess());

    const unsubscribe = subscribe(() => {});

    expect(FakeEventSource.instances.at(-1)?.url).toBe("/api/events?access_token=remote-secret");
    unsubscribe();
  });
});

describe("fetchDashboard", () => {
  const timeZoneQuery = `&timeZone=${encodeURIComponent(Intl.DateTimeFormat().resolvedOptions().timeZone)}`;
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it.each<[string, DashboardFilters, string]>([
    ["unfiltered", {}, "/api/dashboard?days=7"],
    [
      "project",
      { project: { kind: "path", key: "/a/b" } },
      "/api/dashboard?days=7&projectKind=path&projectKey=%2Fa%2Fb",
    ],
    ["agent", { agent: "codex" }, "/api/dashboard?days=7&agent=codex"],
    [
      "project and agent together",
      { project: { kind: "path", key: "/a/b" }, agent: "codex" },
      "/api/dashboard?days=7&projectKind=path&projectKey=%2Fa%2Fb&agent=codex",
    ],
  ])("builds the %s query string", async (_name, filters, expected) => {
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      json: () => Promise.resolve(SAMPLE_DASHBOARD_DATA),
    });
    vi.stubGlobal("fetch", fetchMock);

    await fetchDashboard({ days: 7 }, filters);

    expect(fetchMock.mock.calls[0]?.[0]).toBe(expected + timeZoneQuery);
  });
});

describe("fetchSessionData", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("sends paging options without forwarding them as fetch options", async () => {
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      json: () => Promise.resolve({ messages: [] }),
    });
    vi.stubGlobal("fetch", fetchMock);
    const controller = new AbortController();

    await fetchSessionData("codex", "session", {
      signal: controller.signal,
      messageCursor: "prefix+/=",
      messageLimit: 200,
    });

    expect(fetchMock).toHaveBeenCalledWith(
      "/api/sessions/codex/session?messageCursor=prefix%2B%2F%3D&messageLimit=200",
      { signal: controller.signal },
    );
  });
});

class FakeEventSource {
  static instances: FakeEventSource[] = [];
  static readonly CONNECTING = 0;
  static readonly CLOSED = 2;

  readyState = 0;
  onopen: (() => void) | null = null;
  onerror: (() => void) | null = null;
  listeners: Record<string, ((event: { data: string }) => void)[]> = {};
  closed = false;

  constructor(public url: string) {
    FakeEventSource.instances.push(this);
  }

  addEventListener(type: string, cb: (event: { data: string }) => void) {
    this.listeners[type] ??= [];
    this.listeners[type].push(cb);
  }

  close() {
    this.closed = true;
    this.readyState = FakeEventSource.CLOSED;
  }

  open() {
    this.readyState = 1;
    this.onopen?.();
  }

  emit(type: string, data: unknown) {
    for (const cb of this.listeners[type] ?? []) {
      cb({ data: JSON.stringify(data) });
    }
  }

  interrupt() {
    this.readyState = FakeEventSource.CONNECTING;
    this.onerror?.();
  }

  fail() {
    this.readyState = FakeEventSource.CLOSED;
    this.onerror?.();
  }
}

describe("subscribeSessionUpdates", () => {
  beforeEach(() => {
    FakeEventSource.instances = [];
    vi.stubGlobal("EventSource", FakeEventSource);
    vi.useFakeTimers();
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  function latest(): FakeEventSource {
    const source = FakeEventSource.instances.at(-1);
    if (!source) throw new Error("no EventSource created");
    return source;
  }

  it("calls onDisconnect once when the stream closes, and onReconnect when it recovers", () => {
    const onReconnect = vi.fn();
    const onDisconnect = vi.fn();
    subscribeSessionUpdates(() => {}, undefined, onReconnect, onDisconnect);

    latest().open();
    expect(onReconnect).not.toHaveBeenCalled();

    latest().fail();
    expect(onDisconnect).toHaveBeenCalledTimes(1);

    vi.advanceTimersByTime(1_200);
    latest().open();

    expect(onReconnect).toHaveBeenCalledTimes(1);
    expect(onDisconnect).toHaveBeenCalledTimes(1);
  });

  it("lowers the revision floor on reconnect after a server restart without looping", async () => {
    vi.useRealTimers();
    const fetchMock = vi.fn().mockImplementation(
      async () =>
        new Response(
          JSON.stringify({
            projects: [],
            summary: { projects: 0, sessions: 0, tokens: 0, cost: 0, latestActivity: null },
          }),
          {
            status: 200,
            headers: {
              "content-type": "application/json",
              "x-codesesh-revision": "1",
            },
          },
        ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const onStale = vi.fn();
    let cleanup = reconcileLiveSnapshotRevision(2, onStale, true);
    // Reconnect after server restart resets server revision back to 1.
    cleanup();
    cleanup = reconcileLiveSnapshotRevision(1, onStale, false);

    await fetchProjects({});
    await Promise.resolve();
    expect(onStale).not.toHaveBeenCalled();
    cleanup();
  });

  it("recovers once when reconnect open and HTTP responses arrive before connected after server restart", async () => {
    vi.useRealTimers();
    const fetchMock = vi.fn().mockImplementation(
      async () =>
        new Response(
          JSON.stringify({
            projects: [],
            summary: { projects: 0, sessions: 0, tokens: 0, cost: 0, latestActivity: null },
          }),
          {
            status: 200,
            headers: {
              "content-type": "application/json",
              "x-codesesh-revision": "1",
            },
          },
        ),
    );
    vi.stubGlobal("fetch", fetchMock);

    const resyncLiveState = vi.fn(async () => {
      await fetchProjects({});
      await fetchProjects({});
    });

    const { cleanup: unmount } = renderHook(() =>
      useLiveSync({
        applyLiveEvent: vi.fn().mockResolvedValue({ visibleNewSessions: 0 }),
        resyncLiveState,
        setScanStatus: vi.fn(),
      }),
    );

    const source = latest();
    source.open();
    source.emit("connected", { timestamp: Date.now(), revision: 2 });
    flush();
    expect(resyncLiveState).not.toHaveBeenCalled();

    // Fast server restart (CONNECTING without onDisconnect): open + rev=1 HTTP responses arrive before connected(1).
    source.interrupt();
    await fetchProjects({});
    source.open();
    await Promise.resolve();
    await Promise.resolve();
    source.emit("connected", { timestamp: Date.now(), revision: 1 });
    await Promise.resolve();
    flush();

    expect(resyncLiveState).toHaveBeenCalledTimes(1);
    unmount();
  });

  it("skips onReconnect when SSE reconnects with an unchanged revision", () => {
    const onReconnect = vi.fn();
    const onConnected = vi.fn();
    const unsubscribe = subscribeSessionUpdates(
      vi.fn(),
      undefined,
      onReconnect,
      undefined,
      onConnected,
    );

    const source = latest();
    source.open();
    source.emit("connected", { timestamp: Date.now(), revision: 7 });
    expect(onReconnect).not.toHaveBeenCalled();

    // Transient disconnect followed by reconnect at the exact same snapshot revision.
    source.interrupt();
    source.open();
    source.emit("connected", { timestamp: Date.now(), revision: 7 });
    expect(onReconnect).not.toHaveBeenCalled();
    expect(onConnected).toHaveBeenCalledTimes(2);

    // Next reconnect advances the revision -> must trigger resync.
    source.interrupt();
    source.open();
    source.emit("connected", { timestamp: Date.now(), revision: 8 });
    expect(onReconnect).toHaveBeenCalledTimes(1);

    unsubscribe();
  });

  it("tracks revision from sessions-updated and skips zero-change reconnect resync", () => {
    const onUpdate = vi.fn();
    const onReconnect = vi.fn();
    const onConnected = vi.fn();
    const unsubscribe = subscribeSessionUpdates(
      onUpdate,
      undefined,
      onReconnect,
      undefined,
      onConnected,
    );

    const source = latest();
    source.open();
    source.emit("connected", { timestamp: Date.now(), revision: 7 });
    source.emit("sessions-updated", {
      type: "sessions-updated",
      revision: 8,
      changedAgents: ["codex"],
      newSessionRefs: [],
      totalSessions: 1,
      timestamp: Date.now(),
      changedSessionHeads: [],
      removedSessionRefs: [],
    });
    expect(onUpdate).toHaveBeenCalledTimes(1);

    // Reconnect after applying revision 8 with no further server changes skips resync.
    source.interrupt();
    source.open();
    source.emit("connected", { timestamp: Date.now(), revision: 8 });
    expect(onReconnect).not.toHaveBeenCalled();

    // Server-initiated resync frame triggers resync without closing the stream.
    source.emit("connected", { timestamp: Date.now(), revision: 12, resync: true });
    expect(onReconnect).toHaveBeenCalledTimes(1);
    expect(source.closed).toBe(false);

    // Subsequent zero-change reconnect at revision 12 skips resync again.
    source.interrupt();
    source.open();
    source.emit("connected", { timestamp: Date.now(), revision: 12 });
    expect(onReconnect).toHaveBeenCalledTimes(1);

    unsubscribe();
  });
});
