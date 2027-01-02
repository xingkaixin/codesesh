/**
 * Parent/child structure over a session snapshot: mount classification,
 * inclusive stat rollups and calendar-day grouping. Everything here is a pure
 * derivation of `parent_reference` — the wire format carries no tree.
 */
import type { CostSource, ReferencedSessionHead, SessionHead } from "./session.js";
import { startOfCalendarDay, toCalendarDayKey } from "./calendar-day.js";
import {
  applySessionChanges,
  compareSessionActivityDesc,
  type SessionHeadChange,
  type SessionHeadRemoval,
} from "./session-index.js";
import { getSessionReferenceKey, type SessionReference } from "./session-reference.js";

/**
 * Where a session sits relative to its parent, with orphans distinguished
 * from mounted children.
 */
export type SessionMountState = "root" | "mounted-child" | "orphan";

export interface InclusiveSessionStats {
  messageCount: number;
  /** Raw `total_input_tokens`; cache reads/creates are part of it. */
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheCreateTokens: number;
  totalTokens: number;
  cost: number;
  /** Undefined while the subtree costs nothing; "estimated" wins over "recorded". */
  costSource?: CostSource;
}

export interface SessionTreeNode {
  session: SessionHead;
  /** Direct children only, in the input array's order. */
  children: SessionTreeNode[];
  /** Total number of descendants at every depth. */
  descendantCount: number;
  /** stats rolled up over this node and every descendant. */
  inclusiveStats: InclusiveSessionStats;
}

export interface SessionTree {
  /** Sessions with no parent_reference, in input order. */
  roots: SessionTreeNode[];
  /** Sessions whose parent is not present in the input (未挂载), in input order. */
  orphans: SessionTreeNode[];
  /** roots ∪ orphans, in input order — the set that owns the main axis. */
  entries: SessionTreeNode[];
  byRouteKey: Map<string, SessionTreeNode>;
  mountStateOf(session: SessionHead): SessionMountState;
}

export interface SessionDayGroup {
  /** "YYYY-MM-DD" local calendar day. */
  dayKey: string;
  dayStart: number;
  nodes: SessionTreeNode[];
  mainCount: number;
  subCount: number;
}

function sessionKey(session: SessionHead): string {
  return getSessionReferenceKey(session.reference);
}

function parentKey(session: SessionHead): string | null {
  return session.parent_reference ? getSessionReferenceKey(session.parent_reference) : null;
}

function activityTime(session: SessionHead): number {
  return session.time_updated ?? session.time_created;
}

function hasActivityInWindow(session: SessionHead, from?: number, to?: number): boolean {
  const activity = activityTime(session);
  return (from == null || activity >= from) && (to == null || activity <= to);
}

function ownStats(session: SessionHead): InclusiveSessionStats {
  const stats = session.stats;
  const cost = stats.total_cost ?? 0;
  return {
    messageCount: stats.message_count,
    inputTokens: stats.total_input_tokens,
    outputTokens: stats.total_output_tokens,
    cacheReadTokens: stats.total_cache_read_tokens ?? 0,
    cacheCreateTokens: stats.total_cache_create_tokens ?? 0,
    totalTokens: stats.total_tokens ?? stats.total_input_tokens + stats.total_output_tokens,
    cost,
    costSource: cost > 0 ? (stats.cost_source ?? "recorded") : undefined,
  };
}

function addStats(target: InclusiveSessionStats, source: InclusiveSessionStats): void {
  target.messageCount += source.messageCount;
  target.inputTokens += source.inputTokens;
  target.outputTokens += source.outputTokens;
  target.cacheReadTokens += source.cacheReadTokens;
  target.cacheCreateTokens += source.cacheCreateTokens;
  target.totalTokens += source.totalTokens;
  target.cost += source.cost;
  if (source.costSource === "estimated") target.costSource = "estimated";
}

/**
 * Post-order rollup of `descendantCount` and `inclusiveStats` over one entry.
 * Folds children into each node's own stats in place, which is sound because a
 * node hangs off exactly one entry and every entry is rolled up once.
 */
