/**
 * File-change classification and per-path summary aggregation.
 * Classifies tool calls into read/edit/write/delete kinds and builds
 * per-path summaries (with anchor ids for click-to-scroll).
 */
import {
  classifyFileTool,
  extractFileToolOperations,
  type FileActivityKind,
  type SessionFileActivity,
  type ToolPart,
} from "@codesesh/contract";
import type { MessageDisplayModel } from "./display-model-types";
import { normalizeToolLabel } from "./tool-normalize";

export type FileChangeKind = FileActivityKind;

/** Coarse operation class shared by the reader's tool filter and the timeline. */
export type ToolOperationKind = "read" | "write" | "execute";

export interface FileChangeRecord {
  kind: FileChangeKind;
  path: string;
  anchorId: string;
  time: number;
  toolLabel: string;
}

export interface FileChangeSummaryItem {
  path: string;
  count: number;
  latestTime: number;
  latestAnchorId: string;
  toolLabel: string;
  anchors: Array<{ anchorId: string; time: number; toolLabel: string }>;
}

export interface FileChangeSummary {
  read: FileChangeSummaryItem[];
  edit: FileChangeSummaryItem[];
  write: FileChangeSummaryItem[];
  delete: FileChangeSummaryItem[];
}

export function buildToolAnchorId(messageIndex: number, toolIndex: number) {
  return `tool-${messageIndex}-${toolIndex}`;
}

export function classifyToolOperation(part: ToolPart): ToolOperationKind {
  const fileKind = classifyFileTool(part);
  if (fileKind === "read") return "read";
  if (fileKind) return "write";
  return "execute";
}

export function summarizeFileChangeItems(records: FileChangeRecord[]): FileChangeSummaryItem[] {
  const grouped = new Map<string, FileChangeSummaryItem>();

  for (const record of records) {
    const current = grouped.get(record.path);
    if (current) {
      current.count += 1;
      current.anchors.push({
        anchorId: record.anchorId,
        time: record.time,
        toolLabel: record.toolLabel,
      });
      if (record.time >= current.latestTime) {
        current.latestTime = record.time;
        current.latestAnchorId = record.anchorId;
        current.toolLabel = record.toolLabel;
      }
      continue;
    }

    grouped.set(record.path, {
      path: record.path,
      count: 1,
      latestTime: record.time,
      latestAnchorId: record.anchorId,
      toolLabel: record.toolLabel,
      anchors: [{ anchorId: record.anchorId, time: record.time, toolLabel: record.toolLabel }],
    });
  }

  return [...grouped.values()]
    .map((item) => ({
      ...item,
      anchors: item.anchors.toSorted((a, b) => a.time - b.time),
    }))
    .toSorted((a, b) => {
      if (b.latestTime !== a.latestTime) return b.latestTime - a.latestTime;
      return a.path.localeCompare(b.path);
    });
}

export interface FileChangeAccumulator {
  anchorBase: Map<string, number>;
  anchorOverlay: Map<string, number>;
  grouped: Record<FileChangeKind, Map<string, FileChangeSummaryItem>>;
}

const MAX_ANCHOR_OVERLAY = 512;

export function createFileChangeAccumulator(): FileChangeAccumulator {
  return {
    anchorBase: new Map(),
    anchorOverlay: new Map(),
    grouped: {
      read: new Map(),
      edit: new Map(),
      write: new Map(),
      delete: new Map(),
    },
  };
}

export function cloneFileChangeAccumulator(acc: FileChangeAccumulator): FileChangeAccumulator {
  let anchorBase = acc.anchorBase;
  let anchorOverlay: Map<string, number>;
  if (acc.anchorOverlay.size >= MAX_ANCHOR_OVERLAY) {
    anchorBase = new Map(acc.anchorBase);
    for (const [k, v] of acc.anchorOverlay) anchorBase.set(k, v);
    anchorOverlay = new Map();
  } else {
    anchorOverlay = new Map(acc.anchorOverlay);
  }
  return {
    anchorBase,
    anchorOverlay,
    grouped: {
      read: new Map(acc.grouped.read),
      edit: new Map(acc.grouped.edit),
      write: new Map(acc.grouped.write),
      delete: new Map(acc.grouped.delete),
    },
  };
}

export function resolveFileChangeAnchorMessageIndex(
  acc: FileChangeAccumulator,
  anchorId: string,
): number | undefined {
  return acc.anchorOverlay.get(anchorId) ?? acc.anchorBase.get(anchorId);
}

