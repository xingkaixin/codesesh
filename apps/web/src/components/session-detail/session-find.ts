import {
  buildHighlightPattern,
  isTextContentBlock,
  matchesHighlightPattern,
} from "../../lib/search-highlight";
import {
  buildPlanItemKey,
  buildReasoningItemKey,
  buildToolItemKey,
  type MessageMatchedCollapsibleKeys,
} from "./ExpandedItemsRegistry";
import { buildBlockTimelineAnchorId, buildMessageTimelineAnchorId } from "./timeline";
import type { FilteredSessionMessage } from "./toc";

export interface LoadedSessionFindMatch {
  kind: "loaded";
  displayMessageIndex: number;
  anchorId: string;
}

export interface UnpagedSessionFindMatch {
  kind: "unpaged";
  sourceMessageIndex: number;
}

export type SessionFindMatch = LoadedSessionFindMatch | UnpagedSessionFindMatch;

export interface LoadedSessionFindScanResult {
  matches: LoadedSessionFindMatch[];
  matchedCollapsibleKeysByMessage: MessageMatchedCollapsibleKeys[];
}

interface ParsedSessionFindQuery {
  terms: string[];
  any: boolean;
  pattern: RegExp | null;
}

interface ToolPayloadMatchState {
  valueMatched: boolean;
  keyMatched: boolean;
}

function parseSessionFindQuery(query: string): ParsedSessionFindQuery {
  const normalized = query.trim();
  if (!normalized) return { terms: [], any: false, pattern: null };

  const rawTokens = normalized.match(/"[^"]+"|\S+/g) ?? [];
  const any = rawTokens.some((token) => /^OR$/i.test(token));
  const terms = Array.from(
    new Set(
      rawTokens
        .filter((token) => !/^OR$/i.test(token))
        .map((token) => token.replace(/^"|"$/g, "").trim().toLowerCase())
        .filter(Boolean),
    ),
  );

  return {
    terms,
    any,
    pattern: buildHighlightPattern(normalized),
  };
}

function collectToolValueTextAndMatch(
  value: unknown,
  out: string[],
  pattern: RegExp | null,
  matchState: ToolPayloadMatchState,
  depth = 0,
): void {
  if (value == null || depth > 8) return;
  if (typeof value === "string") {
    if (!value) return;
    out.push(value);
    if (!matchState.valueMatched && matchesHighlightPattern(value, pattern)) {
      matchState.valueMatched = true;
    }
    return;
  }
  if (typeof value === "number" || typeof value === "boolean") {
    const text = String(value);
    out.push(text);
    if (!matchState.valueMatched && matchesHighlightPattern(text, pattern)) {
      matchState.valueMatched = true;
    }
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      collectToolValueTextAndMatch(item, out, pattern, matchState, depth + 1);
    }
    return;
  }
  if (typeof value === "object") {
    if (isTextContentBlock(value)) {
      if (!value.text) return;
      out.push(value.text);
      if (!matchState.valueMatched && matchesHighlightPattern(value.text, pattern)) {
        matchState.valueMatched = true;
      }
      return;
    }
    for (const [key, nested] of Object.entries(value)) {
      if (
        !matchState.valueMatched &&
        !matchState.keyMatched &&
        matchesHighlightPattern(key, pattern)
      ) {
        matchState.keyMatched = true;
      }
      collectToolValueTextAndMatch(nested, out, pattern, matchState, depth + 1);
    }
  }
}

function matchesParsedQuery(text: string, parsed: ParsedSessionFindQuery): boolean {
  if (parsed.terms.length === 0 || !text) return false;
  const lower = text.toLowerCase();
  return parsed.any
    ? parsed.terms.some((term) => lower.includes(term))
    : parsed.terms.every((term) => lower.includes(term));
}