function rollUpSubtree(entry: SessionTreeNode): void {
  const order: SessionTreeNode[] = [];
  const pending = [entry];
  while (pending.length > 0) {
    const node = pending.pop()!;
    order.push(node);
    for (const child of node.children) pending.push(child);
  }

  for (let index = order.length - 1; index >= 0; index -= 1) {
    const node = order[index]!;
    const stats = node.inclusiveStats;
    let descendants = 0;
    for (const child of node.children) {
      descendants += 1 + child.descendantCount;
      addStats(stats, child.inclusiveStats);
    }
    if (stats.cost > 0 && stats.costSource == null) stats.costSource = "recorded";
    node.descendantCount = descendants;
  }
}

export function buildSessionTree(sessions: SessionHead[]): SessionTree {
  const byRouteKey = new Map<string, SessionTreeNode>();
  for (const session of sessions) {
    const key = sessionKey(session);
    if (byRouteKey.has(key)) continue;
    byRouteKey.set(key, {
      session,
      children: [],
      descendantCount: 0,
      inclusiveStats: ownStats(session),
    });
  }
  const nodes = [...byRouteKey.values()];

  // A session whose parent chain re-enters itself can never reach a root, so it
  // is mounted nowhere. Memoized so the walk stays linear over long chains.
  const chainTerminates = new Map<string, boolean>();
  function reachesRoot(startKey: string): boolean {
    const path: string[] = [];
    const onPath = new Set<string>();
    let key: string | null = startKey;
    let terminates = true;

    while (key != null) {
      const memo = chainTerminates.get(key);
      if (memo != null) {
        terminates = memo;
        break;
      }
      if (onPath.has(key)) {
        terminates = false;
        break;
      }
      onPath.add(key);
      path.push(key);
      const parent = parentKey(byRouteKey.get(key)!.session);
      key = parent != null && byRouteKey.has(parent) ? parent : null;
    }

    for (const visited of path) chainTerminates.set(visited, terminates);
    return terminates;
  }

  const mountStates = new Map<string, SessionMountState>();
  const roots: SessionTreeNode[] = [];
  const orphans: SessionTreeNode[] = [];
  const entries: SessionTreeNode[] = [];

  for (const node of nodes) {
    const key = sessionKey(node.session);
    const parent = parentKey(node.session);
    const state: SessionMountState =
      parent == null
        ? "root"
        : byRouteKey.has(parent) && reachesRoot(key)
          ? "mounted-child"
          : "orphan";

    mountStates.set(key, state);
    if (state === "mounted-child") {
      byRouteKey.get(parent!)!.children.push(node);
      continue;
    }
    (state === "root" ? roots : orphans).push(node);
    entries.push(node);
  }

  for (const entry of entries) rollUpSubtree(entry);

  return {
    roots,
    orphans,
    entries,
    byRouteKey,
    mountStateOf(session) {
      return mountStates.get(sessionKey(session)) ?? (session.parent_reference ? "orphan" : "root");
    },
  };
}

/**
 * Groups top-level nodes by the calendar day of their activity time,
 * newest day first, newest node first.
 */
export function groupSessionsByCalendarDay(nodes: SessionTreeNode[]): SessionDayGroup[] {
  const groups = new Map<string, SessionDayGroup>();

  for (const node of nodes) {
    const activity = activityTime(node.session);
    const dayKey = toCalendarDayKey(activity);
    let group = groups.get(dayKey);
    if (!group) {
      group = {
        dayKey,
        dayStart: startOfCalendarDay(activity),
        nodes: [],
        mainCount: 0,
        subCount: 0,
      };
      groups.set(dayKey, group);
    }
    group.nodes.push(node);
  }

  const days = [...groups.values()];
  for (const group of days) {
    group.nodes.sort((a, b) => compareSessionActivityDesc(a.session, b.session));
    group.mainCount = group.nodes.length;
    group.subCount = group.nodes.reduce((sum, node) => sum + node.descendantCount, 0);
  }
  return days.sort((a, b) => b.dayStart - a.dayStart);
}

