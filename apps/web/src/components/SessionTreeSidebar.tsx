import { For, Show, createEffect, createMemo, createSignal, onCleanup } from "solid-js";
import type { JSX } from "@solidjs/web";
import { Menu } from "./ui/popup-menu";
import { getSessionReferenceKey, type SessionHead } from "@codesesh/contract";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import {
  getProjectIdentityKey,
  isGitRemoteFallbackDisplayName,
  resolveProjectDisplayName,
} from "../lib/projects";
import { getSessionHeadReferenceKey } from "../lib/session-indexes";
import { getSessionDisplayTitle } from "../lib/session-title";
import { playSound } from "../lib/sound";
import { cn } from "../lib/utils";
import { isRenderProfilerEnabled, recordRenderProfileEntry } from "./RenderProfiler";
import { SessionActionMenuItems } from "./SessionActionsMenu";
import { ChevronRight, MoreHorizontal } from "./ui/icons";
import { OverflowTooltip, OverflowTooltipGroup } from "./ui/overflow-tooltip";
import { ScrollArea } from "./ui/scroll-area";

interface SessionTreeSidebarProps {
  sessions: SessionHead[];
  activeSessionReference: string | null;
  selection: { reference: string } | null;
  onSelectSession: (session: SessionHead) => void;
  bookmarkedSessionReferences: Set<string>;
  onCopySessionAsMarkdown: (session: SessionHead) => void;
  onToggleBookmark: (session: SessionHead) => void;
  onRenameSession: (session: SessionHead) => void;
  /** False when the listing already covers one project. */
  groupByProject?: boolean;
  projectDisplayNames?: ReadonlyMap<string, string>;
  sourceLabel?: (session: SessionHead) => string | undefined;
}

export interface SessionTreeItem {
  id: string;
  kind: "group" | "session" | "overflow";
  label: string;
  session?: SessionHead;
  sessionReference?: string;
  count?: number;
  children: SessionTreeItem[];
}

export interface SessionTreeModel {
  roots: SessionTreeItem[];
  ancestorIdsBySessionReference: Map<string, readonly string[]>;
  itemBySessionReference: Map<string, SessionTreeItem>;
}

interface LightTreeNode {
  key: string;
  session: SessionHead;
  children: LightTreeNode[];
}

interface PendingTreeFrame {
  node: LightTreeNode;
  targetList: SessionTreeItem[];
  ancestorIds: readonly string[];
  siblingTitleCounts: Map<string, number>;
  depth: number;
  flattened: boolean;
}

function countDescendants(node: LightTreeNode): number {
  let total = 0;
  const stack = [...node.children];
  while (stack.length > 0) {
    const current = stack.pop()!;
    total += 1;
    for (let i = 0; i < current.children.length; i += 1) {
      stack.push(current.children[i]!);
    }
  }
  return total;
}

/** Lightweight parent/child tree avoiding inclusive stat rollups that the sidebar never displays. */
function buildLightSessionTree(sessions: SessionHead[]): {
  roots: LightTreeNode[];
  orphans: LightTreeNode[];
} {
  const byRouteKey = new Map<string, LightTreeNode>();
  const nodes: LightTreeNode[] = [];
  for (let i = 0; i < sessions.length; i += 1) {
    const session = sessions[i]!;
    const key = getSessionHeadReferenceKey(session);
    if (byRouteKey.has(key)) continue;
    const node: LightTreeNode = { key, session, children: [] };
    byRouteKey.set(key, node);
    nodes.push(node);
  }

  const chainTerminates = new Map<string, boolean>();
  const reachesRoot = (startKey: string): boolean => {
    const cached = chainTerminates.get(startKey);
    if (cached !== undefined) return cached;
    const path: string[] = [];
    const onPath = new Set<string>();
    let key: string | null = startKey;
    let terminates = true;
    while (key !== null) {
      const memo = chainTerminates.get(key);
      if (memo !== undefined) {
        terminates = memo;
        break;
      }
      if (onPath.has(key)) {
        terminates = false;
        break;
      }
      onPath.add(key);
      path.push(key);
      const currentNode: LightTreeNode | undefined = byRouteKey.get(key);
      const parentRef = currentNode?.session.parent_reference;
      const parentKey: string | null = parentRef ? getSessionReferenceKey(parentRef) : null;
      key = parentKey !== null && byRouteKey.has(parentKey) ? parentKey : null;
    }
    for (let i = 0; i < path.length; i += 1) {
      chainTerminates.set(path[i]!, terminates);
    }
    return terminates;
  };

  const roots: LightTreeNode[] = [];
  const orphans: LightTreeNode[] = [];
  for (let i = 0; i < nodes.length; i += 1) {
    const node = nodes[i]!;
    const parentRef = node.session.parent_reference;
    if (!parentRef) {
      roots.push(node);
      continue;
    }
    const parentKey = getSessionReferenceKey(parentRef);
    const parentNode = byRouteKey.get(parentKey);
    if (parentNode && reachesRoot(node.key)) {
      parentNode.children.push(node);
    } else {
      orphans.push(node);
    }
  }
  return { roots, orphans };
}

