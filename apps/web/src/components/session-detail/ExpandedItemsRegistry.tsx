import {
  createContext,
  createMemo,
  createSignal,
  getObserver,
  getOwner,
  onCleanup,
  useContext,
  type Accessor,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import { buildCodexPlanDisplay } from "./codex-plan";
import { isCodexTurnAbortedMessage } from "./codex-abort";
import { getToolDisplayStrategy, normalizeToolState } from "./tool-strategy";
import type { FilteredSessionMessage } from "./toc";
import { buildBlockTimelineAnchorId } from "./timeline";
import {
  buildHighlightPattern,
  matchesHighlightPattern,
  valueMatchesHighlight,
} from "../../lib/search-highlight";
import { playSound } from "../../lib/sound";

const MAX_NON_TARGET_AUTO_EXPAND = 20;

export interface ExpandedItemsSnapshot {
  readonly defaultExpanded: boolean;
  readonly overrides: ReadonlySet<string>;
}

export interface ExpandedItemsRegistry {
  readonly sessionKey: string;
  isExpanded: (key: string) => boolean;
  observeKey: (key: string) => Accessor<boolean>;
  toggle: (key: string) => void;
  expandItems: (keys: Iterable<string>) => void;
  expandAll: () => void;
  collapseAll: () => void;
  getSnapshot: () => ExpandedItemsSnapshot;
  subscribe: (listener: () => void) => () => void;
}

interface KeySignalEntry {
  get: Accessor<boolean>;
  set: (value: boolean) => void;
  refCount: number;
}

export function createExpandedItemsRegistry(sessionKey: string): ExpandedItemsRegistry {
  let snapshot: ExpandedItemsSnapshot = {
    defaultExpanded: false,
    overrides: new Set<string>(),
  };
  const listeners = new Set<() => void>();
  const keySignals = new Map<string, KeySignalEntry>();
  // Summary consumers (Expand/Collapse All) subscribe to snapshotVersion while individual
  // collapsible cards subscribe only to their own per-key signal in keySignals.
  const [snapshotVersion, setSnapshotVersion] = createSignal(0, { ownedWrite: true });

  const computeExpanded = (key: string): boolean =>
    snapshot.defaultExpanded ? !snapshot.overrides.has(key) : snapshot.overrides.has(key);

  const notifySnapshot = () => {
    setSnapshotVersion((v) => v + 1);
    listeners.forEach((listener) => listener());
  };

  const observeKey = (key: string): Accessor<boolean> => {
    let entry = keySignals.get(key);
    if (!entry) {
      const [get, set] = createSignal(computeExpanded(key), { ownedWrite: true });
      entry = { get, set, refCount: 0 };
      keySignals.set(key, entry);
    }
    entry.refCount += 1;
    const captured = entry;
    if (getOwner()) {
      onCleanup(() => {
        captured.refCount -= 1;
        if (captured.refCount <= 0 && keySignals.get(key) === captured) {
          keySignals.delete(key);
        }
      });
    }
    return entry.get;
  };

  return {
    sessionKey,
    observeKey,
    isExpanded: (key) => {
      if (!getObserver()) return computeExpanded(key);
      const existing = keySignals.get(key);
      if (existing) return existing.get();
      if (getOwner()) return observeKey(key)();
      return computeExpanded(key);
    },
    toggle: (key) => {
      const nextOverrides = new Set(snapshot.overrides);
      if (nextOverrides.has(key)) nextOverrides.delete(key);
      else nextOverrides.add(key);
      snapshot = { defaultExpanded: snapshot.defaultExpanded, overrides: nextOverrides };
      keySignals.get(key)?.set(computeExpanded(key));
      notifySnapshot();
    },
    expandItems: (keys) => {
      const nextOverrides = new Set(snapshot.overrides);
      const changedKeys: string[] = [];
      for (const key of keys) {
        if (snapshot.defaultExpanded) {
          if (nextOverrides.delete(key)) changedKeys.push(key);
        } else if (!nextOverrides.has(key)) {
          nextOverrides.add(key);
          changedKeys.push(key);
        }
      }
      if (changedKeys.length === 0) return;
      snapshot = { defaultExpanded: snapshot.defaultExpanded, overrides: nextOverrides };
      for (const key of changedKeys) {
        keySignals.get(key)?.set(true);
      }
      notifySnapshot();
    },
    expandAll: () => {
      if (snapshot.defaultExpanded && snapshot.overrides.size === 0) return;
      snapshot = { defaultExpanded: true, overrides: new Set<string>() };
      for (const entry of keySignals.values()) {
        entry.set(true);
      }
      notifySnapshot();
    },
    collapseAll: () => {
      if (!snapshot.defaultExpanded && snapshot.overrides.size === 0) return;
      snapshot = { defaultExpanded: false, overrides: new Set<string>() };
      for (const entry of keySignals.values()) {
        entry.set(false);
      }
      notifySnapshot();
    },
    getSnapshot: () => {
      snapshotVersion();
      return snapshot;
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

export function buildReasoningItemKey(anchorId: string) {
  return `reasoning:${anchorId}`;
}

export function buildPlanItemKey(anchorId: string, planIndex: number) {
  return `plan:${anchorId}:${planIndex}`;
}

export function buildToolItemKey(
  anchorId: string | undefined,
  messageIndex: number,
  blockIndex: number,
  partIndex: number,
) {
  return anchorId ?? `tool:${messageIndex}:${blockIndex}:${partIndex}`;
}

function* collapsibleKeys(messages: FilteredSessionMessage[], agent: string, directory: string) {
  for (const { blocks, index: messageIndex, msg } of messages) {
    if (isCodexTurnAbortedMessage(msg, agent)) continue;
    for (const [blockIndex, block] of blocks.entries()) {
      const anchor = block.anchorIds?.[0] ?? buildBlockTimelineAnchorId(messageIndex, blockIndex);
      if (block.type === "reasoning") yield buildReasoningItemKey(anchor);
      if (block.type === "plan") {
        for (const [index, plan] of block.parts.entries()) {
          if (buildCodexPlanDisplay(plan).expandable) yield buildPlanItemKey(anchor, index);
        }
      }
      if (block.type === "tool") {
        for (const [index, tool] of block.parts.entries()) {
          if (
            getToolDisplayStrategy(agent, tool, normalizeToolState(tool), directory, {
              includeOutput: false,
            }).expandable
          ) {
            yield buildToolItemKey(block.anchorIds?.[index], messageIndex, blockIndex, index);
          }
        }
      }
    }
  }
}

export function collectMatchedCollapsibleKeys(
  messages: FilteredSessionMessage[],
  highlightQuery?: string,
  targetDisplayMessageIndex?: number,
): string[] {
  const pattern = buildHighlightPattern(highlightQuery);
  if (!pattern) return [];

  const targetKeys: string[] = [];
  const otherKeys: string[] = [];

  for (const { blocks, index: messageIndex } of messages) {
    const isTarget =
      targetDisplayMessageIndex != null && messageIndex === targetDisplayMessageIndex;
    if (!isTarget && otherKeys.length >= MAX_NON_TARGET_AUTO_EXPAND) continue;

    for (let blockIndex = 0; blockIndex < blocks.length; blockIndex += 1) {
      const block = blocks[blockIndex]!;
      const destination = isTarget ? targetKeys : otherKeys;

      if (block.type === "reasoning") {
        if (block.parts.some((part) => matchesHighlightPattern(part.text, pattern))) {
          destination.push(
            buildReasoningItemKey(
              block.anchorIds?.[0] ?? buildBlockTimelineAnchorId(messageIndex, blockIndex),
            ),
          );
        }
      } else if (block.type === "plan") {
        const anchorId =
          block.anchorIds?.[0] ?? buildBlockTimelineAnchorId(messageIndex, blockIndex);
        for (let planIndex = 0; planIndex < block.parts.length; planIndex += 1) {
          if (matchesHighlightPattern(block.parts[planIndex]!.text, pattern)) {
            destination.push(buildPlanItemKey(anchorId, planIndex));
          }
        }
      } else if (block.type === "tool") {
        for (let partIndex = 0; partIndex < block.parts.length; partIndex += 1) {
          const tool = block.parts[partIndex]!;
          const matched =
            valueMatchesHighlight(tool.state.output, pattern) ||
            valueMatchesHighlight(tool.state.error, pattern) ||
            valueMatchesHighlight(tool.state.input, pattern) ||
            valueMatchesHighlight(tool.state.metadata, pattern);
          if (matched) {
            destination.push(
              buildToolItemKey(block.anchorIds?.[partIndex], messageIndex, blockIndex, partIndex),
            );
          }
        }
      }

      if (!isTarget && otherKeys.length >= MAX_NON_TARGET_AUTO_EXPAND) break;
    }
  }

  return [...targetKeys, ...otherKeys.slice(0, MAX_NON_TARGET_AUTO_EXPAND)];
}

export function collectCollapsibleKeySet(
  messages: FilteredSessionMessage[],
  agent: string,
  directory: string,
): ReadonlySet<string> {
  const keys = new Set<string>();
  for (const key of collapsibleKeys(messages, agent, directory)) {
    keys.add(key);
  }
  return keys;
}

export function deriveExpandedSummaryFromKeys(
  collapsibleKeySet: ReadonlySet<string>,
  snapshot: ExpandedItemsSnapshot,
): { hasCollapsible: boolean; allExpanded: boolean } {
  const total = collapsibleKeySet.size;
  if (total === 0) return { hasCollapsible: false, allExpanded: false };
  if (snapshot.overrides.size === 0) {
    return { hasCollapsible: true, allExpanded: snapshot.defaultExpanded };
  }
  if (snapshot.defaultExpanded) {
    for (const key of snapshot.overrides) {
      if (collapsibleKeySet.has(key)) return { hasCollapsible: true, allExpanded: false };
    }
    return { hasCollapsible: true, allExpanded: true };
  }
  if (snapshot.overrides.size < total) {
    return { hasCollapsible: true, allExpanded: false };
  }
  for (const key of collapsibleKeySet) {
    if (!snapshot.overrides.has(key)) return { hasCollapsible: true, allExpanded: false };
  }
  return { hasCollapsible: true, allExpanded: true };
}

export function deriveExpandedSummary(
  messages: FilteredSessionMessage[],
  snapshot: ExpandedItemsSnapshot,
  agent: string,
  directory: string,
): { hasCollapsible: boolean; allExpanded: boolean } {
  let hasCollapsible = false;
  for (const key of collapsibleKeys(messages, agent, directory)) {
    hasCollapsible = true;
    if (snapshot.overrides.size === 0)
      return { hasCollapsible, allExpanded: snapshot.defaultExpanded };
    if (snapshot.defaultExpanded === snapshot.overrides.has(key))
      return { hasCollapsible, allExpanded: false };
  }
  return { hasCollapsible, allExpanded: hasCollapsible };
}

const ExpandedItemsContext = createContext<Accessor<ExpandedItemsRegistry> | null>(null);

export function ExpandedItemsProvider(props: {
  registry: ExpandedItemsRegistry;
  children: JSX.Element;
}): JSX.Element {
  return <ExpandedItemsContext value={() => props.registry}>{props.children}</ExpandedItemsContext>;
}

export function useExpandedItemState(
  itemKey: Accessor<string> | string,
): [Accessor<boolean>, () => void] {
  const registryAccessor = useContext(ExpandedItemsContext);
  const [localExpanded, setLocalExpanded] = createSignal(false);
  const readKey = () => (typeof itemKey === "function" ? itemKey() : itemKey);

  const keySignal = createMemo(() => {
    const registry = registryAccessor?.();
    if (!registry) return null;
    return registry.observeKey(readKey());
  });

  const expanded: Accessor<boolean> = () => {
    const read = keySignal();
    if (read) return read();
    return localExpanded();
  };

  const toggle = () => {
    const registry = registryAccessor?.();
    if (registry) {
      const key = readKey();
      const next = !registry.isExpanded(key);
      registry.toggle(key);
      playSound(next ? "fold.open" : "fold.close");
    } else {
      setLocalExpanded((current) => {
        const next = !current;
        playSound(next ? "fold.open" : "fold.close");
        return next;
      });
    }
  };

  return [expanded, toggle];
}

export const useExpandedItem = useExpandedItemState;

export function useExpandedItemsSnapshot(
  registry: Accessor<ExpandedItemsRegistry> | ExpandedItemsRegistry,
): Accessor<ExpandedItemsSnapshot> {
  const readRegistry = () => (typeof registry === "function" ? registry() : registry);
  return () => readRegistry().getSnapshot();
}
