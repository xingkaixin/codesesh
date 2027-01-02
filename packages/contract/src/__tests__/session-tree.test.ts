import { describe, expect, it } from "vitest";
import type { CostSource, SessionHead } from "../session.js";
import {
  applySessionWindowChanges,
  buildSessionTree,
  createSessionProjectionContext,
  filterSessionTreeByActivityWindow,
  groupSessionsByCalendarDay,
} from "../session-tree.js";
import { sortSessionsByActivity } from "../session-index.js";

interface SessionOverrides {
  parent?: string;
  cost?: number;
  costSource?: CostSource;
  messages?: number;
  input?: number;
  output?: number;
  cacheRead?: number;
  cacheCreate?: number;
}

function makeSession(id: string, time: number, overrides: SessionOverrides = {}): SessionHead {
  return {
    reference: { agentName: "codex", sessionId: id },
    title: id,
    directory: "/repo",
    time_created: time,
    stats: {
      message_count: overrides.messages ?? 1,
      total_input_tokens: overrides.input ?? 0,
      total_output_tokens: overrides.output ?? 0,
      total_cache_read_tokens: overrides.cacheRead,
      total_cache_create_tokens: overrides.cacheCreate,
      total_cost: overrides.cost ?? 0,
      cost_source: overrides.costSource,
    },
    parent_reference: overrides.parent
      ? { agentName: "codex", sessionId: overrides.parent }
      : undefined,
  };
}

function ids(nodes: { session: SessionHead }[]): string[] {
  return nodes.map((node) => node.session.reference.sessionId);
}

function referenced(session: SessionHead) {
  return {
    reference: { agentName: "codex", sessionId: session.reference.sessionId },
    session,
  };
}

describe("buildSessionTree", () => {
  it.each([
    {
      name: "root tree",
      sessions: [makeSession("root", 1), makeSession("child", 2, { parent: "root" })],
    },
    {
      name: "missing parent",
      sessions: [
        makeSession("orphan", 1, { parent: "missing" }),
        makeSession("below", 2, { parent: "orphan" }),
      ],
    },
    {
      name: "self-cycle",
      sessions: [makeSession("self", 1, { parent: "self" })],
    },
    {
      name: "two-node cycle",
      sessions: [makeSession("a", 1, { parent: "b" }), makeSession("b", 2, { parent: "a" })],
    },
    {
      name: "cycle with an outgoing child",
      sessions: [
        makeSession("a", 1, { parent: "b" }),
        makeSession("b", 2, { parent: "a" }),
        makeSession("below", 3, { parent: "a" }),
      ],
    },
  ])("keeps every session exactly once for a $name", ({ sessions }) => {
    const tree = buildSessionTree(sessions);
    const pending = [...tree.entries];
    const visible: string[] = [];

    while (pending.length > 0) {
      const node = pending.pop()!;
      visible.push(node.session.reference.sessionId);
      pending.push(...node.children);
    }

    expect([...visible].sort()).toEqual(
      sessions.map((session) => session.reference.sessionId).sort(),
    );
    expect(new Set(visible).size).toBe(sessions.length);
  });

  it("splits a mixed array into roots, children and orphans", () => {
    const sessions = [
      makeSession("child", 2, { parent: "root" }),
      makeSession("orphan", 3, { parent: "missing" }),
      makeSession("root", 1),
    ];

    const tree = buildSessionTree(sessions);

    expect(ids(tree.roots)).toEqual(["root"]);
    expect(ids(tree.orphans)).toEqual(["orphan"]);
    expect(ids(tree.entries)).toEqual(["orphan", "root"]);
    expect(ids(tree.byRouteKey.get("codex/root")!.children)).toEqual(["child"]);
  });

  it("deduplicates repeated route keys before building the hierarchy", () => {
    const tree = buildSessionTree([
      makeSession("root", 1, { messages: 1, cost: 1 }),
      makeSession("root", 2, { messages: 10, cost: 10 }),
      makeSession("child", 3, { parent: "root", messages: 2, cost: 2 }),
    ]);

    expect(ids(tree.entries)).toEqual(["root"]);
    expect(tree.byRouteKey.size).toBe(2);
    expect(tree.entries[0]?.inclusiveStats).toMatchObject({ messageCount: 3, cost: 3 });
  });

  it("rolls stats up a three-level tree and degrades the cost source", () => {
    const tree = buildSessionTree([
      makeSession("root", 1, {
        messages: 2,
        input: 10,
        output: 5,
        cost: 1,
        costSource: "recorded",
      }),
      makeSession("child", 2, {
        parent: "root",
        messages: 3,
        input: 20,
        output: 7,
        cacheRead: 4,
        cost: 2,
        costSource: "recorded",
      }),
      makeSession("grandchild", 3, {
        parent: "child",
        messages: 4,
        input: 30,
        output: 9,
        cacheCreate: 6,
        cost: 3,
        costSource: "estimated",
      }),
    ]);

    expect(tree.roots[0]!.inclusiveStats).toEqual({
      messageCount: 9,
      inputTokens: 60,
      outputTokens: 21,
      cacheReadTokens: 4,
      cacheCreateTokens: 6,
      totalTokens: 81,
      cost: 6,
      costSource: "estimated",
    });
    expect(tree.roots[0]!.children[0]!.inclusiveStats.costSource).toBe("estimated");
  });
});