interface VisibleTreeRow {
  item: SessionTreeItem;
  level: number;
  parentId: string | null;
  position: number;
  siblingCount: number;
  hasChildren: boolean;
  expanded: boolean;
}

function getDirectoryLabel(directory: string) {
  return directory.replace(/\/+$/, "").split("/").at(-1)?.trim() || "(unknown)";
}

function getProjectGroup(session: SessionHead, projectDisplayNames?: ReadonlyMap<string, string>) {
  const identity = session.project_identity;
  if (identity) {
    return {
      key: getProjectIdentityKey(identity),
      label:
        resolveProjectDisplayName(identity, projectDisplayNames) ||
        getDirectoryLabel(session.directory),
    };
  }
  const label = getDirectoryLabel(session.directory);
  return {
    key: label === "(unknown)" ? "__unknown__" : `path:${session.directory || label}`,
    label,
  };
}

function getSessionTime(session: SessionHead) {
  return session.time_updated ?? session.time_created;
}

/**
 * Hands out unique display labels for repeated group names. Each base resumes
 * its suffix search where the last collision left off so N identical labels
 * stay O(N).
 */
function createLabelAllocator() {
  const used = new Set<string>();
  const nextSuffix = new Map<string, number>();

  return function allocate(base: string): string {
    const normalized = base.trim() || "(untitled)";
    if (!used.has(normalized)) {
      used.add(normalized);
      return normalized;
    }

    let suffix = nextSuffix.get(normalized) ?? 2;
    let label = `${normalized} (${suffix})`;
    while (used.has(label)) {
      suffix += 1;
      label = `${normalized} (${suffix})`;
    }
    nextSuffix.set(normalized, suffix + 1);
    used.add(label);
    return label;
  };
}

/** Sessions the canonical hierarchy cannot mount still need a visible axis. */
const UNMOUNTED_GROUP_LABEL = "Unmounted";
const DEEP_SESSION_GROUP_LABEL = "Deeper sessions";
/** Cap visual tree depth so pathological chains flatten into one overflow node. */
export const MAX_SESSION_TREE_NESTING = 32;

/**
 * `groupByProject: false` drops the project layer, for listings that already
 * cover exactly one project — a lone group node there carries no information.
 * Orphans keep their own group either way, because that one does.
 */