export function accumulateFileChanges(
  acc: FileChangeAccumulator,
  messages: readonly MessageDisplayModel[],
  useOverlay = false,
): void {
  const anchorTarget = useOverlay ? acc.anchorOverlay : acc.anchorBase;
  const clonedPaths = useOverlay ? new Set<string>() : null;

  for (let i = 0; i < messages.length; i += 1) {
    const { msg: message, blocks, index: messageIndex } = messages[i]!;
    let toolIndex = 0;

    for (let b = 0; b < blocks.length; b += 1) {
      const block = blocks[b]!;
      if (block.type !== "tool") continue;

      for (let partIndex = 0; partIndex < block.parts.length; partIndex += 1) {
        const part = block.parts[partIndex]!;
        const anchorId = block.anchorIds?.[partIndex] ?? buildToolAnchorId(messageIndex, toolIndex);
        toolIndex += 1;
        anchorTarget.set(anchorId, messageIndex);

        const toolLabel = normalizeToolLabel(part);
        const time = part.time_created ?? message.time_created;

        for (const { kind, path } of extractFileToolOperations(part)) {
          const map = acc.grouped[kind];
          let current = map.get(path);
          if (current) {
            if (clonedPaths) {
              const pathKey = `${kind}\0${path}`;
              if (!clonedPaths.has(pathKey)) {
                current = { ...current, anchors: [...current.anchors] };
                map.set(path, current);
                clonedPaths.add(pathKey);
              }
            }
            current.count += 1;
            current.anchors.push({ anchorId, time, toolLabel });
            if (time >= current.latestTime) {
              current.latestTime = time;
              current.latestAnchorId = anchorId;
              current.toolLabel = toolLabel;
            }
          } else {
            const item: FileChangeSummaryItem = {
              path,
              count: 1,
              latestTime: time,
              latestAnchorId: anchorId,
              toolLabel,
              anchors: [{ anchorId, time, toolLabel }],
            };
            map.set(path, item);
            if (clonedPaths) clonedPaths.add(`${kind}\0${path}`);
          }
        }
      }
    }
  }
}

function finalizeKindSummary(map: Map<string, FileChangeSummaryItem>): FileChangeSummaryItem[] {
  if (map.size === 0) return [];
  return [...map.values()]
    .map((item) => ({
      ...item,
      anchors: item.anchors.toSorted((a, b) => a.time - b.time),
    }))
    .toSorted((a, b) => {
      if (b.latestTime !== a.latestTime) return b.latestTime - a.latestTime;
      return a.path.localeCompare(b.path);
    });
}

export function finalizeFileChangeSummary(acc: FileChangeAccumulator): FileChangeSummary {
  return {
    read: finalizeKindSummary(acc.grouped.read),
    edit: finalizeKindSummary(acc.grouped.edit),
    write: finalizeKindSummary(acc.grouped.write),
    delete: finalizeKindSummary(acc.grouped.delete),
  };
}

export function buildFileChangeSummary(messages: MessageDisplayModel[]): {
  anchorMessageIndexes: Map<string, number>;
  summary: FileChangeSummary;
} {
  const acc = createFileChangeAccumulator();
  accumulateFileChanges(acc, messages, false);
  return {
    anchorMessageIndexes: acc.anchorBase,
    summary: finalizeFileChangeSummary(acc),
  };
}

export function buildFileChangeSummaryFromActivity(
  activity: SessionFileActivity[] | undefined,
  anchorSummary: FileChangeSummary,
): FileChangeSummary {
  if (!activity) return anchorSummary;

  const fromActivity: FileChangeSummary = {
    read: [],
    edit: [],
    write: [],
    delete: [],
  };
  const anchorMap = new Map<string, FileChangeSummaryItem>();

  for (const kind of ["read", "edit", "write", "delete"] as const) {
    for (const item of anchorSummary[kind]) {
      anchorMap.set(`${kind}\0${item.path}`, item);
    }
  }

  for (const item of activity) {
    const anchors = anchorMap.get(`${item.kind}\0${item.path}`);
    fromActivity[item.kind].push({
      path: item.path,
      count: item.count,
      latestTime: item.latestTime,
      latestAnchorId: anchors?.latestAnchorId ?? "",
      toolLabel: anchors?.toolLabel ?? item.kind,
      anchors: anchors?.anchors ?? [],
    });
  }

  for (const kind of ["read", "edit", "write", "delete"] as const) {
    fromActivity[kind].sort((a, b) => {
      if (b.latestTime !== a.latestTime) return b.latestTime - a.latestTime;
      return a.path.localeCompare(b.path);
    });
  }

  return fromActivity;
}