/**
 * Filters main-axis sessions (roots and orphans) by activity and keeps every
 * mounted descendant of a match. The input order is preserved so callers keep
 * their existing sort behavior.
 */
export function filterSessionTreeByActivityWindow<T extends SessionHead>(
  sessions: T[],
  from?: number,
  to?: number,
  tree?: SessionTree,
): T[] {
  if (from == null && to == null) return sessions;

  if (tree === undefined && sessions.every((session) => hasActivityInWindow(session, from, to))) {
    return [...sessions];
  }

  const pending = filterSessionTreeEntriesByActivityWindow(
    tree ?? buildSessionTree(sessions),
    from,
    to,
  );

  const visible = new Set<string>();
  while (pending.length > 0) {
    const node = pending.pop()!;
    const key = sessionKey(node.session);
    if (visible.has(key)) continue;
    visible.add(key);
    for (const child of node.children) pending.push(child);
  }

  return sessions.filter((session) => visible.has(sessionKey(session)));
}

export function filterSessionTreeEntriesByActivityWindow(
  tree: SessionTree,
  from?: number,
  to?: number,
): SessionTreeNode[] {
  if (from == null && to == null) return tree.entries;
  return tree.entries.filter((node) => hasActivityInWindow(node.session, from, to));
}

interface SessionHierarchyGraph {
  sessionsByKey: Map<string, SessionHead>;
  parentByKey: Map<string, string>;
  childrenByKey: Map<string, string[]>;
}

function createSessionHierarchyGraph(sessions: SessionHead[]): SessionHierarchyGraph {
  const sessionsByKey = new Map<string, SessionHead>();
  for (const session of sessions) {
    const key = sessionKey(session);
    if (!sessionsByKey.has(key)) sessionsByKey.set(key, session);
  }

  const parentByKey = new Map<string, string>();
  const childrenByKey = new Map<string, string[]>();
  for (const [key, session] of sessionsByKey) {
    const parent = parentKey(session);
    if (!parent || !sessionsByKey.has(parent)) continue;
    parentByKey.set(key, parent);
    const children = childrenByKey.get(parent);
    if (children) children.push(key);
    else childrenByKey.set(parent, [key]);
  }
  return { sessionsByKey, parentByKey, childrenByKey };
}

function collectAffectedHierarchyKeys(
  graph: SessionHierarchyGraph,
  seedKeys: Iterable<string>,
  includeAncestors: boolean,
  collected: Set<string>,
): void {
  const visited = new Set<string>();
  const pending = [...seedKeys].filter((key) => graph.sessionsByKey.has(key));
  while (pending.length > 0) {
    const key = pending.pop()!;
    if (visited.has(key)) continue;
    visited.add(key);
    collected.add(key);
    for (const child of graph.childrenByKey.get(key) ?? []) pending.push(child);
  }

  if (!includeAncestors) return;
  const visitedAncestors = new Set<string>();
  for (const seed of seedKeys) {
    let key = graph.sessionsByKey.has(seed) ? seed : undefined;
    while (key && !visitedAncestors.has(key)) {
      visitedAncestors.add(key);
      collected.add(key);
      key = graph.parentByKey.get(key);
    }
  }
}

export interface SessionProjectionContext {
  relatedSessionHeads: ReferencedSessionHead[];
  sessionOrder: SessionReference[];
}

