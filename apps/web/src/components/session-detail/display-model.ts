import type { Message, SessionFileActivity } from "@codesesh/contract";
import { buildMessageBlocks, type MessageBlock } from "./blocks";
import {
  buildFileChangeSummary,
  buildFileChangeSummaryFromActivity,
  buildToolAnchorId,
  type FileChangeSummary,
} from "./file-change";
import {
  buildSessionTimelineEntries,
  buildMessageTimelineAnchorId,
  buildBlockTimelineAnchorId,
  type SessionTimelineEntry,
} from "./timeline";
import { buildSessionDetailToc, filterSessionMessages, type SessionDetailToc } from "./toc";
import { normalizeMessagesForDisplay } from "./tool-strategy";
import type { FilteredSessionMessage, MessageDisplayModel } from "./display-model-types";

export type { MessageDisplayModel } from "./display-model-types";

export interface SessionDetailSelection {
  messages: FilteredSessionMessage[];
  /** Σ(selected `toc.counts`) — the numerator of the reader's filter summary. */
  visibleUnitCount: number;
  timelineEntries: SessionTimelineEntry[];
  resolveListIndex(messageIndex: number): number | undefined;
}

export interface SessionDetailDisplayModel {
  messages: MessageDisplayModel[];
  toc: SessionDetailToc;
  fileChangeSummary: FileChangeSummary;
  select(selectedFilters: Set<string>): SessionDetailSelection;
  resolveMessageIndex(anchorId: string): number | undefined;
  resolveSourceMessageAnchor(
    sourceIndex: number,
  ): { anchorId: string; messageIndex: number } | undefined;
}

function attachTimelineAnchors(blocks: MessageBlock[], messageIndex: number): MessageBlock[] {
  let toolIndex = 0;
  return blocks.map((block, blockIndex) => {
    if (block.type !== "tool")
      return { ...block, anchorIds: [buildBlockTimelineAnchorId(messageIndex, blockIndex)] };
    const anchorIds = block.parts.map(() => buildToolAnchorId(messageIndex, toolIndex++));
    return { ...block, anchorIds };
  });
}

function buildMessageDisplayModels(messages: Message[]): MessageDisplayModel[] {
  const models: MessageDisplayModel[] = [];

  for (const msg of messages) {
    const blocks = buildMessageBlocks(msg.parts);
    if (blocks.length === 0) continue;

    const index = models.length;
    models.push({ msg, blocks: attachTimelineAnchors(blocks, index), index });
  }

  return models;
}

export function buildSessionDetailDisplayModel({
  messages,
  agentName,
  fileActivity,
  messageOffset = 0,
}: {
  messages: Message[];
  agentName: string;
  fileActivity?: SessionFileActivity[];
  messageOffset?: number;
}): SessionDetailDisplayModel {
  const displayMessages = buildMessageDisplayModels(
    normalizeMessagesForDisplay(messages, agentName),
  );
  const toc = buildSessionDetailToc(displayMessages);
  const fileChanges = buildFileChangeSummary(displayMessages);
  const fileChangeSummary = buildFileChangeSummaryFromActivity(fileActivity, fileChanges.summary);

  return {
    messages: displayMessages,
    toc,
    fileChangeSummary,
    select(selectedFilters) {
      const { messages: filteredMessages, visibleUnitCount } = filterSessionMessages(
        displayMessages,
        selectedFilters,
      );
      const listIndexes = new Map(
        filteredMessages.map((message, listIndex) => [message.index, listIndex]),
      );
      return {
        messages: filteredMessages,
        visibleUnitCount,
        timelineEntries: buildSessionTimelineEntries(filteredMessages),
        resolveListIndex(messageIndex) {
          return listIndexes.get(messageIndex);
        },
      };
    },
    resolveSourceMessageAnchor(sourceIndex) {
      const localIndex = sourceIndex - messageOffset;
      if (localIndex < 0 || localIndex >= messages.length) return;
      const source = messages[localIndex];
      if (!source) return;
      const sourceParts = new Set(source.parts);
      // Cursor tool messages share their parts with the preceding assistant row.
      for (const { msg, blocks, index } of displayMessages) {
        for (const [blockIndex, block] of blocks.entries()) {
          const partIndex = block.parts.findIndex((part) => sourceParts.has(part));
          if (partIndex === -1) continue;
          const anchorId =
            msg.role === "user"
              ? buildMessageTimelineAnchorId(index)
              : block.type === "tool"
                ? block.anchorIds![partIndex]!
                : buildBlockTimelineAnchorId(index, blockIndex);
          return { anchorId, messageIndex: index };
        }
      }
    },
    resolveMessageIndex(anchorId) {
      return fileChanges.anchorMessageIndexes.get(anchorId);
    },
  };
}
