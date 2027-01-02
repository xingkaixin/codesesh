import { QueryClient, QueryObserver } from "./solid-query";
import { afterEach, describe, expect, it } from "vitest";
import { queryKeys } from "./query-keys";
import { installSessionDetailCachePolicy, pruneSessionDetailCache } from "./session-detail-cache";

let unsubscribe: (() => void) | null = null;
let client: QueryClient | null = null;

afterEach(() => {
  unsubscribe?.();
  unsubscribe = null;
  client?.clear();
  client = null;
});

function makeClient() {
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  unsubscribe = installSessionDetailCachePolicy(client);
  return client;
}

/** Stand-in for a full transcript; only its identity matters here. */
function transcript(id: string) {
  return {
    reference: { agentName: "codex", sessionId: id },
    messages: [{ id: `${id}-m1`, parts: [] }],
  };
}

async function openDetail(active: QueryClient, sessionId: string) {
  await active.fetchQuery({
    queryKey: queryKeys.sessionDetail("codex", sessionId),
    queryFn: async () => transcript(sessionId),
  });
}

function cachedDetailIds(active: QueryClient): string[] {
  return active
    .getQueryCache()
    .getAll()
    .filter((query) => query.queryKey[0] === queryKeys.sessionDetails[0])
    .map((query) => String(query.queryKey[2]));
}

describe("CS-147: session detail cache is bounded", () => {
  it("never evicts a detail something is still watching", async () => {
    const active = makeClient();
    await openDetail(active, "watched");
    const observed = active
      .getQueryCache()
      .find({ queryKey: queryKeys.sessionDetail("codex", "watched") })!;
    const observer = new QueryObserver(active, { queryKey: observed.queryKey });
    // Simulate a mounted component holding this query.
    observed.addObserver(observer);

    for (let index = 0; index < 5; index += 1) {
      await openDetail(active, `other-${index}`);
    }
    pruneSessionDetailCache(active);

    expect(cachedDetailIds(active)).toContain("watched");
    observed.removeObserver(observer);
  });

  it("keeps a newly created detail during observer handoff", async () => {
    const active = makeClient();
    await openDetail(active, "previous-1");
    await openDetail(active, "previous-2");

    const previous = active
      .getQueryCache()
      .find({ queryKey: queryKeys.sessionDetail("codex", "previous-2") })!;
    const observer = new QueryObserver(active, { queryKey: previous.queryKey });
    previous.addObserver(observer);

    const pendingKey = queryKeys.sessionDetail("codex", "pending");
    const pending = active.getQueryCache().build(active, {
      queryKey: pendingKey,
      queryFn: async () => transcript("pending"),
    });

    previous.removeObserver(observer);

    expect(active.getQueryCache().find({ queryKey: pendingKey })).toBe(pending);
  });

  it("evicts inactive sessions exceeding the estimated byte budget even under the count limit", async () => {
    const active = makeClient();
    const hugePayload = "x".repeat(30 * 1024 * 1024); // ~60 MiB UTF-16 > 48 MiB budget

    await active.fetchQuery({
      queryKey: queryKeys.sessionDetail("codex", "huge-1"),
      queryFn: async () => ({
        reference: { agentName: "codex", sessionId: "huge-1" },
        messages: [{ id: "m1", parts: [{ type: "text", text: hugePayload }] }],
      }),
    });
    await active.fetchQuery({
      queryKey: queryKeys.sessionDetail("codex", "huge-2"),
      queryFn: async () => ({
        reference: { agentName: "codex", sessionId: "huge-2" },
        messages: [{ id: "m1", parts: [{ type: "text", text: hugePayload }] }],
      }),
    });
    pruneSessionDetailCache(active);

    expect(cachedDetailIds(active)).toEqual([]);

    // Small inactive details still keep up to RETAINED_INACTIVE_SESSION_DETAILS (2).
    await openDetail(active, "small-1");
    await openDetail(active, "small-2");
    await openDetail(active, "small-3");
    pruneSessionDetailCache(active);
    expect(cachedDetailIds(active)).toEqual(["small-2", "small-3"]);
  });
});
