import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, renderHook, waitFor } from "@solidjs/testing-library";
import { createSignal, flush } from "solid-js";
import type { SessionDetail } from "@codesesh/contract";
import type { ViewState } from "../lib/view-state";
import * as api from "../lib/api";
import { queryKeys } from "../lib/query-keys";
import { createQueryWrapper } from "../test/query-wrapper";
import { useSessionDetail } from "./useSessionDetail";

// oxlint-disable-next-line anti-slop/no-module-mocking -- Control API response ordering and failures while testing client state transitions.
vi.mock("../lib/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/api")>()),
  fetchSessionData: vi.fn(),
  logClientEvent: vi.fn(),
}));

const sessionView: ViewState = {
  mode: "session",
  activeAgentKey: "claudecode",
  activeSessionId: "claudecode/abc",
};

function makeSessionDetail(
  agentName: string,
  sessionId: string,
  overrides: Partial<SessionDetail> = {},
): SessionDetail {
  return {
    reference: { agentName, sessionId },
    title: sessionId,
    directory: "/workspace",
    time_created: 0,
    stats: { message_count: 0, total_input_tokens: 0, total_output_tokens: 0, total_cost: 0 },
    messages: [],
    ...overrides,
  };
}

const sample = makeSessionDetail("claudecode", "abc");

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, reject, resolve };
}

type SessionDetailResult = ReturnType<typeof useSessionDetail>;

function sessionOf({ phase }: SessionDetailResult) {
  return phase.kind === "ready" ? phase.session : null;
}

function pagingOf({ phase }: SessionDetailResult) {
  return phase.kind === "ready" ? phase.messagePaging : undefined;
}