export function buildSessionTreeModel(
  sessions: SessionHead[],
  {
    groupByProject = true,
    projectDisplayNames,
    sourceLabel,
  }: {
    groupByProject?: boolean;
    projectDisplayNames?: ReadonlyMap<string, string>;
    sourceLabel?: (session: SessionHead) => string | undefined;
  } = {},
): SessionTreeModel {
  const ancestorIdsBySessionReference = new Map<string, readonly string[]>();
  const itemBySessionReference = new Map<string, SessionTreeItem>();
  const tree = buildLightSessionTree(sessions);
  const groups = new Map<
    string,
    { key: string; label: string; nodes: LightTreeNode[]; maxTime: number }
  >();

  for (const node of tree.roots) {
    const session = node.session;
    const { key, label } = getProjectGroup(session, projectDisplayNames);
    const time = getSessionTime(session);
    const group = groups.get(key);
    if (group) {
      group.nodes.push(node);
      if (
        !projectDisplayNames?.has(key) &&
        session.project_identity?.displayName &&
        isGitRemoteFallbackDisplayName({
          kind: session.project_identity.kind,
          key: session.project_identity.key,
          displayName: group.label,
        }) &&
        !isGitRemoteFallbackDisplayName(session.project_identity)
      ) {
        group.label = session.project_identity.displayName;
      }
      if (time > group.maxTime) group.maxTime = time;
    } else {
      groups.set(key, { key, label, nodes: [node], maxTime: time });
    }
  }

  const orderedGroups: Array<{
    key: string | null;
    label: string | null;
    nodes: LightTreeNode[];
  }> = groupByProject
    ? [...groups.values()].sort((a, b) => {
        if (a.label === "(unknown)") return 1;
        if (b.label === "(unknown)") return -1;
        return b.maxTime - a.maxTime;
      })
    : [{ key: null, label: null, nodes: tree.roots }];

  if (tree.orphans.length > 0) {
    orderedGroups.push({
      key: "__unmounted__",
      label: t(UNMOUNTED_GROUP_LABEL),
      nodes: tree.orphans,
    });
  }

  const roots: SessionTreeItem[] = [];
  const allocateGroupLabel = createLabelAllocator();

  for (const group of orderedGroups) {
    let targetList = roots;
    let baseAncestors: readonly string[] = [];

    if (group.label !== null && group.key !== null) {
      const groupItem: SessionTreeItem = {
        id: `group:${group.key}`,
        kind: "group",
        label: allocateGroupLabel(group.label),
        count: group.nodes.length,
        children: [],
      };
      roots.push(groupItem);
      targetList = groupItem.children;
      baseAncestors = [groupItem.id];
    }

    const rootTitleCounts = new Map<string, number>();
    const pending: PendingTreeFrame[] = [];
    for (let index = group.nodes.length - 1; index >= 0; index -= 1) {
      pending.push({
        node: group.nodes[index]!,
        targetList,
        ancestorIds: baseAncestors,
        siblingTitleCounts: rootTitleCounts,
        depth: 0,
        flattened: false,
      });
    }

    while (pending.length > 0) {
      const frame = pending.pop()!;
      const { node, siblingTitleCounts } = frame;
      const session = node.session;
      const source = sourceLabel?.(session);
      const baseTitle = source
        ? `${getSessionDisplayTitle(session)} · ${source}`
        : getSessionDisplayTitle(session);
      const nextCount = (siblingTitleCounts.get(baseTitle) ?? 0) + 1;
      siblingTitleCounts.set(baseTitle, nextCount);
      const label =
        nextCount > 1 ? `${baseTitle} #${session.reference.sessionId.slice(0, 8)}` : baseTitle;
      const reference = node.key;
      const id = `session:${reference}`;
      const hasNestedChildren = !frame.flattened && node.children.length > 0;

      const item: SessionTreeItem = {
        id,
        kind: "session",
        label,
        session,
        sessionReference: reference,
        count: hasNestedChildren ? node.children.length : undefined,
        children: [],
      };
      frame.targetList.push(item);
      ancestorIdsBySessionReference.set(reference, frame.ancestorIds);
      itemBySessionReference.set(reference, item);

      if (node.children.length === 0) continue;

      if (frame.flattened) {
        for (let index = node.children.length - 1; index >= 0; index -= 1) {
          pending.push({
            node: node.children[index]!,
            targetList: frame.targetList,
            ancestorIds: frame.ancestorIds,
            siblingTitleCounts,
            depth: frame.depth,
            flattened: true,
          });
        }
        continue;
      }

      const childTitleCounts = new Map<string, number>();
      if (frame.depth + 1 < MAX_SESSION_TREE_NESTING) {
        const childAncestors = [...frame.ancestorIds, id];
        for (let index = node.children.length - 1; index >= 0; index -= 1) {
          pending.push({
            node: node.children[index]!,
            targetList: item.children,
            ancestorIds: childAncestors,
            siblingTitleCounts: childTitleCounts,
            depth: frame.depth + 1,
            flattened: false,
          });
        }
        continue;
      }

      const overflowId = `overflow:${reference}`;
      const overflowItem: SessionTreeItem = {
        id: overflowId,
        kind: "overflow",
        label: t(DEEP_SESSION_GROUP_LABEL),
        count: countDescendants(node),
        children: [],
      };
      item.children.push(overflowItem);
      const overflowAncestors = [...frame.ancestorIds, id, overflowId];
      for (let index = node.children.length - 1; index >= 0; index -= 1) {
        pending.push({
          node: node.children[index]!,
          targetList: overflowItem.children,
          ancestorIds: overflowAncestors,
          siblingTitleCounts: childTitleCounts,
          depth: frame.depth + 1,
          flattened: true,
        });
      }
    }
  }

  return {
    roots,
    ancestorIdsBySessionReference,
    itemBySessionReference,
  };
}