export function createSessionProjectionContext(
  previousSessions: SessionHead[],
  nextSessions: SessionHead[],
  changedSessionHeads: ReferencedSessionHead[],
  removedSessionRefs: SessionReference[],
): SessionProjectionContext {
  const changedKeys = new Set(
    changedSessionHeads.map(({ reference }) => getSessionReferenceKey(reference)),
  );
  const removedKeys = removedSessionRefs.map(getSessionReferenceKey);
  const affectedKeys = new Set<string>();
  const previousGraph = createSessionHierarchyGraph(previousSessions);
  const nextGraph = createSessionHierarchyGraph(nextSessions);
  collectAffectedHierarchyKeys(previousGraph, changedKeys, true, affectedKeys);
  collectAffectedHierarchyKeys(nextGraph, changedKeys, true, affectedKeys);
  collectAffectedHierarchyKeys(previousGraph, removedKeys, false, affectedKeys);

  const emitted = new Set<string>();
  const relatedSessionHeads = nextSessions.flatMap((session) => {
    const key = sessionKey(session);
    if (!affectedKeys.has(key) || changedKeys.has(key) || emitted.has(key)) return [];
    emitted.add(key);
    return [
      {
        reference: session.reference,
        session,
      },
    ];
  });
  const affectedActivityTimes = new Set(
    [...changedSessionHeads, ...relatedSessionHeads].map(({ session }) => activityTime(session)),
  );
  const sessionOrder = nextSessions.flatMap((session) =>
    affectedActivityTimes.has(activityTime(session)) ? [session.reference] : [],
  );
  return { relatedSessionHeads, sessionOrder };
}

export interface SessionWindowChanges {
  changedSessionHeads: SessionHeadChange[];
  projectionRelatedSessionHeads?: SessionHeadChange[];
  projectionSessionOrder?: SessionReference[];
  removedSessionRefs: SessionHeadRemoval[];
  from?: number;
  to?: number;
}

export interface SessionWindowChangeResult {
  sessions: SessionHead[];
  visibleAddedSessions: number;
  visibleRemovedSessions: number;
}

interface BaseWindowIndex {
  byKey: Map<string, SessionHead>;
  childrenByParent: Map<string, Set<string>>;
}

interface CachedWindowProjection {
  base: BaseWindowIndex;
  byKeyOverlay: Map<string, SessionHead | null>;
  childrenOverlay: Map<string, Set<string>>;
  from: number | undefined;
  to: number | undefined;
  length: number;
  first: SessionHead | undefined;
  last: SessionHead | undefined;
}

const INCREMENTAL_MIN_SESSIONS = 64;
const INCREMENTAL_MAX_BATCH = 256;
const INCREMENTAL_MAX_OVERLAY = 128;
const INCREMENTAL_MAX_TIE_BAND = 64;

const windowProjectionCache = new WeakMap<SessionHead[], CachedWindowProjection>();

function readCachedSession(proj: CachedWindowProjection, key: string): SessionHead | undefined {
  if (proj.byKeyOverlay.has(key)) {
    return proj.byKeyOverlay.get(key) ?? undefined;
  }
  return proj.base.byKey.get(key);
}

function isCacheValid(
  sessions: SessionHead[],
  proj: CachedWindowProjection | undefined,
  from: number | undefined,
  to: number | undefined,
): proj is CachedWindowProjection {
  return (
    proj !== undefined &&
    proj.from === from &&
    proj.to === to &&
    proj.length === sessions.length &&
    proj.first === sessions[0] &&
    proj.last === sessions[sessions.length - 1]
  );
}

function buildBaseWindowProjection(
  sessions: SessionHead[],
  from: number | undefined,
  to: number | undefined,
): CachedWindowProjection {
  const byKey = new Map<string, SessionHead>();
  const childrenByParent = new Map<string, Set<string>>();
  for (let i = 0; i < sessions.length; i += 1) {
    const session = sessions[i]!;
    const key = sessionKey(session);
    if (byKey.has(key)) continue;
    byKey.set(key, session);
    const parent = parentKey(session);
    if (parent !== null) {
      let children = childrenByParent.get(parent);
      if (!children) {
        children = new Set();
        childrenByParent.set(parent, children);
      }
      children.add(key);
    }
  }
  return {
    base: { byKey, childrenByParent },
    byKeyOverlay: new Map(),
    childrenOverlay: new Map(),
    from,
    to,
    length: sessions.length,
    first: sessions[0],
    last: sessions[sessions.length - 1],
  };
}

