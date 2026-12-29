import { cleanup, renderHook, waitFor } from "@solidjs/testing-library";
import { createSignal, flush } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ApiProjectGroup, ApiProjectPage } from "@codesesh/contract";
import { fetchProjects } from "../lib/api";
import { queryKeys } from "../lib/query-keys";
import { useQuery } from "../lib/solid-query";
import { createQueryWrapper } from "../test/query-wrapper";
import { useProjectLookup, useProjectPagination } from "./useProjects";

const project = {
  identityKind: "path",
  identityKey: "/workspace/selected",
  displayName: "selected",
  sources: ["codex"],
  sessionCount: 1,
  lastActivity: 1,
  messages: 1,
  tokens: 1,
  cost: 0,
  agentStats: [],
} satisfies ApiProjectGroup;

const firstPage: ApiProjectPage = {
  projects: [project],
  summary: { projects: 101, sessions: 101, tokens: 101, cost: 0, latestActivity: 1 },
  nextCursor: "old-cursor",
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json" },
  });
}

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

describe("useProjectLookup", () => {
  it("loads an exact project that is outside the catalog page", async () => {
    const fetchMock = vi.fn().mockResolvedValue(
      new Response(
        JSON.stringify({
          projects: [project],
          summary: {
            projects: 1,
            sessions: 1,
            tokens: 1,
            cost: 0,
            latestActivity: 1,
          },
        }),
        { headers: { "content-type": "application/json" } },
      ),
    );
    vi.stubGlobal("fetch", fetchMock);
    const { Wrapper } = createQueryWrapper();

    const { result } = renderHook(
      () =>
        useProjectLookup(
          () => ({ from: 1, to: 2 }),
          () => ({ kind: "path", key: project.identityKey }),
          () => [],
        ),
      { wrapper: Wrapper },
    );

    await waitFor(() => expect(result.project).toEqual(project));
    const requestUrl = String(fetchMock.mock.calls[0]?.[0]);
    expect(requestUrl).toContain("limit=1");
    expect(requestUrl).toContain("projectKind=path");
    expect(requestUrl).toContain("projectKey=%2Fworkspace%2Fselected");
  });
});

describe("useProjectPagination", () => {
  it.each([true, false])(
    "recovers a stale live page with an active first page: %s",
    async (firstPageActive) => {
      const window = { from: 1, to: 2 };
      const secondPage = {
        ...firstPage,
        projects: [{ ...project, identityKey: "/workspace/second", displayName: "second" }],
        nextCursor: undefined,
      };
      let snapshotChanged = false;
      const requestCursors: Array<string | null> = [];
      vi.stubGlobal(
        "fetch",
        vi.fn((url: string) => {
          const cursor = new URL(url, "http://localhost").searchParams.get("cursor");
          requestCursors.push(cursor);
          if (cursor === "old-cursor" && snapshotChanged) {
            return Promise.resolve(jsonResponse({ error: "snapshot changed" }, 409));
          }
          return Promise.resolve(
            jsonResponse(
              cursor
                ? secondPage
                : { ...firstPage, nextCursor: snapshotChanged ? "new-cursor" : "old-cursor" },
            ),
          );
        }),
      );
      const { client, Wrapper } = createQueryWrapper();
      const { result } = renderHook(
        () => {
          useQuery(() => ({
            queryKey: queryKeys.projectPage(window),
            queryFn: ({ signal }) => fetchProjects(window, { signal }),
            initialData: firstPage,
            enabled: firstPageActive,
            staleTime: Infinity,
          }));
          return useProjectPagination(() => window);
        },
        { wrapper: Wrapper },
      );

      result.next();
      flush();
      await waitFor(() => expect(result.page?.projects).toEqual(secondPage.projects));
      expect(result.pageNumber).toBe(2);

      snapshotChanged = true;
      await client.invalidateQueries({
        queryKey: queryKeys.projectWindow(window),
        refetchType: "active",
      });
      flush();

      await waitFor(() => expect(result.page?.nextCursor).toBe("new-cursor"));
      expect(result.pageNumber).toBe(1);
      expect(result.error).toBeNull();

      result.next();
      flush();
      await waitFor(() => expect(result.pageNumber).toBe(2));
      await waitFor(() => expect(result.loading).toBe(false));
      expect(requestCursors.at(-1)).toBe("new-cursor");
      expect(result.page?.projects).toEqual(secondPage.projects);
    },
  );

  it("does not let an older window's recovery reset the current window's page", async () => {
    const firstWindow = { from: 1, to: 2 };
    const secondWindow = { from: 3, to: 4 };
    const secondWindowFirstPage = { ...firstPage, nextCursor: "second-window-cursor" };
    const secondWindowSecondPage = {
      ...firstPage,
      projects: [{ ...project, identityKey: "/second-window-page-two", displayName: "second" }],
      nextCursor: undefined,
    };
    let finishRecovery!: (response: Response) => void;
    const recoveryResponse = new Promise<Response>((resolve) => {
      finishRecovery = resolve;
    });
    let expired = false;
    let recoveryStarted = false;
    vi.stubGlobal(
      "fetch",
      vi.fn((url: string) => {
        const params = new URL(url, "http://localhost").searchParams;
        const cursor = params.get("cursor");
        if (cursor === "old-cursor") {
          return Promise.resolve(
            expired
              ? jsonResponse({ error: "snapshot changed" }, 409)
              : jsonResponse({ ...firstPage, nextCursor: undefined }),
          );
        }
        if (cursor === "second-window-cursor") {
          return Promise.resolve(jsonResponse(secondWindowSecondPage));
        }
        if (params.get("from") === new Date(firstWindow.from).toISOString()) {
          recoveryStarted = true;
          return recoveryResponse;
        }
        return Promise.resolve(jsonResponse(secondWindowFirstPage));
      }),
    );
    const { client, Wrapper } = createQueryWrapper();
    const [windowRange, setWindowRange] = createSignal(firstWindow);
    const { result } = renderHook(
      () => {
        useQuery(() => ({
          queryKey: queryKeys.projectPage(firstWindow),
          queryFn: ({ signal }) => fetchProjects(firstWindow, { signal }),
          initialData: firstPage,
          staleTime: Infinity,
        }));
        return useProjectPagination(windowRange);
      },
      { wrapper: Wrapper },
    );

    result.next();
    flush();
    await waitFor(() => expect(result.loading).toBe(false));
    expect(result.pageNumber).toBe(2);
    expired = true;
    await client.invalidateQueries({
      queryKey: queryKeys.projectPage(firstWindow, "old-cursor"),
      exact: true,
    });
    flush();
    await waitFor(() => expect(recoveryStarted).toBe(true));

    setWindowRange(secondWindow);
    flush();
    await waitFor(() => expect(result.page).toEqual(secondWindowFirstPage));
    result.next();
    flush();
    await waitFor(() => expect(result.page?.projects).toEqual(secondWindowSecondPage.projects));
    expect(result.pageNumber).toBe(2);

    finishRecovery(jsonResponse({ ...firstPage, nextCursor: "fresh-cursor" }));
    await waitFor(() =>
      expect(
        client.getQueryData<ApiProjectPage>(queryKeys.projectPage(firstWindow))?.nextCursor,
      ).toBe("fresh-cursor"),
    );
    flush();
    expect(result.pageNumber).toBe(2);
    expect(result.page?.projects).toEqual(secondWindowSecondPage.projects);
  });
});