function collectVisibleRows(
  roots: SessionTreeItem[],
  expandedIds: ReadonlySet<string>,
): VisibleTreeRow[] {
  const rows: VisibleTreeRow[] = [];
  const stack: Omit<VisibleTreeRow, "hasChildren" | "expanded">[] = [];
  for (let index = roots.length - 1; index >= 0; index -= 1) {
    stack.push({
      item: roots[index]!,
      level: 1,
      parentId: null,
      position: index + 1,
      siblingCount: roots.length,
    });
  }

  while (stack.length > 0) {
    const current = stack.pop()!;
    const hasChildren = current.item.children.length > 0;
    const expanded = hasChildren && expandedIds.has(current.item.id);
    rows.push({
      ...current,
      hasChildren,
      expanded,
    });
    if (expanded) {
      for (let index = current.item.children.length - 1; index >= 0; index -= 1) {
        stack.push({
          item: current.item.children[index]!,
          level: current.level + 1,
          parentId: current.item.id,
          position: index + 1,
          siblingCount: current.item.children.length,
        });
      }
    }
  }

  return rows;
}

function measureSessionTreeWork<T>(id: string, compute: () => T): T {
  if (!isRenderProfilerEnabled()) return compute();

  const startedAt = performance.now();
  const value = compute();
  const endedAt = performance.now();
  recordRenderProfileEntry({
    id,
    source: "custom-timing",
    phase: "measure",
    actualDuration: Math.round((endedAt - startedAt) * 100) / 100,
    baseDuration: 0,
    startTime: startedAt,
    commitTime: endedAt,
  });
  return value;
}

const TREE_ROW_STRIDE = 30;
const TREE_OVERSCAN = 4;
const TREE_MAX_HEIGHT = 560;
const EMPTY_ANCESTORS: readonly string[] = [];

