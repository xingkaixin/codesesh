import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { renderHighlightedText } from "../HighlightedText";
import type { ScrollTrackOverlayContext } from "../ui/scroll-area";
import { getElementTop } from "./scroll-behavior";
import type { LoadedSessionFindMatch, SessionFindBlockKind } from "./session-find";
import { buildMessageTimelineAnchorId } from "./timeline";
import type { TimelineAnchorRegistry } from "./TimelineAnchorRegistry";
import type { FilteredSessionMessage } from "./toc";

const DOCK_RADIUS_PX = 100;
const DOCK_MIN_WIDTH_PX = 6;
const DOCK_EXTRA_WIDTH_PX = 20;
const DOCK_EXPONENT = 1.6;
const SMOOTH_JUMP_MS = 420;

export interface UserTurnLandmark {
  anchorId: string;
  displayMessageIndex: number;
  listIndex: number;
  question: string;
  reply: string;
  toolCount: number;
  toolNames: string[];
}

function collapseText(raw: string, maxChars: number): string {
  const clean = raw.replace(/\s+/g, " ").trim();
  if (!clean) return "";
  if (clean.length <= maxChars) return clean;
  const cut = clean.slice(0, maxChars);
  const lastSpace = cut.lastIndexOf(" ");
  const trimmed = lastSpace > maxChars * 0.6 ? cut.slice(0, lastSpace) : cut;
  return `${trimmed.trimEnd()}…`;
}

function extractFirstTextBlock(
  entry: FilteredSessionMessage,
  predicate: (blockType: FilteredSessionMessage["blocks"][number]["type"]) => boolean,
): string {
  for (const block of entry.blocks) {
    if (block.type === "tool" || !predicate(block.type)) continue;
    const joined = block.parts
      .map((part) => part.text ?? "")
      .join(" ")
      .trim();
    if (joined) return joined;
  }
  return "";
}

export function extractUserTurnLandmarks(messages: FilteredSessionMessage[]): UserTurnLandmark[] {
  const landmarks: UserTurnLandmark[] = [];

  for (let i = 0; i < messages.length; i += 1) {
    const entry = messages[i]!;
    if (entry.msg.role !== "user") continue;

    const question = collapseText(
      extractFirstTextBlock(entry, () => true),
      140,
    );
    let reply = "";
    let toolCount = 0;
    const toolNameSet = new Set<string>();

    for (let j = i + 1; j < messages.length; j += 1) {
      const next = messages[j]!;
      if (next.msg.role === "user") break;

      if (!reply) {
        const text = extractFirstTextBlock(
          next,
          (blockType) => blockType !== "reasoning" && blockType !== "plan",
        );
        if (text) reply = collapseText(text, 160);
      }

      for (const block of next.blocks) {
        if (block.type !== "tool") continue;
        toolCount += block.parts.length;
        for (const part of block.parts) {
          const name = (part.tool || part.title || "").trim();
          if (name && toolNameSet.size < 2) {
            toolNameSet.add(name.replace(/^tool:\s*/i, ""));
          }
        }
      }
    }

    landmarks.push({
      anchorId: buildMessageTimelineAnchorId(entry.index),
      displayMessageIndex: entry.index,
      listIndex: i,
      question,
      reply,
      toolCount,
      toolNames: [...toolNameSet],
    });
  }

  return landmarks;
}

const BLOCK_KIND_LABELS: Record<SessionFindBlockKind, string> = {
  user: "User",
  agent: "Agent",
  thinking: "Thinking",
  plan: "Plan",
  tool: "Tool",
};

function clampRatio(ratio: number): number {
  return Math.min(0.985, Math.max(0.015, ratio));
}

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function animateViewportScrollTo(
  viewport: HTMLElement,
  targetTop: number,
  frameRef: { current: number },
): void {
  window.cancelAnimationFrame(frameRef.current);
  const maxScroll = Math.max(0, viewport.scrollHeight - viewport.clientHeight);
  const clamped = Math.max(0, Math.min(maxScroll, targetTop));
  if (prefersReducedMotion()) {
    viewport.scrollTop = clamped;
    return;
  }
  const start = viewport.scrollTop;
  if (Math.abs(clamped - start) < 1) return;
  const startedAt = performance.now();
  const step = (now: number) => {
    const progress = Math.min(1, (now - startedAt) / SMOOTH_JUMP_MS);
    const eased = 1 - Math.pow(1 - progress, 3);
    viewport.scrollTop = start + (clamped - start) * eased;
    if (progress < 1) {
      frameRef.current = window.requestAnimationFrame(step);
    }
  };
  frameRef.current = window.requestAnimationFrame(step);
}

