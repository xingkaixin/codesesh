import type { Message, SessionFileActivity } from "@codesesh/contract";
import { getLocale, type Locale } from "../../i18n/language";
import { buildMessageBlocks, type MessageBlock } from "./blocks";
import {
  accumulateFileChanges,
  buildFileChangeSummaryFromActivity,
  buildToolAnchorId,
  cloneFileChangeAccumulator,
  createFileChangeAccumulator,
  finalizeFileChangeSummary,
  resolveFileChangeAnchorMessageIndex,
  type FileChangeAccumulator,
  type FileChangeSummary,
} from "./file-change";
import {
  buildSessionTimelineEntries,
  buildMessageTimelineAnchorId,
  buildBlockTimelineAnchorId,
  type SessionTimelineEntry,
} from "./timeline";
import {
  accumulateTocMessages,
  cloneTocAccumulator,
  createTocAccumulator,
  filterSessionMessages,
  finalizeToc,
  type SessionDetailToc,
  type TocAccumulator,
} from "./toc";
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
  select(
    selectedFilters: Set<string>,
    previousSelection?: SessionDetailSelection,
  ): SessionDetailSelection;
  resolveMessageIndex(anchorId: string): number | undefined;
  resolveSourceMessageAnchor(
    sourceIndex: number,
  ): { anchorId: string; messageIndex: number } | undefined;
}

interface DisplayModelInternalState {
  sourceMessages: Message[];
  agentName: string;
  fileActivity: SessionFileActivity[] | undefined;
  messageOffset: number;
  locale: Locale;
  isCursor: boolean;
  displayMessages: MessageDisplayModel[];
  sourceToDisplayIndex: number[] | null;
  tocAcc: TocAccumulator;
  fileChangeAcc: FileChangeAccumulator;
  anchorSummary: FileChangeSummary;
  parentModel: SessionDetailDisplayModel | null;
  appendedFromDisplayIndex: number;
}

interface SelectionInternalState {
  model: SessionDetailDisplayModel;
  locale: Locale;
  selectedFilters: Set<string>;
  messages: FilteredSessionMessage[];
  visibleUnitCount: number;
  timelineEntries: SessionTimelineEntry[];
}

const displayModelStates = new WeakMap<SessionDetailDisplayModel, DisplayModelInternalState>();
const selectionStates = new WeakMap<SessionDetailSelection, SelectionInternalState>();

function attachTimelineAnchors(blocks: MessageBlock[], messageIndex: number): MessageBlock[] {
  let toolIndex = 0;
  return blocks.map((block, blockIndex) => {
    if (block.type !== "tool")
      return { ...block, anchorIds: [buildBlockTimelineAnchorId(messageIndex, blockIndex)] };
    const anchorIds = block.parts.map(() => buildToolAnchorId(messageIndex, toolIndex++));
    return { ...block, anchorIds };
  });
}

function buildMessageDisplayModels(
  messages: Message[],
  startIndex = 0,
  sourceToDisplayIndex?: number[],
): MessageDisplayModel[] {
  const models: MessageDisplayModel[] = [];

  for (let i = 0; i < messages.length; i += 1) {
    const msg = messages[i]!;
    const blocks = buildMessageBlocks(msg.parts);
    if (blocks.length === 0) {
      sourceToDisplayIndex?.push(-1);
      continue;
    }

    const index = startIndex + models.length;
    sourceToDisplayIndex?.push(index);
    models.push({ msg, blocks: attachTimelineAnchors(blocks, index), index });
  }

  return models;
}

function binarySearchListIndex(
  messages: readonly FilteredSessionMessage[],
  targetMessageIndex: number,
): number | undefined {
  let lo = 0;
  let hi = messages.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const current = messages[mid]!.index;
    if (current === targetMessageIndex) return mid;
    if (current < targetMessageIndex) lo = mid + 1;
    else hi = mid - 1;
  }
  return undefined;
}

function sameFilterMembership(
  keys: ReadonlySet<string>,
  prevSelected: ReadonlySet<string>,
  nextSelected: ReadonlySet<string>,
): boolean {
  for (const key of keys) {
    if (prevSelected.has(key) !== nextSelected.has(key)) return false;
  }
  return true;
}