export function SessionTreeSidebar(props: SessionTreeSidebarProps): JSX.Element {
  const locale = useLocale();

  const modelData = createMemo(() => {
    locale();
    return measureSessionTreeWork("SessionTreeSidebar:buildTreeModel", () =>
      buildSessionTreeModel(props.sessions, {
        groupByProject: props.groupByProject ?? true,
        projectDisplayNames: props.projectDisplayNames,
        sourceLabel: props.sourceLabel,
      }),
    );
  });

  const selectedSessionReference = createMemo(
    () => props.selection?.reference ?? props.activeSessionReference,
  );
  const targetReference = selectedSessionReference;

  const [focusedItemId, setFocusedItemId] = createSignal<string | null>(null);
  const [menuState, setMenuState] = createSignal<{ open: boolean; session: SessionHead | null }>({
    open: false,
    session: null,
  });
  const [menuAnchorEl, setMenuAnchorEl] = createSignal<HTMLElement | null>(null);
  const [menuTriggerEl, setMenuTriggerEl] = createSignal<HTMLElement | null>(null);
  const rowElements = new Map<string, HTMLDivElement>();
  let treeEl: HTMLElement | null = null;
  let pendingFocusId: string | null = null;
  let menuKeyboardOpen = false;
  const [scrollRow, setScrollRow] = createSignal(0);

  const targetReveal = createMemo(
    () => {
      const ref = targetReference();
      const ancestors = ref ? modelData().ancestorIdsBySessionReference.get(ref) : undefined;
      const path = ancestors ? JSON.stringify([ref, ...ancestors]) : null;
      return {
        path,
        selection: path ? props.selection : null,
        ancestors: ancestors ?? EMPTY_ANCESTORS,
      };
    },
    {
      equals: (prev, next) => prev.path === next.path && prev.selection === next.selection,
    },
  );

  const focusReveal = createMemo(
    () => {
      const id = focusedItemId();
      const ancestors = id?.startsWith("session:")
        ? modelData().ancestorIdsBySessionReference.get(id.slice("session:".length))
        : undefined;
      const path = ancestors ? JSON.stringify([id, ...ancestors]) : null;
      return {
        path,
        ancestors: ancestors ?? EMPTY_ANCESTORS,
      };
    },
    {
      equals: (prev, next) => prev.path === next.path,
    },
  );

  let lastTargetReveal:
    | { path: string | null; selection: { reference: string } | null }
    | undefined;
  let lastFocusPath: string | null | undefined;
  const [expandedIds, setExpandedIds] = createSignal<Set<string>>((prev) => {
    const target = targetReveal();
    const focus = focusReveal();
    const current = prev ?? new Set<string>();

    const targetChanged =
      !lastTargetReveal ||
      lastTargetReveal.path !== target.path ||
      lastTargetReveal.selection !== target.selection;
    const focusChanged = lastFocusPath !== focus.path;

    lastTargetReveal = { path: target.path, selection: target.selection };
    lastFocusPath = focus.path;

    const reveal = [
      ...(targetChanged ? target.ancestors : EMPTY_ANCESTORS),
      ...(focusChanged ? focus.ancestors : EMPTY_ANCESTORS),
    ];

    if (reveal.every((id) => current.has(id))) {
      return current;
    }
    return new Set([...current, ...reveal]);
  });

  // Each explicit selection is a new object; without one, the active reference
  // is the request. Rebuilds that only move the target's path reuse the same
  // request, so they scroll to it once but never take focus from another row.
  const targetRequest = createMemo(() => props.selection ?? targetReference());
  let lastFocusedRequest: { reference: string } | string | null = null;
  let lastRevealedTarget: {
    path: string;
    selection: { reference: string } | null;
  } | null = null;

  const visibleRows = createMemo(() => collectVisibleRows(modelData().roots, expandedIds()));

  const toggleExpanded = (id: string) => {
    setExpandedIds((prev) => {
      const next = new Set(prev);
      const willExpand = !next.has(id);
      if (willExpand) next.add(id);
      else next.delete(id);
      playSound(willExpand ? "fold.open" : "fold.close");
      return next;
    });
  };

  const setExpanded = (id: string, expanded: boolean) => {
    setExpandedIds((prev) => {
      if (prev.has(id) === expanded) return prev;
      const next = new Set(prev);
      if (expanded) next.add(id);
      else next.delete(id);
      playSound(expanded ? "fold.open" : "fold.close");
      return next;
    });
  };

  const openSessionMenu = (
    session: SessionHead,
    anchor: HTMLElement,
    trigger: HTMLElement,
    keyboard = false,
  ) => {
    const reference = getSessionHeadReferenceKey(session);
    const current = menuState();
    if (
      current.open &&
      current.session &&
      getSessionHeadReferenceKey(current.session) === reference
    ) {
      setMenuState((prev) => ({ ...prev, open: false }));
      return;
    }
    menuKeyboardOpen = keyboard;
    setMenuAnchorEl(anchor);
    setMenuTriggerEl(trigger);
    setMenuState({ open: true, session });
  };

  const visibleRowIndexById = createMemo(() => {
    const rows = visibleRows();
    const map = new Map<string, number>();
    for (let index = 0; index < rows.length; index += 1) {
      map.set(rows[index]!.item.id, index);
    }
    return map;
  });

  let scrollAnchor: { id: string; index: number } | null = null;
  const syncScrollAnchor = (rows: VisibleTreeRow[]) => {
    if (!treeEl) return;
    const syncedRow = Math.floor(treeEl.scrollTop / TREE_ROW_STRIDE);
    setScrollRow(syncedRow);
    const topIndex = Math.min(Math.max(0, syncedRow), rows.length - 1);
    const topRow = rows[topIndex];
    scrollAnchor = topRow ? { id: topRow.item.id, index: topIndex } : null;
  };

  // Anchor viewport before target/focus effects so explicit scrollIntoView always wins.
  createEffect(
    () => ({ rows: visibleRows(), indexById: visibleRowIndexById() }),
    ({ rows, indexById }) => {
      if (!treeEl) return;
      const prev = scrollAnchor;
      if (prev && treeEl.scrollTop > 0) {
        const nextIndex = indexById.get(prev.id);
        if (nextIndex !== undefined && nextIndex !== prev.index) {
          const nextTop = Math.max(
            0,
            treeEl.scrollTop + (nextIndex - prev.index) * TREE_ROW_STRIDE,
          );
          treeEl.scrollTop = nextTop;
          setScrollRow(Math.floor(treeEl.scrollTop / TREE_ROW_STRIDE));
        }
      }
      const topIndex = Math.min(
        Math.max(0, Math.floor(treeEl.scrollTop / TREE_ROW_STRIDE)),
        rows.length - 1,
      );
      const topRow = rows[topIndex];
      scrollAnchor = topRow ? { id: topRow.item.id, index: topIndex } : null;
    },
  );

  createEffect(
    () => ({
      selection: props.selection,
      targetPath: targetReveal().path,
      targetReference: targetReference(),
      targetRequest: targetRequest(),
      rows: visibleRows(),
    }),
    ({
      selection,
      targetPath,
      targetReference: currentTargetRef,
      targetRequest: request,
      rows,
    }) => {
      if (!targetPath || !currentTargetRef) {
        lastFocusedRequest = null;
        lastRevealedTarget = null;
        return;
      }
      if (lastRevealedTarget?.path === targetPath && lastRevealedTarget.selection === selection) {
        return;
      }
      const id = `session:${currentTargetRef}`;
      const row = rowElements.get(id);
      if (!row) return;
      lastRevealedTarget = { path: targetPath, selection };
      if (lastFocusedRequest === request) {
        // Only a reader on another session row keeps its place; group rows,
        // the target row and focus outside the tree still follow the target.
        const focusedRow = document.activeElement?.closest<HTMLElement>('[role="treeitem"]');
        const readingOtherSession =
          focusedRow !== row &&
          focusedRow?.dataset.sessionReference !== undefined &&
          treeEl?.contains(focusedRow);
        if (!readingOtherSession) {
          row.scrollIntoView?.({ block: "nearest" });
          syncScrollAnchor(rows);
        }
        return;
      }
      lastFocusedRequest = request;
      if (treeEl?.contains(document.activeElement)) row.focus({ preventScroll: true });
      setFocusedItemId(id);
      row.scrollIntoView?.({ block: "nearest" });
      syncScrollAnchor(rows);
    },
  );

  const focusItem = (id: string) => {
    const element = rowElements.get(id);
    pendingFocusId = element ? null : id;
    setFocusedItemId(id);
    element?.focus({ preventScroll: true });
    if (element) {
      element.scrollIntoView?.({ block: "nearest" });
      syncScrollAnchor(visibleRows());
    }
  };

  createEffect(
    () => ({ focusedId: focusedItemId(), rows: visibleRows() }),
    ({ rows }) => {
      const id = pendingFocusId;
      if (!id) return;
      const element = rowElements.get(id);
      if (element) {
        pendingFocusId = null;
        element.focus({ preventScroll: true });
        element.scrollIntoView?.({ block: "nearest" });
        syncScrollAnchor(rows);
      }
    },
  );

  const targetItemId = createMemo(() => {
    const ref = targetReference();
    return ref ? `session:${ref}` : null;
  });

  const tabbableItemId = createMemo(() => {
    const indexById = visibleRowIndexById();
    const focused = focusedItemId();
    const target = targetItemId();
    return (
      (focused && indexById.has(focused) ? focused : null) ??
      (target && indexById.has(target) ? target : null) ??
      visibleRows()[0]?.item.id ??
      null
    );
  });

  const mountedIds = createMemo(
    () => {
      const rows = visibleRows();
      const indexById = visibleRowIndexById();
      const first = Math.max(0, Math.min(scrollRow(), rows.length - 1) - TREE_OVERSCAN);
      const end = Math.min(
        rows.length,
        first + Math.ceil(TREE_MAX_HEIGHT / TREE_ROW_STRIDE) + 2 * TREE_OVERSCAN,
      );
      const mounted = new Set<number>();
      for (let index = first; index < end; index += 1) mounted.add(index);
      for (const id of [tabbableItemId(), targetItemId()]) {
        const index = id == null ? undefined : indexById.get(id);
        if (index !== undefined) mounted.add(index);
      }
      return [...mounted].sort((a, b) => a - b).map((index) => rows[index]!.item.id);
    },
    {
      equals: (prev, next) =>
        prev.length === next.length && prev.every((id, index) => id === next[index]),
    },
  );

  const hasPendingSessionSelection = createMemo(() => {
    const selected = selectedSessionReference();
    return selected !== null && selected !== props.activeSessionReference;
  });

  const openMenuSessionReference = createMemo(() => {
    const state = menuState();
    return state.open && state.session ? getSessionHeadReferenceKey(state.session) : null;
  });

  const handleRowKeyDown = (
    event: KeyboardEvent & { currentTarget: HTMLDivElement; target: Element },
    row: VisibleTreeRow,
  ) => {
    if (
      (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) &&
      row.item.session
    ) {
      event.preventDefault();
      event.stopPropagation();
      openSessionMenu(
        row.item.session,
        event.currentTarget,
        event.target instanceof HTMLElement ? event.target : event.currentTarget,
        true,
      );
      return;
    }

    if (event.target !== event.currentTarget) return;
    const rows = visibleRows();
    const index = visibleRowIndexById().get(row.item.id);
    if (index === undefined) return;

    if (event.key === "ArrowDown") {
      const next = rows[index + 1];
      if (!next) return;
      event.preventDefault();
      focusItem(next.item.id);
      return;
    }

    if (event.key === "ArrowUp") {
      const previous = rows[index - 1];
      if (!previous) return;
      event.preventDefault();
      focusItem(previous.item.id);
      return;
    }

    if (event.key === "Home") {
      const first = rows[0];
      if (!first) return;
      event.preventDefault();
      focusItem(first.item.id);
      return;
    }

    if (event.key === "End") {
      const last = rows.at(-1);
      if (!last) return;
      event.preventDefault();
      focusItem(last.item.id);
      return;
    }

    if (event.key === "ArrowRight") {
      if (!row.hasChildren) return;
      event.preventDefault();
      if (!row.expanded) {
        setExpanded(row.item.id, true);
      } else if (row.item.children[0]) {
        focusItem(row.item.children[0].id);
      }
      return;
    }

    if (event.key === "ArrowLeft") {
      if (row.hasChildren && row.expanded) {
        event.preventDefault();
        setExpanded(row.item.id, false);
      } else if (row.parentId) {
        event.preventDefault();
        focusItem(row.parentId);
      }
      return;
    }

    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      if (row.item.session) {
        props.onSelectSession(row.item.session);
      } else if (row.hasChildren) {
        toggleExpanded(row.item.id);
      }
      return;
    }
  };

  const resolveGroupLabel = createMemo(() => {
    if (!(props.groupByProject ?? true)) return undefined;
    return (scrollTop: number, thumbCenterRatio: number, viewport: HTMLElement) => {
      const rows = visibleRows();
      if (rows.length === 0) return null;
      const targetRow = Math.min(
        rows.length - 1,
        Math.max(
          0,
          Math.floor((scrollTop + thumbCenterRatio * viewport.clientHeight) / TREE_ROW_STRIDE),
        ),
      );
      for (let i = targetRow; i >= 0; i -= 1) {
        const row = rows[i]!;
        if (row.item.kind === "group") return row.item.label;
      }
      return rows[0]?.item.kind === "group" ? rows[0].item.label : null;
    };
  });

  return (
    <OverflowTooltipGroup>
      <ScrollArea
        capThumb
        resolveGroupLabel={resolveGroupLabel()}
        class="h-[min(560px,calc(100vh-410px))] min-h-56"
        viewportRef={(el) => {
          treeEl = el;
        }}
        viewportClassName="session-tree overflow-y-auto pr-2.5"
        viewportProps={{ role: "tree", "aria-label": t("Sessions") }}
        onScroll={() => syncScrollAnchor(visibleRows())}
      >
        <div
          role="presentation"
          class="relative"
          style={{ height: `${visibleRows().length * TREE_ROW_STRIDE}px` }}
        >
          <For each={mountedIds()}>
            {(id) => {
              let rowEl: HTMLDivElement | undefined;
              onCleanup(() => {
                if (rowEl && rowElements.get(id) === rowEl) {
                  rowElements.delete(id);
                }
              });

              const rowIndex = createMemo(() => visibleRowIndexById().get(id));
              const row = createMemo(() => {
                const index = rowIndex();
                return index === undefined ? undefined : visibleRows()[index];
              });
              const item = () => row()?.item;
              const level = () => row()?.level ?? 1;
              const hasChildren = () => row()?.hasChildren ?? false;
              const expanded = () => row()?.expanded ?? false;
              const isSession = () => {
                const current = item();
                return current?.kind === "session" && current.session !== undefined;
              };
              const reference = () => item()?.sessionReference;
              const isActive = () => isSession() && reference() === props.activeSessionReference;
              const isSelected = () => isSession() && reference() === selectedSessionReference();
              const isHighlighted = () =>
                (isActive() && !hasPendingSessionSelection()) ||
                (isSelected() &&
                  (hasPendingSessionSelection() || props.activeSessionReference === null));
              const isMenuOpen = () => isSession() && reference() === openMenuSessionReference();

              return (
                <div
                  ref={(element) => {
                    rowEl = element;
                    rowElements.set(id, element);
                  }}
                  role="treeitem"
                  tabindex={id === tabbableItemId() ? 0 : -1}
                  aria-level={level()}
                  aria-posinset={row()?.position}
                  aria-setsize={row()?.siblingCount}
                  aria-expanded={hasChildren() ? (expanded() ? "true" : "false") : undefined}
                  aria-selected={isSession() ? (isHighlighted() ? "true" : "false") : undefined}
                  aria-label={item()?.label}
                  data-active={isActive() ? "true" : undefined}
                  data-selected={isSelected() ? "true" : undefined}
                  data-session-reference={reference()}
                  style={{
                    top: `${(rowIndex() ?? 0) * TREE_ROW_STRIDE}px`,
                    height: `${TREE_ROW_STRIDE - 2}px`,
                    "padding-left": level() > 1 ? `${(level() - 1) * 12 + 4}px` : undefined,
                  }}
                  onFocus={() => setFocusedItemId(id)}
                  onKeyDown={(event) => {
                    const current = row();
                    if (current) handleRowKeyDown(event, current);
                  }}
                  onClick={() => {
                    const current = row();
                    if (!current) return;
                    if (current.item.session) props.onSelectSession(current.item.session);
                    else if (current.hasChildren) toggleExpanded(id);
                  }}
                  class={cn(
                    "group/tree-row motion-hover absolute inset-x-0 flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-0.5 text-xs select-none focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                    isHighlighted()
                      ? "bg-[var(--console-sidebar-accent)] font-medium text-[var(--console-text)]"
                      : "text-[var(--console-text-secondary)] hover:bg-[var(--console-sidebar-accent)]/60 hover:text-[var(--console-text)]",
                    isSelected() &&
                      hasPendingSessionSelection() &&
                      "ring-1 ring-[var(--brand)]/50 ring-inset",
                  )}
                >
                  <Show when={level() > 1}>
                    <span
                      aria-hidden="true"
                      style={{ left: `${(level() - 1) * 12 - 2}px` }}
                      class="pointer-events-none absolute top-0 bottom-0 w-px bg-[var(--console-border-strong)]"
                    />
                  </Show>

                  <Show when={hasChildren()}>
                    <Show
                      when={isSession()}
                      fallback={
                        <ChevronRight
                          aria-hidden="true"
                          class={cn(
                            "size-3 shrink-0 text-[var(--console-muted)] transition-transform duration-150",
                            expanded() && "rotate-90",
                          )}
                        />
                      }
                    >
                      <button
                        type="button"
                        tabindex={-1}
                        aria-label={t("Sub-sessions")}
                        aria-expanded={expanded() ? "true" : "false"}
                        onClick={(event) => {
                          event.stopPropagation();
                          toggleExpanded(id);
                        }}
                        class="inline-flex size-4 shrink-0 items-center justify-center rounded-sm text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)]"
                      >
                        <ChevronRight
                          aria-hidden="true"
                          class={cn(
                            "size-3 transition-transform duration-150",
                            expanded() && "rotate-90",
                          )}
                        />
                      </button>
                    </Show>
                  </Show>

                  <OverflowTooltip text={item()?.label} class="min-w-0 flex-1">
                    <span class="min-w-0 flex-1 truncate">{item()?.label}</span>
                  </OverflowTooltip>

                  <Show when={item()?.count !== undefined}>
                    <span class="console-mono shrink-0 text-[10.5px] text-[var(--console-muted)]">
                      {item()?.count}
                    </span>
                  </Show>

                  <Show when={isSession() ? item()?.session : undefined}>
                    {(session) => (
                      <button
                        type="button"
                        tabindex={-1}
                        aria-label={t("Session options")}
                        aria-haspopup="menu"
                        aria-expanded={isMenuOpen() ? "true" : "false"}
                        onClick={(event) => {
                          event.stopPropagation();
                          openSessionMenu(
                            session(),
                            event.currentTarget,
                            event.currentTarget,
                            event.detail === 0,
                          );
                        }}
                        class={cn(
                          "motion-hover motion-press inline-flex size-5 shrink-0 items-center justify-center rounded-sm border border-transparent text-[var(--console-muted)] hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                          isMenuOpen() || isActive() || isSelected()
                            ? "opacity-100"
                            : "opacity-0 group-focus-within/tree-row:opacity-100 group-hover/tree-row:opacity-100",
                        )}
                      >
                        <MoreHorizontal class="size-3.5" aria-hidden="true" />
                      </button>
                    )}
                  </Show>
                </div>
              );
            }}
          </For>
        </div>

        <Menu.Root
          open={menuState().open}
          onOpenChange={(open) => {
            if (!open) setMenuState((prev) => ({ ...prev, open: false }));
          }}
          modal={false}
        >
          <Menu.Portal>
            <Menu.Positioner
              anchor={menuAnchorEl()}
              side="bottom"
              align="end"
              sideOffset={4}
              class="z-40"
            >
              <Menu.Popup
                onFocus={(event) => {
                  if (menuKeyboardOpen && event.target === event.currentTarget) {
                    event.currentTarget.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
                  }
                }}
                finalFocus={menuTriggerEl()}
                class="motion-menu w-40 rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] p-1 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
              >
                <Show when={menuState().session}>
                  {(session) => (
                    <SessionActionMenuItems
                      bookmarked={props.bookmarkedSessionReferences.has(
                        getSessionHeadReferenceKey(session()),
                      )}
                      onCopyAsMarkdown={() => props.onCopySessionAsMarkdown(session())}
                      onRename={() => props.onRenameSession(session())}
                      onToggleBookmark={() => props.onToggleBookmark(session())}
                    />
                  )}
                </Show>
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
      </ScrollArea>
    </OverflowTooltipGroup>
  );
}