export function scanLoadedSessionFind(
  messages: FilteredSessionMessage[],
  query: string,
): LoadedSessionFindScanResult {
  const parsed = parseSessionFindQuery(query);
  if (parsed.terms.length === 0) {
    return { matches: [], matchedCollapsibleKeysByMessage: [] };
  }

  const matches: LoadedSessionFindMatch[] = [];
  const matchedCollapsibleKeysByMessage: MessageMatchedCollapsibleKeys[] = [];

  for (const { msg, blocks, index: displayMessageIndex } of messages) {
    const isUser = msg.role === "user";
    const userAnchorId = isUser ? buildMessageTimelineAnchorId(displayMessageIndex) : undefined;
    const messageSegments: string[] = [];
    const messageCollapsibleKeys: string[] = [];
    let firstAnchorId: string | undefined = userAnchorId;
    let matchedAnchorId: string | undefined;

    for (let blockIndex = 0; blockIndex < blocks.length; blockIndex += 1) {
      const block = blocks[blockIndex]!;
      const defaultBlockAnchorId = buildBlockTimelineAnchorId(displayMessageIndex, blockIndex);
      const blockAnchorId = userAnchorId ?? defaultBlockAnchorId;
      if (!firstAnchorId) firstAnchorId = blockAnchorId;

      if (block.type === "tool") {
        for (let partIndex = 0; partIndex < block.parts.length; partIndex += 1) {
          const tool = block.parts[partIndex]!;
          const partSegments: string[] = [];
          let headerMatched = false;
          if (tool.tool) {
            partSegments.push(tool.tool);
            if (!matchedAnchorId && matchesHighlightPattern(tool.tool, parsed.pattern)) {
              headerMatched = true;
            }
          }
          if (tool.title) {
            partSegments.push(tool.title);
            if (
              !matchedAnchorId &&
              !headerMatched &&
              matchesHighlightPattern(tool.title, parsed.pattern)
            ) {
              headerMatched = true;
            }
          }
          const payloadMatch: ToolPayloadMatchState = { valueMatched: false, keyMatched: false };
          collectToolValueTextAndMatch(
            tool.state.input,
            partSegments,
            parsed.pattern,
            payloadMatch,
          );
          collectToolValueTextAndMatch(
            tool.state.output,
            partSegments,
            parsed.pattern,
            payloadMatch,
          );
          collectToolValueTextAndMatch(
            tool.state.error,
            partSegments,
            parsed.pattern,
            payloadMatch,
          );
          collectToolValueTextAndMatch(
            tool.state.metadata,
            partSegments,
            parsed.pattern,
            payloadMatch,
          );

          if (payloadMatch.valueMatched || payloadMatch.keyMatched) {
            messageCollapsibleKeys.push(
              buildToolItemKey(
                block.anchorIds?.[partIndex],
                displayMessageIndex,
                blockIndex,
                partIndex,
              ),
            );
          }

          if (partSegments.length > 0) {
            messageSegments.push(partSegments.join("\n"));
            if (!matchedAnchorId && (headerMatched || payloadMatch.valueMatched)) {
              matchedAnchorId = userAnchorId ?? block.anchorIds?.[partIndex] ?? blockAnchorId;
            }
          }
        }
      } else {
        const blockSegments: string[] = [];
        const collapsibleAnchorId = block.anchorIds?.[0] ?? defaultBlockAnchorId;
        let reasoningMatched = false;
        let blockMatched = false;

        for (let partIndex = 0; partIndex < block.parts.length; partIndex += 1) {
          const part = block.parts[partIndex]!;
          if (!part.text) continue;
          blockSegments.push(part.text);

          const needHighlightCheck =
            block.type === "plan" ||
            (block.type === "reasoning" && !reasoningMatched) ||
            (!matchedAnchorId && !blockMatched);

          if (needHighlightCheck && matchesHighlightPattern(part.text, parsed.pattern)) {
            blockMatched = true;
            if (block.type === "reasoning") {
              reasoningMatched = true;
            } else if (block.type === "plan") {
              messageCollapsibleKeys.push(buildPlanItemKey(collapsibleAnchorId, partIndex));
            }
          }
        }

        if (reasoningMatched) {
          messageCollapsibleKeys.push(buildReasoningItemKey(collapsibleAnchorId));
        }

        if (blockSegments.length > 0) {
          messageSegments.push(blockSegments.join("\n"));
          if (!matchedAnchorId && blockMatched) {
            matchedAnchorId = blockAnchorId;
          }
        }
      }
    }

    if (messageCollapsibleKeys.length > 0) {
      matchedCollapsibleKeysByMessage.push({
        displayMessageIndex,
        keys: messageCollapsibleKeys,
      });
    }

    if (messageSegments.length === 0) continue;
    if (!matchesParsedQuery(messageSegments.join("\n"), parsed)) continue;

    const anchorId = matchedAnchorId ?? firstAnchorId;
    if (anchorId) {
      matches.push({ kind: "loaded", displayMessageIndex, anchorId });
    }
  }

  return { matches, matchedCollapsibleKeysByMessage };
}

export function collectLoadedSessionFindMatches(
  messages: FilteredSessionMessage[],
  query: string,
): LoadedSessionFindMatch[] {
  return scanLoadedSessionFind(messages, query).matches;
}