function isTailAppend(prevMessages: Message[], nextMessages: Message[]): boolean {
  const prevLen = prevMessages.length;
  if (prevLen === 0 || nextMessages.length < prevLen) return false;
  for (let i = 0; i < prevLen; i += 1) {
    if (nextMessages[i] !== prevMessages[i]) return false;
  }
  return true;
}

function resolveAnchorInDisplayModel(
  model: MessageDisplayModel,
  sourceParts: ReadonlySet<Message["parts"][number]>,
): { anchorId: string; messageIndex: number } | undefined {
  const { msg, blocks, index } = model;
  for (let blockIndex = 0; blockIndex < blocks.length; blockIndex += 1) {
    const block = blocks[blockIndex]!;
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
  return undefined;
}

export function buildSessionDetailDisplayModel({
  messages,
  agentName,
  fileActivity,
  messageOffset = 0,
  previous,
}: {
  messages: Message[];
  agentName: string;
  fileActivity?: SessionFileActivity[];
  messageOffset?: number;
  previous?: SessionDetailDisplayModel;
}): SessionDetailDisplayModel {
  const locale = getLocale();
  const isCursor = agentName.toLowerCase() === "cursor";
  const prevState = previous ? displayModelStates.get(previous) : undefined;
  const canAppend =
    prevState !== undefined &&
    prevState.agentName === agentName &&
    prevState.messageOffset === messageOffset &&
    prevState.locale === locale &&
    isTailAppend(prevState.sourceMessages, messages) &&
    !(
      isCursor &&
      messages.length > prevState.sourceMessages.length &&
      messages[prevState.sourceMessages.length]!.role === "tool"
    );

  if (
    canAppend &&
    messages.length === prevState.sourceMessages.length &&
    fileActivity === prevState.fileActivity
  ) {
    return previous!;
  }

  let displayMessages: MessageDisplayModel[];
  let sourceToDisplayIndex: number[] | null;
  let tocAcc: TocAccumulator;
  let fileChangeAcc: FileChangeAccumulator;
  let anchorSummary: FileChangeSummary;
  let parentModel: SessionDetailDisplayModel | null = null;
  let appendedFromDisplayIndex = 0;

  if (canAppend) {
    const prevLen = prevState.sourceMessages.length;
    const tailSource = messages.slice(prevLen);
    const tailNormalized = isCursor
      ? normalizeMessagesForDisplay(tailSource, agentName)
      : tailSource;
    sourceToDisplayIndex = prevState.sourceToDisplayIndex
      ? prevState.sourceToDisplayIndex.slice()
      : null;
    appendedFromDisplayIndex = prevState.displayMessages.length;
    const appendedDisplay = buildMessageDisplayModels(
      tailNormalized,
      appendedFromDisplayIndex,
      sourceToDisplayIndex ?? undefined,
    );
    displayMessages =
      appendedDisplay.length > 0
        ? [...prevState.displayMessages, ...appendedDisplay]
        : prevState.displayMessages;
    tocAcc = cloneTocAccumulator(prevState.tocAcc);
    if (appendedDisplay.length > 0) accumulateTocMessages(tocAcc, appendedDisplay);
    fileChangeAcc = cloneFileChangeAccumulator(prevState.fileChangeAcc);
    if (appendedDisplay.length > 0) {
      accumulateFileChanges(fileChangeAcc, appendedDisplay, true);
      anchorSummary = finalizeFileChangeSummary(fileChangeAcc);
    } else {
      anchorSummary = prevState.anchorSummary;
    }
    parentModel = previous!;
  } else {
    const normalized = isCursor ? normalizeMessagesForDisplay(messages, agentName) : messages;
    sourceToDisplayIndex = isCursor ? null : [];
    displayMessages = buildMessageDisplayModels(normalized, 0, sourceToDisplayIndex ?? undefined);
    tocAcc = createTocAccumulator();
    accumulateTocMessages(tocAcc, displayMessages);
    fileChangeAcc = createFileChangeAccumulator();
    accumulateFileChanges(fileChangeAcc, displayMessages, false);
    anchorSummary = finalizeFileChangeSummary(fileChangeAcc);
  }

  const toc = finalizeToc(tocAcc);
  const fileChangeSummary = buildFileChangeSummaryFromActivity(fileActivity, anchorSummary);

  const model: SessionDetailDisplayModel = {
    messages: displayMessages,
    toc,
    fileChangeSummary,
    select(selectedFilters, previousSelection) {
      const currentLocale = getLocale();
      const prevSel = previousSelection ? selectionStates.get(previousSelection) : undefined;
      if (
        prevSel !== undefined &&
        prevSel.locale === currentLocale &&
        prevSel.model === model &&
        sameFilterMembership(toc.filterIds, prevSel.selectedFilters, selectedFilters)
      ) {
        return previousSelection!;
      }
      if (
        prevSel !== undefined &&
        prevSel.locale === currentLocale &&
        prevSel.model === parentModel &&
        sameFilterMembership(prevSel.model.toc.filterIds, prevSel.selectedFilters, selectedFilters)
      ) {
        const tailDisplay = displayMessages.slice(appendedFromDisplayIndex);
        const tailFiltered = filterSessionMessages(tailDisplay, selectedFilters);
        const tailTimeline = buildSessionTimelineEntries(tailFiltered.messages);
        const filteredMessages =
          tailFiltered.messages.length > 0
            ? [...prevSel.messages, ...tailFiltered.messages]
            : prevSel.messages;
        const timelineEntries =
          tailTimeline.length > 0
            ? [...prevSel.timelineEntries, ...tailTimeline]
            : prevSel.timelineEntries;
        const visibleUnitCount = prevSel.visibleUnitCount + tailFiltered.visibleUnitCount;
        const selection: SessionDetailSelection = {
          messages: filteredMessages,
          visibleUnitCount,
          timelineEntries,
          resolveListIndex(messageIndex) {
            return binarySearchListIndex(filteredMessages, messageIndex);
          },
        };
        selectionStates.set(selection, {
          model,
          locale: currentLocale,
          selectedFilters: new Set(selectedFilters),
          messages: filteredMessages,
          visibleUnitCount,
          timelineEntries,
        });
        return selection;
      }

      const { messages: filteredMessages, visibleUnitCount } = filterSessionMessages(
        displayMessages,
        selectedFilters,
      );
      const timelineEntries = buildSessionTimelineEntries(filteredMessages);
      const selection: SessionDetailSelection = {
        messages: filteredMessages,
        visibleUnitCount,
        timelineEntries,
        resolveListIndex(messageIndex) {
          return binarySearchListIndex(filteredMessages, messageIndex);
        },
      };
      selectionStates.set(selection, {
        model,
        locale: currentLocale,
        selectedFilters: new Set(selectedFilters),
        messages: filteredMessages,
        visibleUnitCount,
        timelineEntries,
      });
      return selection;
    },
    resolveSourceMessageAnchor(sourceIndex) {
      const localIndex = sourceIndex - messageOffset;
      if (localIndex < 0 || localIndex >= messages.length) return;
      const source = messages[localIndex];
      if (!source) return;
      const sourceParts = new Set(source.parts);
      if (sourceToDisplayIndex) {
        const displayIdx = sourceToDisplayIndex[localIndex];
        if (displayIdx === undefined || displayIdx < 0) return;
        const direct = displayMessages[displayIdx];
        if (direct) return resolveAnchorInDisplayModel(direct, sourceParts);
        return;
      }
      // Cursor tool messages share their parts with the preceding assistant row.
      for (const entry of displayMessages) {
        const found = resolveAnchorInDisplayModel(entry, sourceParts);
        if (found) return found;
      }
    },
    resolveMessageIndex(anchorId) {
      return resolveFileChangeAnchorMessageIndex(fileChangeAcc, anchorId);
    },
  };

  displayModelStates.set(model, {
    sourceMessages: messages,
    agentName,
    fileActivity,
    messageOffset,
    locale,
    isCursor,
    displayMessages,
    sourceToDisplayIndex,
    tocAcc,
    fileChangeAcc,
    anchorSummary,
    parentModel,
    appendedFromDisplayIndex,
  });

  return model;
}