function inspectColdSessionsForCache(
  sessions: SessionHead[],
  from: number | undefined,
  to: number | undefined,
): CachedWindowProjection | null {
  const byKey = new Map<string, SessionHead>();
  const childrenByParent = new Map<string, Set<string>>();
  const checkWindow = from != null || to != null;
  let prevActivity = Infinity;

  for (let i = 0; i < sessions.length; i += 1) {
    const session = sessions[i]!;
    const activity = activityTime(session);
    if (activity > prevActivity) return null;
    prevActivity = activity;
    if (checkWindow && !hasActivityInWindow(session, from, to)) return null;

    const key = sessionKey(session);
    if (byKey.has(key)) return null;
    byKey.set(key, session);

    const parent = parentKey(session);
    if (parent !== null) {
      let children = childrenByParent.get(parent);
      if (!children) {
        children = new Set();
        childrenByParent.set(parent, children);
      }
      children.add(key);
    }
  }

  return {
    base: { byKey, childrenByParent },
    byKeyOverlay: new Map(),
    childrenOverlay: new Map(),
    from,
    to,
    length: sessions.length,
    first: sessions[0],
    last: sessions[sessions.length - 1],
  };
}

/** Finds an existing key's index in a descending-by-activity array via binary search on its old timestamp. */
function findSessionIndexInSorted(
  sessions: SessionHead[],
  targetKey: string,
  targetActivity: number,
): number {
  let lo = 0;
  let hi = sessions.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (activityTime(sessions[mid]!) > targetActivity) lo = mid + 1;
    else hi = mid;
  }
  let scanned = 0;
  for (let i = lo; i < sessions.length; i += 1) {
    const item = sessions[i]!;
    if (activityTime(item) !== targetActivity) break;
    if (sessionKey(item) === targetKey) return i;
    scanned += 1;
    if (scanned > INCREMENTAL_MAX_TIE_BAND) return -2;
  }
  return -1;
}

function applySessionWindowChangesFull(
  sessions: SessionHead[],
  changes: SessionWindowChanges,
): SessionWindowChangeResult {
  const previousKeys = new Set(sessions.map(sessionKey));
  const upserts = [
    ...(changes.projectionRelatedSessionHeads ?? []),
    ...changes.changedSessionHeads,
  ];
  const upsertsByKey = new Map(
    upserts.map((change) => [getSessionReferenceKey(change.reference), change]),
  );
  const sessionsByKey = new Map(sessions.map((session) => [sessionKey(session), session]));
  const orderedUpserts: SessionHeadChange[] = [];
  const reorderedRefs: SessionReference[] = [];
  for (const reference of changes.projectionSessionOrder ?? []) {
    const key = getSessionReferenceKey(reference);
    const change = upsertsByKey.get(key);
    const session = change?.session ?? sessionsByKey.get(key);
    if (!session) continue;
    orderedUpserts.push(change ?? { reference, session });
    reorderedRefs.push(reference);
    upsertsByKey.delete(key);
  }
  orderedUpserts.push(...upsertsByKey.values());
  const merged = applySessionChanges(sessions, orderedUpserts, [
    ...changes.removedSessionRefs,
    ...reorderedRefs,
  ]);
  const projected = filterSessionTreeByActivityWindow(merged, changes.from, changes.to);
  const nextKeys = new Set(projected.map(sessionKey));
  let visibleAddedSessions = 0;
  let visibleRemovedSessions = 0;
  for (const key of nextKeys) {
    if (!previousKeys.has(key)) visibleAddedSessions += 1;
  }
  for (const key of previousKeys) {
    if (!nextKeys.has(key)) visibleRemovedSessions += 1;
  }
  if (projected.length >= INCREMENTAL_MIN_SESSIONS) {
    windowProjectionCache.set(
      projected,
      buildBaseWindowProjection(projected, changes.from, changes.to),
    );
  }
  return { sessions: projected, visibleAddedSessions, visibleRemovedSessions };
}