function renderSessionDetail(view: ViewState = sessionView) {
  const { client, Wrapper } = createQueryWrapper();
  const [currentView, setCurrentView] = createSignal(view);
  const setView = (next: ViewState) => {
    setCurrentView(next);
    flush();
  };
  return {
    client,
    setView,
    ...renderHook(() => useSessionDetail(currentView), {
      wrapper: Wrapper,
    }),
  };
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

describe("useSessionDetail", () => {
  it("classifies a confirmed 404 as a missing session", async () => {
    vi.mocked(api.fetchSessionData).mockRejectedValue(new api.ApiRequestError("not found", 404));
    const { result } = renderSessionDetail();

    await waitFor(() => expect(result.phase).toEqual({ kind: "missing" }));
  });

  it.each([500, 503])("recovers from a %i detail response with a local retry", async (status) => {
    vi.mocked(api.fetchSessionData)
      .mockRejectedValueOnce(new api.ApiRequestError("server unavailable", status))
      .mockResolvedValueOnce(sample);
    const { result } = renderSessionDetail();

    await waitFor(() =>
      expect(result.phase).toEqual({
        kind: "load-failed",
        message: "server unavailable",
      }),
    );
    await result.refresh();
    flush();

    await waitFor(() => expect(result.phase).toEqual({ kind: "ready", session: sample }));
  });

  it("keeps a loaded session on screen when a background refresh fails", async () => {
    vi.mocked(api.fetchSessionData)
      .mockResolvedValueOnce(sample)
      .mockRejectedValueOnce(new api.ApiRequestError("server unavailable", 503));
    const { client, result } = renderSessionDetail();
    await waitFor(() => expect(sessionOf(result)).toEqual(sample));

    await client.invalidateQueries({
      queryKey: queryKeys.sessionDetail("claudecode", "claudecode/abc"),
    });
    flush();

    expect(api.fetchSessionData).toHaveBeenCalledTimes(2);
    expect(result.phase).toEqual({ kind: "ready", session: sample });
  });

  it("keeps paging state out of a background refresh of a partial session", async () => {
    const partial = {
      ...sample,
      messages: [{ id: "m1", role: "user" as const, time_created: 0, parts: [] }],
      message_cursor: "first",
      message_total: 2,
    };
    const refreshRequest = deferred<SessionDetail>();
    vi.mocked(api.fetchSessionData)
      .mockResolvedValueOnce(partial)
      .mockReturnValueOnce(refreshRequest.promise);
    const { client, result } = renderSessionDetail();
    await waitFor(() => expect(sessionOf(result)).toEqual(partial));

    const refresh = client.invalidateQueries({
      queryKey: queryKeys.sessionDetail("claudecode", "claudecode/abc"),
    });
    flush();
    await waitFor(() => expect(api.fetchSessionData).toHaveBeenCalledTimes(2));
    expect(pagingOf(result)).toMatchObject({ loading: false, failed: false });

    refreshRequest.reject(new Error("refresh unavailable"));
    await refresh;
    flush();
    expect(sessionOf(result)).toEqual(partial);
    expect(pagingOf(result)).toMatchObject({ loading: false, failed: false });
  });

  it("requests and merges only messages appended by a live update", async () => {
    const firstMessage = { id: "m1", role: "user" as const, time_created: 0, parts: [] };
    const nextMessage = { id: "m2", role: "user" as const, time_created: 0, parts: [] };
    const initial = makeSessionDetail("claudecode", "abc", {
      messages: [firstMessage],
      message_cursor: "cursor-1",
      message_update: "reset",
    });
    const appended = makeSessionDetail("claudecode", "abc", {
      messages: [nextMessage],
      message_cursor: "cursor-2",
      message_update: "append",
    });
    vi.mocked(api.fetchSessionData).mockResolvedValueOnce(initial).mockResolvedValueOnce(appended);
    const { client, result } = renderSessionDetail();
    await waitFor(() => expect(sessionOf(result)).toEqual(initial));

    await client.invalidateQueries({
      queryKey: queryKeys.sessionDetail("claudecode", "claudecode/abc"),
      exact: true,
    });
    flush();

    await waitFor(() => expect(sessionOf(result)?.messages).toEqual([firstMessage, nextMessage]));
    expect(api.fetchSessionData).toHaveBeenLastCalledWith(
      "claudecode",
      "claudecode/abc",
      expect.objectContaining({ messageCursor: "cursor-1" }),
    );
  });

  it("keeps the current route when an older request resolves last", async () => {
    const requestA = deferred<SessionDetail>();
    const requestB = deferred<SessionDetail>();
    const viewA = sessionView;
    const viewB: ViewState = {
      mode: "session",
      activeAgentKey: "codex",
      activeSessionId: "def",
    };
    const sessionA = makeSessionDetail("claudecode", "a");
    const sessionB = makeSessionDetail("codex", "b");
    vi.mocked(api.fetchSessionData).mockImplementation((_agent, sessionId) =>
      sessionId === viewA.activeSessionId ? requestA.promise : requestB.promise,
    );
    const { result, setView } = renderSessionDetail(viewA);
    await waitFor(() => expect(api.fetchSessionData).toHaveBeenCalledTimes(1));

    setView(viewB);
    await waitFor(() => expect(api.fetchSessionData).toHaveBeenCalledTimes(2));
    requestB.resolve(sessionB);
    await waitFor(() => expect(sessionOf(result)).toEqual(sessionB));
    requestA.resolve(sessionA);
    await Promise.resolve();
    flush();

    expect({
      sessionId: sessionOf(result)?.reference.sessionId,
      lifecycle: vi
        .mocked(api.logClientEvent)
        .mock.calls.map(([event, fields]) => `${event}:${fields?.request_key}`),
    }).toEqual({
      sessionId: "b",
      lifecycle: [
        "session.open.start:claudecode/claudecode/abc",
        "session.open.cancel:claudecode/claudecode/abc",
        "session.open.start:codex/def",
        "session.open.done:codex/def",
      ],
    });
  });

  it("does not let an old refresh overwrite a navigated session", async () => {
    const refreshRequest = deferred<SessionDetail>();
    const refreshedA = makeSessionDetail("claudecode", "a-refreshed");
    const sessionB = makeSessionDetail("codex", "b");
    const viewB: ViewState = {
      mode: "session",
      activeAgentKey: "codex",
      activeSessionId: "def",
    };
    vi.mocked(api.fetchSessionData)
      .mockResolvedValueOnce(sample)
      .mockReturnValueOnce(refreshRequest.promise)
      .mockResolvedValueOnce(sessionB);
    const { result, setView } = renderSessionDetail();
    await waitFor(() => expect(sessionOf(result)).toEqual(sample));

    const refreshPromise = result.refresh();
    flush();
    await waitFor(() => expect(api.fetchSessionData).toHaveBeenCalledTimes(2));
    setView(viewB);
    await waitFor(() => expect(sessionOf(result)).toEqual(sessionB));
    refreshRequest.resolve(refreshedA);
    await refreshPromise;
    flush();

    expect(result.phase).toEqual({ kind: "ready", session: sessionB });
  });
});

it("retains loaded messages on a page failure, retries the prefix and resets rewritten content", async () => {
  const firstMessage = { id: "m1", role: "user" as const, time_created: 1, parts: [] };
  const secondMessage = { ...firstMessage, id: "m2" };
  const initial = {
    ...sample,
    messages: [firstMessage],
    message_cursor: "first",
    message_update: "reset" as const,
    message_total: 2,
  };
  const rewritten = {
    ...initial,
    messages: [{ ...firstMessage, id: "new" }],
    message_cursor: "new-prefix",
  };
  vi.mocked(api.fetchSessionData)
    .mockResolvedValueOnce(initial)
    .mockRejectedValueOnce(new Error("page unavailable"))
    .mockResolvedValueOnce({
      ...initial,
      messages: [secondMessage],
      message_cursor: "second",
      message_update: "append",
    })
    .mockResolvedValueOnce(rewritten);
  const { result } = renderSessionDetail();
  await waitFor(() => expect(sessionOf(result)).toEqual(initial));
  expect(api.fetchSessionData).toHaveBeenCalledTimes(1);
  expect(api.fetchSessionData).toHaveBeenLastCalledWith(
    "claudecode",
    "claudecode/abc",
    expect.objectContaining({ messageLimit: 200 }),
  );
  pagingOf(result)?.loadMore();
  flush();
  await waitFor(() => expect(pagingOf(result)?.failed).toBe(true));
  expect(sessionOf(result)).toEqual(initial);
  pagingOf(result)?.loadMore();
  flush();
  await waitFor(() => expect(sessionOf(result)?.messages).toEqual([firstMessage, secondMessage]));
  expect(pagingOf(result)).toBeUndefined();
  expect(api.fetchSessionData).toHaveBeenLastCalledWith(
    "claudecode",
    "claudecode/abc",
    expect.objectContaining({ messageCursor: "first", messageLimit: 200 }),
  );
  await result.refresh();
  flush();
  await waitFor(() => expect(sessionOf(result)).toEqual(rewritten));
  expect(pagingOf(result)?.failed).toBe(false);
});