describe("groupSessionsByCalendarDay", () => {
  const day = (hours: number) => new Date(2024, 4, 7, hours).getTime();
  const nextDay = (hours: number) => new Date(2024, 4, 8, hours).getTime();

  it("buckets same-day nodes newest first and reports the sub-session count", () => {
    const tree = buildSessionTree([
      makeSession("morning", day(9)),
      makeSession("evening", day(20)),
      makeSession("sub", day(21), { parent: "evening" }),
      makeSession("tomorrow", nextDay(8)),
    ]);

    const groups = groupSessionsByCalendarDay(tree.entries);

    expect(groups.map((group) => group.dayKey)).toEqual(["2024-05-08", "2024-05-07"]);
    expect(groups[1]).toMatchObject({
      dayStart: new Date(2024, 4, 7).getTime(),
      mainCount: 2,
      subCount: 1,
    });
    expect(ids(groups[1]!.nodes)).toEqual(["evening", "morning"]);
  });
});

describe("session tree window filtering", () => {
  it("filters roots by activity and includes descendants regardless of their activity", () => {
    const sessions = [
      makeSession("parent", 100),
      makeSession("child-old", 1, { parent: "parent" }),
      makeSession("child-new", 999, { parent: "parent" }),
      makeSession("other", 1),
    ];

    expect(
      filterSessionTreeByActivityWindow(sessions, 90, 110).map(
        (session) => session.reference.sessionId,
      ),
    ).toEqual(["parent", "child-old", "child-new"]);
  });

  it("keeps an orphan whose own activity is in the window", () => {
    const sessions = [
      makeSession("orphan", 100, { parent: "missing" }),
      makeSession("stale-orphan", 1, { parent: "missing" }),
    ];

    expect(
      filterSessionTreeByActivityWindow(sessions, 90, 110).map(
        (session) => session.reference.sessionId,
      ),
    ).toEqual(["orphan"]);
  });

  it.each([
    {
      name: "window-external backfill",
      previous: [makeSession("recent", 100)],
      next: [makeSession("recent", 100), makeSession("historical", 1)],
      changedIds: ["historical"],
      removedIds: [],
    },
    {
      name: "root entering the window",
      previous: [makeSession("root", 1), makeSession("child", 1, { parent: "root" })],
      next: [makeSession("root", 100), makeSession("child", 1, { parent: "root" })],
      changedIds: ["root"],
      removedIds: [],
    },
    {
      name: "root leaving the window",
      previous: [makeSession("root", 100), makeSession("child", 1, { parent: "root" })],
      next: [makeSession("root", 1), makeSession("child", 1, { parent: "root" })],
      changedIds: ["root"],
      removedIds: [],
    },
    {
      name: "parent removal revealing a recent orphan",
      previous: [makeSession("root", 1), makeSession("child", 100, { parent: "root" })],
      next: [makeSession("child", 100, { parent: "root" })],
      changedIds: [],
      removedIds: ["root"],
    },
    {
      name: "root moving below a hidden parent",
      previous: [makeSession("root", 100), makeSession("hidden", 1)],
      next: [makeSession("root", 100, { parent: "hidden" }), makeSession("hidden", 1)],
      changedIds: ["root"],
      removedIds: [],
    },
    {
      name: "cycle member leaving the window",
      previous: [makeSession("a", 1, { parent: "b" }), makeSession("b", 100, { parent: "a" })],
      next: [makeSession("a", 1, { parent: "b" }), makeSession("b", 1, { parent: "a" })],
      changedIds: ["b"],
      removedIds: [],
    },
  ])("matches a full reload after $name", ({ previous, next, changedIds, removedIds }) => {
    const sortedPrevious = sortSessionsByActivity(previous);
    const sortedNext = sortSessionsByActivity(next);
    const previousProjection = filterSessionTreeByActivityWindow(sortedPrevious, 90, 110);
    const changedSessionHeads = changedIds.map((id) =>
      referenced(sortedNext.find((session) => session.reference.sessionId === id)!),
    );
    const removedSessionRefs = removedIds.map((sessionId) => ({
      agentName: "codex",
      sessionId,
    }));
    const projectionContext = createSessionProjectionContext(
      sortedPrevious,
      sortedNext,
      changedSessionHeads,
      removedSessionRefs,
    );

    const incremental = applySessionWindowChanges(previousProjection, {
      changedSessionHeads,
      projectionRelatedSessionHeads: projectionContext.relatedSessionHeads,
      projectionSessionOrder: projectionContext.sessionOrder,
      removedSessionRefs,
      from: 90,
      to: 110,
    });
    const reloaded = filterSessionTreeByActivityWindow(sortedNext, 90, 110);

    expect(incremental.sessions).toEqual(reloaded);
  });

  it("stays equivalent to a full reload across a backfill and hierarchy transition sequence", () => {
    const recentRoot = makeSession("recent-root", 100);
    const recentChild = makeSession("recent-child", 1, { parent: "recent-root" });
    const hiddenRoot = makeSession("hidden-root", 1);
    const hiddenChild = makeSession("hidden-child", 100, { parent: "hidden-root" });
    const historical = makeSession("historical", 1);
    const initial = sortSessionsByActivity([recentRoot, recentChild, hiddenRoot, hiddenChild]);
    const afterBackfill = sortSessionsByActivity([...initial, historical]);
    const afterRecentRootLeaves = sortSessionsByActivity([
      makeSession("recent-root", 1),
      recentChild,
      hiddenRoot,
      hiddenChild,
      historical,
    ]);
    const afterHiddenRootEnters = sortSessionsByActivity([
      makeSession("recent-root", 1),
      recentChild,
      makeSession("hidden-root", 100),
      hiddenChild,
      historical,
    ]);
    const afterHiddenRootRemoval = afterHiddenRootEnters.filter(
      (session) => session.reference.sessionId !== "hidden-root",
    );
    const transitions = [
      { next: afterBackfill, changedIds: ["historical"], removedIds: [] },
      { next: afterRecentRootLeaves, changedIds: ["recent-root"], removedIds: [] },
      { next: afterHiddenRootEnters, changedIds: ["hidden-root"], removedIds: [] },
      { next: afterHiddenRootRemoval, changedIds: [], removedIds: ["hidden-root"] },
    ];
    let globalSessions = initial;
    let projectedSessions = filterSessionTreeByActivityWindow(initial, 90, 110);

    for (const transition of transitions) {
      const changedSessionHeads = transition.changedIds.map((id) =>
        referenced(transition.next.find((session) => session.reference.sessionId === id)!),
      );
      const removedSessionRefs = transition.removedIds.map((sessionId) => ({
        agentName: "codex",
        sessionId,
      }));
      const projectionContext = createSessionProjectionContext(
        globalSessions,
        transition.next,
        changedSessionHeads,
        removedSessionRefs,
      );

      projectedSessions = applySessionWindowChanges(projectedSessions, {
        changedSessionHeads,
        projectionRelatedSessionHeads: projectionContext.relatedSessionHeads,
        projectionSessionOrder: projectionContext.sessionOrder,
        removedSessionRefs,
        from: 90,
        to: 110,
      }).sessions;
      globalSessions = transition.next;

      expect(projectedSessions).toEqual(filterSessionTreeByActivityWindow(globalSessions, 90, 110));
    }
  });

  it("matches full rebuild across randomized incremental SSE transitions on >64 sessions", () => {
    let seed = 0x5eed1234;
    const rand = () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed / 0x100000000;
    };
    const randInt = (max: number) => Math.floor(rand() * max);

    const FROM = 1000;
    const TO = 2000;
    let nextId = 0;
    let globalMap = new Map<string, SessionHead>();

    const makeId = () => `s-${nextId++}`;
    for (let i = 0; i < 140; i += 1) {
      const id = makeId();
      const time = rand() < 0.75 ? FROM + randInt(1000) : randInt(FROM);
      const parent = i > 0 && rand() < 0.25 ? `s-${randInt(i)}` : undefined;
      globalMap.set(id, makeSession(id, time, { parent }));
    }

    let globalSessions = sortSessionsByActivity([...globalMap.values()]);
    let projectedSessions = filterSessionTreeByActivityWindow(globalSessions, FROM, TO);

    for (let step = 0; step < 80; step += 1) {
      const changedIds: string[] = [];
      const removedIds: string[] = [];
      const nextMap = new Map(globalMap);
      const existingIds = [...nextMap.keys()];

      // 1-3 updates (timestamp change, timestamp tie, reparent, enter/leave window)
      const updateCount = 1 + randInt(3);
      for (let u = 0; u < updateCount && existingIds.length > 0; u += 1) {
        const id = existingIds[randInt(existingIds.length)]!;
        const current = nextMap.get(id)!;
        const mode = randInt(5);
        let time = current.time_created;
        let parent = current.parent_reference?.sessionId;
        if (mode === 0) time = FROM + randInt(1000);
        else if (mode === 1) time = randInt(FROM);
        else if (mode === 2) parent = existingIds[randInt(existingIds.length)];
        else if (mode === 3) parent = undefined;
        // mode === 4 keeps exact same timestamp (in-place / tie test)
        nextMap.set(
          id,
          makeSession(id, time, { parent, messages: current.stats.message_count + 1 }),
        );
        if (!changedIds.includes(id)) changedIds.push(id);
      }

      // 0-2 additions (some in-window, some historical backfill)
      const addCount = randInt(3);
      for (let a = 0; a < addCount; a += 1) {
        const id = makeId();
        const time = rand() < 0.5 ? FROM + randInt(1000) : randInt(FROM);
        const parent =
          existingIds.length > 0 && rand() < 0.3
            ? existingIds[randInt(existingIds.length)]
            : undefined;
        nextMap.set(id, makeSession(id, time, { parent }));
        changedIds.push(id);
      }

      // 0-2 removals
      const removeCount = randInt(2);
      for (let r = 0; r < removeCount && existingIds.length > 80; r += 1) {
        const id = existingIds[randInt(existingIds.length)]!;
        if (changedIds.includes(id) || removedIds.includes(id)) continue;
        nextMap.delete(id);
        removedIds.push(id);
      }

      const nextGlobal = sortSessionsByActivity([...nextMap.values()]);
      const changedSessionHeads = changedIds
        .filter((id) => nextMap.has(id))
        .map((id) => referenced(nextMap.get(id)!));
      const removedSessionRefs = removedIds.map((sessionId) => ({
        agentName: "codex",
        sessionId,
      }));
      const projectionContext = createSessionProjectionContext(
        globalSessions,
        nextGlobal,
        changedSessionHeads,
        removedSessionRefs,
      );

      const prevKeys = new Set(projectedSessions.map((s) => s.reference.sessionId));
      const result = applySessionWindowChanges(projectedSessions, {
        changedSessionHeads,
        projectionRelatedSessionHeads: projectionContext.relatedSessionHeads,
        projectionSessionOrder: projectionContext.sessionOrder,
        removedSessionRefs,
        from: FROM,
        to: TO,
      });

      const expected = filterSessionTreeByActivityWindow(nextGlobal, FROM, TO);
      const expectedKeys = new Set(expected.map((s) => s.reference.sessionId));
      let expectedAdded = 0;
      let expectedRemoved = 0;
      for (const k of expectedKeys) if (!prevKeys.has(k)) expectedAdded += 1;
      for (const k of prevKeys) if (!expectedKeys.has(k)) expectedRemoved += 1;

      expect(result.sessions).toEqual(expected);
      expect(result.visibleAddedSessions).toBe(expectedAdded);
      expect(result.visibleRemovedSessions).toBe(expectedRemoved);

      projectedSessions = result.sessions;
      globalSessions = nextGlobal;
      globalMap = nextMap;
    }
  });
});