type HoverTarget =
  | { kind: "match"; index: number; y: number }
  | { kind: "unpaged"; y: number }
  | { kind: "turn"; index: number; y: number }
  | null;

export interface SessionScrollTrackOverlayProps {
  context: ScrollTrackOverlayContext;
  filteredMessages: FilteredSessionMessage[];
  anchorRegistry: TimelineAnchorRegistry;
  findOpen: boolean;
  findQuery: string;
  loadedMatches: LoadedSessionFindMatch[];
  activeFindIndex: number;
  unpagedMatchCount: number;
  onSelectFindMatch: (index: number) => void;
  onJumpToTurn: (anchorId: string, displayMessageIndex: number) => void;
}

export function SessionScrollTrackOverlay({
  context,
  filteredMessages,
  anchorRegistry,
  findOpen,
  findQuery,
  loadedMatches,
  activeFindIndex,
  unpagedMatchCount,
  onSelectFindMatch,
  onJumpToTurn,
}: SessionScrollTrackOverlayProps) {
  useLocale();

  const { viewport, trackHeight, scrollTop, scrollHeight, clientHeight, zoneHovered, dragging } =
    context;
  const pointerY = context.pointerY;

  const [hoveredTarget, setHoveredTarget] = useState<HoverTarget>(null);
  const [measuredRatios, setMeasuredRatios] = useState<ReadonlyMap<string, number>>(
    () => new Map(),
  );
  const jumpFrameRef = useRef(0);

  useEffect(() => {
    const frame = jumpFrameRef;
    return () => window.cancelAnimationFrame(frame.current);
  }, []);

  const showSearchMarks = findOpen && findQuery.trim().length > 0;
  const landmarks = useMemo(() => extractUserTurnLandmarks(filteredMessages), [filteredMessages]);
  const showTurnTicks = landmarks.length >= 2;

  const listIndexByDisplayIndex = useMemo(() => {
    const map = new Map<number, number>();
    for (let i = 0; i < filteredMessages.length; i += 1) {
      map.set(filteredMessages[i]!.index, i);
    }
    return map;
  }, [filteredMessages]);

  useLayoutEffect(() => {
    if (!viewport || scrollHeight <= 0 || trackHeight <= 0) return;
    if (!showSearchMarks && !showTurnTicks) return;

    const frame = window.requestAnimationFrame(() => {
      const next = new Map<string, number>();
      const total = Math.max(1, scrollHeight);

      if (showSearchMarks) {
        for (const match of loadedMatches) {
          if (next.has(match.anchorId)) continue;
          const el = anchorRegistry.get(match.anchorId);
          if (el) {
            next.set(match.anchorId, clampRatio(getElementTop(viewport, el) / total));
          }
        }
      }

      if (showTurnTicks) {
        for (const turn of landmarks) {
          if (next.has(turn.anchorId)) continue;
          const el = anchorRegistry.get(turn.anchorId);
          if (el) {
            next.set(turn.anchorId, clampRatio(getElementTop(viewport, el) / total));
          }
        }
      }

      setMeasuredRatios((prev) => {
        if (prev.size === next.size) {
          let unchanged = true;
          for (const [key, value] of next) {
            const oldValue = prev.get(key);
            if (oldValue === undefined || Math.abs(oldValue - value) > 0.002) {
              unchanged = false;
              break;
            }
          }
          if (unchanged) return prev;
        }
        return next;
      });
    });

    return () => window.cancelAnimationFrame(frame);
  }, [
    anchorRegistry,
    landmarks,
    loadedMatches,
    scrollHeight,
    showSearchMarks,
    showTurnTicks,
    trackHeight,
    viewport,
  ]);

  if (trackHeight <= 0 || (!showSearchMarks && !showTurnTicks)) return null;

  const totalMessages = Math.max(1, filteredMessages.length);

  const resolveMatchY = (match: LoadedSessionFindMatch): number => {
    const measured = measuredRatios.get(match.anchorId);
    if (measured !== undefined) return measured * trackHeight;
    const listIndex = listIndexByDisplayIndex.get(match.displayMessageIndex) ?? 0;
    return clampRatio((listIndex + 0.5) / totalMessages) * trackHeight;
  };

  const resolveTurnY = (turn: UserTurnLandmark): number => {
    const measured = measuredRatios.get(turn.anchorId);
    if (measured !== undefined) return measured * trackHeight;
    return clampRatio((turn.listIndex + 0.5) / totalMessages) * trackHeight;
  };

  const turnYs = showTurnTicks ? landmarks.map((turn) => resolveTurnY(turn)) : [];
  const thresholdRatio = scrollHeight > 0 ? (scrollTop + clientHeight * 0.3) / scrollHeight : 0;
  const thresholdY = thresholdRatio * trackHeight;

  let activeTurnIndex = -1;
  for (let i = 0; i < turnYs.length; i += 1) {
    if (turnYs[i]! <= thresholdY + 4) {
      activeTurnIndex = i;
    } else {
      break;
    }
  }
  if (activeTurnIndex < 0 && turnYs.length > 0) activeTurnIndex = 0;

  const ticksRevealed = zoneHovered || dragging;
  const activeHover = zoneHovered ? hoveredTarget : null;

  const handleMatchClick = (index: number, match: LoadedSessionFindMatch) => {
    onSelectFindMatch(index);
    if (!viewport) return;
    const el = anchorRegistry.get(match.anchorId);
    if (el) {
      const targetTop = getElementTop(viewport, el) - viewport.clientHeight * 0.35;
      animateViewportScrollTo(viewport, targetTop, jumpFrameRef);
    }
  };

  const handleTurnClick = (turn: UserTurnLandmark) => {
    if (viewport) {
      const el = anchorRegistry.get(turn.anchorId);
      if (el) {
        const stickyBar = viewport.querySelector<HTMLElement>("[data-session-sticky-bar]");
        const stickyOffset = stickyBar ? stickyBar.offsetHeight : 0;
        const targetTop = getElementTop(viewport, el) - stickyOffset - 24;
        animateViewportScrollTo(viewport, targetTop, jumpFrameRef);
        return;
      }
    }
    onJumpToTurn(turn.anchorId, turn.displayMessageIndex);
  };

  const clampedCardY = activeHover ? Math.max(58, Math.min(trackHeight - 58, activeHover.y)) : 0;

  const hoveredMatch = activeHover?.kind === "match" ? loadedMatches[activeHover.index] : undefined;
  const hoveredTurn = activeHover?.kind === "turn" ? landmarks[activeHover.index] : undefined;

  return (
    <div className="cs-sb-track-overlay">
      {showTurnTicks
        ? landmarks.map((turn, index) => {
            const y = turnYs[index]!;
            const isActive = index === activeTurnIndex;
            const isHovered = activeHover?.kind === "turn" && activeHover.index === index;
            const k =
              pointerY === null ? 0 : Math.max(0, 1 - Math.abs(pointerY - y) / DOCK_RADIUS_PX);
            const width =
              pointerY === null
                ? 8
                : DOCK_MIN_WIDTH_PX + DOCK_EXTRA_WIDTH_PX * Math.pow(k, DOCK_EXPONENT);

            return (
              <button
                key={turn.anchorId}
                type="button"
                tabIndex={-1}
                data-active={isActive ? "true" : undefined}
                data-hovered={isHovered ? "true" : undefined}
                className={`cs-sb-track-tick${ticksRevealed ? " is-revealed" : ""}`}
                style={{
                  top: `${y.toFixed(1)}px`,
                  transitionDelay: ticksRevealed ? `${Math.min(index, 12) * 30}ms` : "0ms",
                }}
                onPointerEnter={() => setHoveredTarget({ kind: "turn", index, y })}
                onPointerLeave={() =>
                  setHoveredTarget((prev) =>
                    prev?.kind === "turn" && prev.index === index ? null : prev,
                  )
                }
                onClick={(event) => {
                  event.stopPropagation();
                  handleTurnClick(turn);
                }}
              >
                <span className="cs-sb-track-tick-bar" style={{ width: `${width.toFixed(1)}px` }} />
              </button>
            );
          })
        : null}

      {showSearchMarks
        ? loadedMatches.map((match, index) => {
            const y = resolveMatchY(match);
            const isActive = index === activeFindIndex;
            const isHovered = activeHover?.kind === "match" && activeHover.index === index;

            return (
              <button
                key={`${match.anchorId}:${index}`}
                type="button"
                tabIndex={-1}
                data-active={isActive ? "true" : undefined}
                data-hovered={isHovered ? "true" : undefined}
                className="cs-sb-track-mark"
                style={{ top: `${y.toFixed(1)}px` }}
                onPointerEnter={() => setHoveredTarget({ kind: "match", index, y })}
                onPointerLeave={() =>
                  setHoveredTarget((prev) =>
                    prev?.kind === "match" && prev.index === index ? null : prev,
                  )
                }
                onClick={(event) => {
                  event.stopPropagation();
                  handleMatchClick(index, match);
                }}
              >
                <span className="cs-sb-track-mark-pill" />
              </button>
            );
          })
        : null}

      {showSearchMarks && unpagedMatchCount > 0 ? (
        <button
          type="button"
          tabIndex={-1}
          data-hovered={activeHover?.kind === "unpaged" ? "true" : undefined}
          className="cs-sb-track-mark"
          style={{ top: `${Math.max(8, trackHeight - 8).toFixed(1)}px` }}
          onPointerEnter={() =>
            setHoveredTarget({ kind: "unpaged", y: Math.max(8, trackHeight - 8) })
          }
          onPointerLeave={() =>
            setHoveredTarget((prev) => (prev?.kind === "unpaged" ? null : prev))
          }
          onClick={(event) => {
            event.stopPropagation();
            onSelectFindMatch(loadedMatches.length);
          }}
        >
          <span className="cs-sb-track-mark-unpaged" />
        </button>
      ) : null}

      {hoveredMatch ? (
        <div className="cs-sb-hover-card" style={{ top: `${clampedCardY.toFixed(1)}px` }}>
          <div className="mb-1 flex items-center gap-1.5">
            <span className="console-mono inline-flex items-center rounded-sm bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--console-text-secondary)]">
              {t(BLOCK_KIND_LABELS[hoveredMatch.blockKind])}
            </span>
          </div>
          <p className="line-clamp-3 text-xs leading-relaxed break-words text-[var(--console-text)]">
            {renderHighlightedText(hoveredMatch.snippet, findQuery)}
          </p>
        </div>
      ) : activeHover?.kind === "unpaged" ? (
        <div className="cs-sb-hover-card" style={{ top: `${clampedCardY.toFixed(1)}px` }}>
          <p className="text-xs leading-relaxed text-[var(--console-text-secondary)]">
            {t("{0} more matches in unloaded pages", [unpagedMatchCount])}
          </p>
        </div>
      ) : hoveredTurn ? (
        <div className="cs-sb-hover-card" style={{ top: `${clampedCardY.toFixed(1)}px` }}>
          <p className="line-clamp-2 text-xs leading-snug font-semibold break-words text-[var(--console-text)]">
            {hoveredTurn.question || t("User message")}
          </p>
          {hoveredTurn.reply ? (
            <p className="mt-1 line-clamp-2 text-[11px] leading-relaxed break-words text-[var(--console-muted)]">
              {hoveredTurn.reply}
            </p>
          ) : null}
          {hoveredTurn.toolCount > 0 ? (
            <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
              <span className="console-mono inline-flex items-center rounded-sm bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--console-text-secondary)]">
                {t("{0} tool calls", [hoveredTurn.toolCount])}
              </span>
              {hoveredTurn.toolNames.length > 0 ? (
                <span className="console-mono truncate text-[10px] text-[var(--console-muted)]">
                  {hoveredTurn.toolNames.join(" · ")}
                </span>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
