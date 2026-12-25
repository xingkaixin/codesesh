import {
  buildHighlightPattern,
  isTextContentBlock,
  matchesHighlightPattern,
} from "../../lib/search-highlight";
import { buildPlanItemKey, buildReasoningItemKey, buildToolItemKey } from "./ExpandedItemsRegistry";
import { buildBlockTimelineAnchorId, buildMessageTimelineAnchorId } from "./timeline";
import type { FilteredSessionMessage } from "./toc";

export type SessionFindBlockKind = "user" | "agent" | "thinking" | "plan" | "tool";

export interface LoadedSessionFindMatch {
  kind: "loaded";
  displayMessageIndex: number;
  anchorId: string;
  blockKind: SessionFindBlockKind;
  snippet: string;
}

export interface UnpagedSessionFindMatch {
  kind: "unpaged";
  sourceMessageIndex: number;
}

export type SessionFindMatch = LoadedSessionFindMatch | UnpagedSessionFindMatch;

export interface LoadedSessionFindResult {
  matches: LoadedSessionFindMatch[];
  matchedCollapsibleKeysByMessage: ReadonlyMap<number, string[]>;
}

const SNIPPET_BEFORE_CHARS = 30;
const SNIPPET_AFTER_CHARS = 44;
const SNIPPET_SLICE_PADDING = 200;
const MAX_NON_TARGET_AUTO_EXPAND = 20;

function escapeTermRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function collapseBoundedHead(text: string): string {
  const maxTotal = SNIPPET_BEFORE_CHARS + SNIPPET_AFTER_CHARS;
  const slice = text.slice(0, maxTotal * 4);
  const collapsed = slice.replace(/\s+/g, " ").trim();
  if (!collapsed) return "";
  if (collapsed.length > maxTotal || slice.length < text.length) {
    return `${collapsed.slice(0, maxTotal).trimEnd()}…`;
  }
  return collapsed;
}

export function extractMatchSnippet(text: string, pattern: RegExp | null): string {
  if (!text) return "";
  if (!pattern) return collapseBoundedHead(text);

  const probe = new RegExp(pattern.source, pattern.flags.replace("g", ""));
  const rawHit = probe.exec(text);
  if (!rawHit || rawHit.index == null) {
    return collapseBoundedHead(text);
  }

  // Slice around the first match before collapsing whitespace so multi-MB tool outputs
  // never allocate a full normalized copy just to build an ~80-character preview.
  const rawStart = Math.max(0, rawHit.index - SNIPPET_SLICE_PADDING);
  const rawEnd = Math.min(text.length, rawHit.index + rawHit[0].length + SNIPPET_SLICE_PADDING);
  const clipped = text.slice(rawStart, rawEnd);
  const collapsed = clipped.replace(/\s+/g, " ").trim();
  if (!collapsed) return "";

  const hit = probe.exec(collapsed);
  if (!hit || hit.index == null) {
    return collapseBoundedHead(collapsed);
  }

  const matchStart = hit.index;
  const matchEnd = matchStart + hit[0].length;
  let start = Math.max(0, matchStart - SNIPPET_BEFORE_CHARS);
  let end = Math.min(collapsed.length, matchEnd + SNIPPET_AFTER_CHARS);

  if (start > 0) {
    const nextSpace = collapsed.indexOf(" ", start);
    if (nextSpace !== -1 && nextSpace < matchStart && nextSpace - start <= 12) {
      start = nextSpace + 1;
    }
  }
  if (end < collapsed.length) {
    const prevSpace = collapsed.lastIndexOf(" ", end);
    if (prevSpace > matchEnd && end - prevSpace <= 12) {
      end = prevSpace;
    }
  }

  const hasLeading = start > 0 || rawStart > 0;
  const hasTrailing = end < collapsed.length || rawEnd < text.length;
  const body = collapsed.slice(start, end).trim();
  return `${hasLeading ? "…" : ""}${body}${hasTrailing ? "…" : ""}`;
}

interface ParsedSessionFindQuery {
  terms: string[];
  termPatterns: RegExp[];
  any: boolean;
  pattern: RegExp | null;
}

function parseSessionFindQuery(query: string): ParsedSessionFindQuery {
  const normalized = query.trim();
  if (!normalized) return { terms: [], termPatterns: [], any: false, pattern: null };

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
    termPatterns: terms.map((term) => new RegExp(escapeTermRegExp(term), "i")),
    any,
    pattern: buildHighlightPattern(normalized),
  };
}