export function applySessionWindowChanges(
  sessions: SessionHead[],
  changes: SessionWindowChanges,
): SessionWindowChangeResult {
  const related = changes.projectionRelatedSessionHeads ?? [];
  const orderRefs = changes.projectionSessionOrder ?? [];
  const batchSize =
    changes.changedSessionHeads.length +
    related.length +
    changes.removedSessionRefs.length +
    orderRefs.length;

  if (
    sessions.length < INCREMENTAL_MIN_SESSIONS ||
    batchSize > INCREMENTAL_MAX_BATCH ||
    batchSize * 8 >= sessions.length
  ) {
    return applySessionWindowChangesFull(sessions, changes);
  }

  const { from, to } = changes;
  let proj = windowProjectionCache.get(sessions);
  if (!isCacheValid(sessions, proj, from, to)) {
    const inspected = inspectColdSessionsForCache(sessions, from, to);
    if (!inspected) {
      return applySessionWindowChangesFull(sessions, changes);
    }
    windowProjectionCache.set(sessions, inspected);
    proj = inspected;
  }

  // Deduplicate upserts (changedSessionHeads wins over projectionRelatedSessionHeads).
  const upsertsByKey = new Map<string, SessionHeadChange>();
  for (let i = 0; i < related.length; i += 1) {
    const change = related[i]!;
    upsertsByKey.set(getSessionReferenceKey(change.reference), change);
  }
  for (let i = 0; i < changes.changedSessionHeads.length; i += 1) {
    const change = changes.changedSessionHeads[i]!;
    upsertsByKey.set(getSessionReferenceKey(change.reference), change);
  }

  // Match Map insertion semantics: deduplicate orderedUpserts keeping first order slot, last value.
  const orderedUpsertMap = new Map<string, SessionHead>();
  const reorderedKeySet = new Set<string>();
  for (let i = 0; i < orderRefs.length; i += 1) {
    const reference = orderRefs[i]!;
    const key = getSessionReferenceKey(reference);
    const change = upsertsByKey.get(key);
    const session = change?.session ?? readCachedSession(proj, key);
    if (!session) continue;
    orderedUpsertMap.set(key, session);
    reorderedKeySet.add(key);
    upsertsByKey.delete(key);
  }
  for (const [key, change] of upsertsByKey) {
    orderedUpsertMap.set(key, change.session);
  }

  const removedKeySet = new Set<string>();
  for (let i = 0; i < changes.removedSessionRefs.length; i += 1) {
    removedKeySet.add(getSessionReferenceKey(changes.removedSessionRefs[i]!));
  }

  // Build copy-on-write overlays so prevSessions' cached index stays immutable.
  const nextByKeyOverlay = new Map(proj.byKeyOverlay);
  const nextChildrenOverlay = new Map<string, Set<string>>();
  for (const [parent, children] of proj.childrenOverlay) {
    nextChildrenOverlay.set(parent, children);
  }
  const clonedChildSets = new Set<string>();

  const getNextSession = (key: string): SessionHead | undefined => {
    if (nextByKeyOverlay.has(key)) return nextByKeyOverlay.get(key) ?? undefined;
    return proj.base.byKey.get(key);
  };
  const getNextChildren = (parent: string): ReadonlySet<string> | undefined =>
    nextChildrenOverlay.get(parent) ?? proj.base.childrenByParent.get(parent);
  const ensureMutableChildren = (parent: string): Set<string> => {
    if (clonedChildSets.has(parent)) return nextChildrenOverlay.get(parent)!;
    const existing = getNextChildren(parent);
    const copy = existing ? new Set(existing) : new Set<string>();
    nextChildrenOverlay.set(parent, copy);
    clonedChildSets.add(parent);
    return copy;
  };

  const seedKeys = new Set<string>();
  const detachParent = (key: string, session: SessionHead) => {
    const parent = parentKey(session);
    if (parent === null) return;
    ensureMutableChildren(parent).delete(key);
    seedKeys.add(parent);
  };
  const attachParent = (key: string, session: SessionHead) => {
    const parent = parentKey(session);
    if (parent === null) return;
    ensureMutableChildren(parent).add(key);
    seedKeys.add(parent);
  };

  for (const key of removedKeySet) {
    const existing = getNextSession(key);
    if (existing) {
      detachParent(key, existing);
      nextByKeyOverlay.set(key, null);
    }
    seedKeys.add(key);
  }
  for (const [key, session] of orderedUpsertMap) {
    const existing = getNextSession(key);
    if (existing) detachParent(key, existing);
    nextByKeyOverlay.set(key, session);
    attachParent(key, session);
    seedKeys.add(key);
  }

  // Recompute window visibility strictly on the weakly connected components of touched keys.
  const affectedKeys = new Set<string>();
  if (from != null || to != null) {
    const queue: string[] = [];
    const enqueue = (key: string) => {
      if (affectedKeys.has(key)) return;
      affectedKeys.add(key);
      queue.push(key);
    };
    for (const seed of seedKeys) enqueue(seed);

    const maxComponent = Math.max(INCREMENTAL_MAX_BATCH, sessions.length >> 2);
    for (let head = 0; head < queue.length; head += 1) {
      const key = queue[head]!;
      const session = getNextSession(key);
      if (session) {
        const parent = parentKey(session);
        if (parent !== null && getNextSession(parent)) enqueue(parent);
      }
      const children = getNextChildren(key);
      if (children) {
        for (const childKey of children) {
          if (getNextSession(childKey)) enqueue(childKey);
        }
      }
      if (affectedKeys.size > maxComponent) {
        return applySessionWindowChangesFull(sessions, changes);
      }
    }

    const componentSessions: SessionHead[] = [];
    for (const key of affectedKeys) {
      const session = getNextSession(key);
      if (session) componentSessions.push(session);
    }
    const visibleComponentKeys = new Set<string>();
    if (componentSessions.length > 0) {
      const tree = buildSessionTree(componentSessions);
      const pending = filterSessionTreeEntriesByActivityWindow(tree, from, to);
      while (pending.length > 0) {
        const node = pending.pop()!;
        const key = sessionKey(node.session);
        if (visibleComponentKeys.has(key)) continue;
        visibleComponentKeys.add(key);
        for (const child of node.children) pending.push(child);
      }
    }
    for (const key of affectedKeys) {
      const session = getNextSession(key);
      if (session && !visibleComponentKeys.has(key)) {
        detachParent(key, session);
        nextByKeyOverlay.set(key, null);
      }
    }
  } else {
    for (const key of removedKeySet) affectedKeys.add(key);
    for (const key of orderedUpsertMap.keys()) affectedKeys.add(key);
  }

  let visibleAddedSessions = 0;
  let visibleRemovedSessions = 0;
  const dropKeyToPrevSession = new Map<string, SessionHead>();
  const inPlaceByIndex = new Map<number, SessionHead>();
  const insertions: Array<{
    session: SessionHead;
    activity: number;
    appendAfterTies: boolean;
    tieOrder: number;
  }> = [];

  for (const key of affectedKeys) {
    const prev = readCachedSession(proj, key);
    const next = getNextSession(key);
    if (prev && !next) {
      visibleRemovedSessions += 1;
      dropKeyToPrevSession.set(key, prev);
    } else if (!prev && next) {
      visibleAddedSessions += 1;
    }
  }

  let upsertOrder = 0;
  for (const [key, session] of orderedUpsertMap) {
    upsertOrder += 1;
    const next = getNextSession(key);
    if (!next) continue;
    const prev = readCachedSession(proj, key);
    const nextActivity = activityTime(next);
    if (prev) {
      const prevActivity = activityTime(prev);
      const isReordered = reorderedKeySet.has(key) || removedKeySet.has(key);
      const prevIdx = findSessionIndexInSorted(sessions, key, prevActivity);
      if (prevIdx < 0) {
        return applySessionWindowChangesFull(sessions, changes);
      }
      if (!isReordered && nextActivity === prevActivity) {
        inPlaceByIndex.set(prevIdx, session);
      } else {
        dropKeyToPrevSession.set(key, prev);
        const appendAfterTies = isReordered || nextActivity > prevActivity;
        insertions.push({
          session,
          activity: nextActivity,
          appendAfterTies,
          tieOrder: appendAfterTies ? upsertOrder : prevIdx,
        });
      }
    } else {
      insertions.push({
        session,
        activity: nextActivity,
        appendAfterTies: true,
        tieOrder: upsertOrder,
      });
    }
  }

  if (dropKeyToPrevSession.size === 0 && insertions.length === 0 && inPlaceByIndex.size === 0) {
    return { sessions, visibleAddedSessions: 0, visibleRemovedSessions: 0 };
  }

  const dropIndices = new Set<number>();
  for (const [key, prev] of dropKeyToPrevSession) {
    const idx = findSessionIndexInSorted(sessions, key, activityTime(prev));
    if (idx < 0) {
      return applySessionWindowChangesFull(sessions, changes);
    }
    dropIndices.add(idx);
  }

  let nextSessions: SessionHead[];
  if (dropIndices.size === 0 && insertions.length === 0) {
    nextSessions = sessions.slice();
    for (const [idx, session] of inPlaceByIndex) {
      nextSessions[idx] = session;
    }
  } else {
    insertions.sort(
      (a, b) =>
        b.activity - a.activity ||
        (a.appendAfterTies ? 1 : 0) - (b.appendAfterTies ? 1 : 0) ||
        a.tieOrder - b.tieOrder,
    );
    const sortedDrops = [...dropIndices].sort((a, b) => a - b);
    let dropCursor = 0;
    let nextDrop = sortedDrops[0] ?? -1;
    const hasInPlace = inPlaceByIndex.size > 0;
    nextSessions = [];
    let insIdx = 0;
    const insLen = insertions.length;

    for (let i = 0; i < sessions.length; i += 1) {
      if (i === nextDrop) {
        dropCursor += 1;
        nextDrop = sortedDrops[dropCursor] ?? -1;
        continue;
      }
      // Once all insertions, drops, and in-place updates are exhausted, copy the remaining tail directly.
      if (insIdx === insLen && nextDrop === -1 && !hasInPlace) {
        for (let k = i; k < sessions.length; k += 1) {
          nextSessions.push(sessions[k]!);
        }
        break;
      }
      const current = hasInPlace ? (inPlaceByIndex.get(i) ?? sessions[i]!) : sessions[i]!;
      if (insIdx < insLen) {
        const curActivity = activityTime(current);
        while (insIdx < insLen) {
          const ins = insertions[insIdx]!;
          if (
            ins.activity > curActivity ||
            (ins.activity === curActivity && !ins.appendAfterTies)
          ) {
            nextSessions.push(ins.session);
            insIdx += 1;
          } else {
            break;
          }
        }
      }
      nextSessions.push(current);
    }
    while (insIdx < insLen) {
      nextSessions.push(insertions[insIdx++]!.session);
    }
  }

  if (nextSessions.length >= INCREMENTAL_MIN_SESSIONS) {
    const nextProj =
      nextByKeyOverlay.size >= INCREMENTAL_MAX_OVERLAY
        ? buildBaseWindowProjection(nextSessions, from, to)
        : {
            base: proj.base,
            byKeyOverlay: nextByKeyOverlay,
            childrenOverlay: nextChildrenOverlay,
            from,
            to,
            length: nextSessions.length,
            first: nextSessions[0],
            last: nextSessions[nextSessions.length - 1],
          };
    windowProjectionCache.set(nextSessions, nextProj);
  }

  return { sessions: nextSessions, visibleAddedSessions, visibleRemovedSessions };
}
