import { cleanup, renderHook, waitFor } from "@solidjs/testing-library";
import { createSignal, flush } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AppConfig, DashboardData } from "@codesesh/contract";
import * as api from "../lib/api";
import { createQueryWrapper } from "../test/query-wrapper";
import { useDashboard } from "./useDashboard";

// oxlint-disable-next-line anti-slop/no-module-mocking -- Control API response ordering and failures while testing client state transitions.
vi.mock("../lib/api", () => ({ fetchDashboard: vi.fn() }));

const window = { from: 1, to: 2 } as AppConfig["window"];
// oxlint-disable-next-line anti-slop/no-chained-type-assertions -- SAFETY: Only response identity and the session count are observed in these query lifecycle tests.
const data = { totals: { sessions: 3 }, perAgent: [] } as unknown as DashboardData;

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("useDashboard", () => {
  it("ignores an earlier response after the dashboard scope changes", async () => {
    let resolveFirst!: (value: DashboardData) => void;
    const first = new Promise<DashboardData>((resolve) => {
      resolveFirst = resolve;
    });
    // oxlint-disable-next-line anti-slop/no-chained-type-assertions -- SAFETY: Only response identity and the session count are observed in these query lifecycle tests.
    const latest = { totals: { sessions: 9 }, perAgent: [] } as unknown as DashboardData;
    vi.mocked(api.fetchDashboard).mockReturnValueOnce(first).mockResolvedValueOnce(latest);
    const { Wrapper } = createQueryWrapper();
    const [projectKey, setProjectKey] = createSignal("first");
    const { result } = renderHook(
      () =>
        useDashboard(
          () => window,
          () => ({ project: { kind: "path", key: projectKey() } }),
        ),
      { wrapper: Wrapper },
    );

    setProjectKey("second");
    flush();
    await waitFor(() => expect(result.dashboard).toBe(latest));
    resolveFirst(data);
    await first;
    flush();

    expect(result.dashboard).toBe(latest);
    expect(result.loading).toBe(false);
  });
});