function visitValueStrings(
  value: unknown,
  includeObjectKeys: boolean,
  visit: (text: string) => boolean | void,
  depth = 0,
): boolean {
  if (value == null || depth > 8) return false;
  if (typeof value === "string") {
    return Boolean(value && visit(value));
  }
  if (typeof value === "number" || typeof value === "boolean") {
    return Boolean(visit(String(value)));
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      if (visitValueStrings(item, includeObjectKeys, visit, depth + 1)) return true;
    }
    return false;
  }
  if (typeof value === "object") {
    if (isTextContentBlock(value)) {
      return Boolean(value.text && visit(value.text));
    }
    for (const [key, nested] of Object.entries(value)) {
      if (includeObjectKeys && key && visit(key)) return true;
      if (visitValueStrings(nested, includeObjectKeys, visit, depth + 1)) return true;
    }
  }
  return false;
}

function resolveBlockKind(
  isUser: boolean,
  blockType: FilteredSessionMessage["blocks"][number]["type"],
): SessionFindBlockKind {
  if (isUser) return "user";
  if (blockType === "tool") return "tool";
  if (blockType === "reasoning") return "thinking";
  if (blockType === "plan") return "plan";
  return "agent";
}

export function selectAutoExpandCollapsibleKeys(
  matchedCollapsibleKeysByMessage: ReadonlyMap<number, string[]>,
  targetDisplayMessageIndex?: number,
  allowNonTargetAutoExpand = true,
): string[] {
  if (matchedCollapsibleKeysByMessage.size === 0) return [];
  const targetKeys: string[] = [];
  const otherKeys: string[] = [];

  for (const [messageIndex, keys] of matchedCollapsibleKeysByMessage) {
    if (targetDisplayMessageIndex != null && messageIndex === targetDisplayMessageIndex) {
      targetKeys.push(...keys);
    } else if (allowNonTargetAutoExpand && otherKeys.length < MAX_NON_TARGET_AUTO_EXPAND) {
      for (const key of keys) {
        otherKeys.push(key);
        if (otherKeys.length >= MAX_NON_TARGET_AUTO_EXPAND) break;
      }
    }
  }

  return [...targetKeys, ...otherKeys];
}

export function collectLoadedSessionFindResult(
  messages: FilteredSessionMessage[],
  query: string,
): LoadedSessionFindResult {
  const parsed = parseSessionFindQuery(query);
  const matchedCollapsibleKeysByMessage = new Map<number, string[]>();
  if (parsed.terms.length === 0) {
    return { matches: [], matchedCollapsibleKeysByMessage };
  }

  const matches: LoadedSessionFindMatch[] = [];
  const singleTerm = parsed.termPatterns.length === 1;
  const termCount = parsed.termPatterns.length;

  for (const { msg, blocks, index: displayMessageIndex } of messages) {
    const isUser = msg.role === "user";
    const userAnchorId = isUser ? buildMessageTimelineAnchorId(displayMessageIndex) : undefined;
    let firstAnchorId: string | undefined = userAnchorId;
    let firstBlockKind: SessionFindBlockKind = isUser ? "user" : "agent";
    let firstText: string | undefined;
    let matchedAnchorId: string | undefined;
    let matchedBlockKind: SessionFindBlockKind | undefined;
    let matchedText: string | undefined;

    let anyTermMatched = false;
    let remainingTerms = termCount;
    const termFound = singleTerm || parsed.any ? null : new Uint8Array(termCount);
    const messageCollapsibleKeys: string[] = [];

    const checkText = (text: string): boolean => {
      if (!firstText) firstText = text;
      const highlightHit = matchesHighlightPattern(text, parsed.pattern);
      if (highlightHit) {
        anyTermMatched = true;
      }
      if (termFound && remainingTerms > 0) {
        for (let t = 0; t < termCount; t += 1) {
          if (termFound[t]) continue;
          if (parsed.termPatterns[t]!.test(text)) {
            termFound[t] = 1;
            remainingTerms -= 1;
          }
        }
      }
      return highlightHit;
    };

    const messageSatisfied = () =>
      singleTerm || parsed.any ? anyTermMatched : remainingTerms === 0;

    for (let blockIndex = 0; blockIndex < blocks.length; blockIndex += 1) {
      const block = blocks[blockIndex]!;
      const blockAnchorId =
        userAnchorId ?? buildBlockTimelineAnchorId(displayMessageIndex, blockIndex);
      const blockKind = resolveBlockKind(isUser, block.type);
      if (!firstAnchorId) {
        firstAnchorId = blockAnchorId;
        firstBlockKind = blockKind;
      }

      if (block.type === "tool") {
        for (let partIndex = 0; partIndex < block.parts.length; partIndex += 1) {
          const tool = block.parts[partIndex]!;
          let partHighlightText: string | undefined;
          let toolBodyMatched = false;

          const inspectValue = (text: string) => {
            const hit = checkText(text);
            if (hit && !partHighlightText) partHighlightText = text;
            if (hit) toolBodyMatched = true;
            // Once we've found the highlight snippet, recorded the collapsible key, and satisfied
            // every search term for this message, stop walking remaining deep fields of this tool.
            if (partHighlightText && toolBodyMatched && messageSatisfied()) {
              return true;
            }
            return false;
          };

          if (tool.tool) {
            const hit = checkText(tool.tool);
            if (hit && !partHighlightText) partHighlightText = tool.tool;
          }
          if (tool.title) {
            const hit = checkText(tool.title);
            if (hit && !partHighlightText) partHighlightText = tool.title;
          }
          const checkBodyField = (value: unknown) => {
            visitValueStrings(value, true, inspectValue);
          };
          checkBodyField(tool.state.output);
          if (!(partHighlightText && toolBodyMatched && messageSatisfied())) {
            checkBodyField(tool.state.error);
          }
          if (!(partHighlightText && toolBodyMatched && messageSatisfied())) {
            checkBodyField(tool.state.input);
          }
          if (!(partHighlightText && toolBodyMatched && messageSatisfied())) {
            checkBodyField(tool.state.metadata);
          }

          if (partHighlightText && !matchedAnchorId) {
            matchedAnchorId = userAnchorId ?? block.anchorIds?.[partIndex] ?? blockAnchorId;
            matchedBlockKind = blockKind;
            matchedText = partHighlightText;
          }
          if (toolBodyMatched) {
            messageCollapsibleKeys.push(
              buildToolItemKey(
                block.anchorIds?.[partIndex],
                displayMessageIndex,
                blockIndex,
                partIndex,
              ),
            );
          }
        }
      } else {
        const anchorId =
          block.anchorIds?.[0] ?? buildBlockTimelineAnchorId(displayMessageIndex, blockIndex);
        let reasoningMatched = false;
        for (let partIndex = 0; partIndex < block.parts.length; partIndex += 1) {
          const text = block.parts[partIndex]!.text;
          if (!text) continue;
          const hit = checkText(text);
          if (hit) {
            if (!matchedAnchorId) {
              matchedAnchorId = blockAnchorId;
              matchedBlockKind = blockKind;
              matchedText = text;
            }
            if (block.type === "reasoning") {
              reasoningMatched = true;
            } else if (block.type === "plan") {
              messageCollapsibleKeys.push(buildPlanItemKey(anchorId, partIndex));
            }
          }
        }
        if (reasoningMatched) {
          messageCollapsibleKeys.push(buildReasoningItemKey(anchorId));
        }
      }

      // If every term is matched, we have our snippet, and we've already collected plenty of
      // collapsible keys across messages, skip scanning remaining non-collapsible blocks? No —
      // target message could be any message when user navigates next/prev, so we keep scanning
      // collapsible blocks cheaply without copying strings.
    }

    if (messageCollapsibleKeys.length > 0) {
      matchedCollapsibleKeysByMessage.set(displayMessageIndex, messageCollapsibleKeys);
    }

    if (!messageSatisfied()) continue;

    const anchorId = matchedAnchorId ?? firstAnchorId;
    if (anchorId) {
      matches.push({
        kind: "loaded",
        displayMessageIndex,
        anchorId,
        blockKind: matchedBlockKind ?? firstBlockKind,
        snippet: extractMatchSnippet(matchedText ?? firstText ?? "", parsed.pattern),
      });
    }
  }

  return { matches, matchedCollapsibleKeysByMessage };
}

export function collectLoadedSessionFindMatches(
  messages: FilteredSessionMessage[],
  query: string,
): LoadedSessionFindMatch[] {
  return collectLoadedSessionFindResult(messages, query).matches;
}
