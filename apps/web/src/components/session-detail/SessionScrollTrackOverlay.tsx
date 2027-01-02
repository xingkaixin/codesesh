import {
  For,
  Match,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  onSettled,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { renderHighlightedText } from "../HighlightedText";
import type { ScrollTrackOverlayContext } from "../ui/scroll-area";
import { VIRTUALIZED_MESSAGE_THRESHOLD } from "./MessageList";
import { getElementTop } from "./scroll-behavior";
import type { LoadedSessionFindMatch, SessionFindBlockKind } from "./session-find";
import { buildMessageTimelineAnchorId } from "./timeline";
import type { TimelineAnchorRegistry } from "./TimelineAnchorRegistry";
import type { FilteredSessionMessage } from "./toc";

const DOCK_RADIUS_PX = 100;
const DOCK_MIN_WIDTH_PX = 6;
const DOCK_EXTRA_WIDTH_PX = 20;
const DOCK_EXPONENT = 1.6;
const DOCK_REST_WIDTH_PX = 8;
const SMOOTH_JUMP_MS = 420;
const MAX_TRACK_BUCKETS = 64;
const MIN_TRACK_BUCKETS = 24;
const BUCKET_SPACING_PX = 8;
const MEASURE_IDLE_DEBOUNCE_MS = 120;
const EMPTY_RATIOS: ReadonlyMap<string, number> = new Map();

export interface UserTurnLandmark {
  anchorId: string;
  displayMessageIndex: number;
  listIndex: number;
  question: string;
  reply: string;
  toolCount: number;
  toolNames: string[];
}

interface VisibleTurnTick {
  turn: UserTurnLandmark;
  turnIndex: number;
  y: number;
}

interface VisibleMatchMark {
  match: LoadedSessionFindMatch;
  matchIndex: number;
  y: number;
  isActive: boolean;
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

function foldAssistantTurnDetail(
  target: { reply: string; toolCount: number; toolNameSet: Set<string> },
  next: FilteredSessionMessage,
): void {
  if (!target.reply) {
    const text = extractFirstTextBlock(
      next,
      (blockType) => blockType !== "reasoning" && blockType !== "plan",
    );
    if (text) target.reply = collapseText(text, 160);
  }

  for (const block of next.blocks) {
    if (block.type !== "tool") continue;
    target.toolCount += block.parts.length;
    for (const part of block.parts) {
      const name = (part.tool || part.title || "").trim();
      if (name && target.toolNameSet.size < 2) {
        target.toolNameSet.add(name.replace(/^tool:\s*/i, ""));
      }
    }
  }
}

function extractUserTurnLandmarksFrom(
  messages: FilteredSessionMessage[],
  startIndex: number,
): UserTurnLandmark[] {
  const landmarks: UserTurnLandmark[] = [];

  for (let i = startIndex; i < messages.length; i += 1) {
    const entry = messages[i]!;
    if (entry.msg.role !== "user") continue;

    const question = collapseText(
      extractFirstTextBlock(entry, () => true),
      140,
    );
    const acc = { reply: "", toolCount: 0, toolNameSet: new Set<string>() };

    for (let j = i + 1; j < messages.length; j += 1) {
      const next = messages[j]!;
      if (next.msg.role === "user") break;
      foldAssistantTurnDetail(acc, next);
    }

    landmarks.push({
      anchorId: buildMessageTimelineAnchorId(entry.index),
      displayMessageIndex: entry.index,
      listIndex: i,
      question,
      reply: acc.reply,
      toolCount: acc.toolCount,
      toolNames: [...acc.toolNameSet],
    });
  }

  return landmarks;
}

export function extractUserTurnLandmarks(messages: FilteredSessionMessage[]): UserTurnLandmark[] {
  return extractUserTurnLandmarksFrom(messages, 0);
}

function appendUserTurnLandmarks(
  prevLandmarks: UserTurnLandmark[],
  prevLength: number,
  nextMessages: FilteredSessionMessage[],
): UserTurnLandmark[] {
  if (nextMessages.length === prevLength) return prevLandmarks;
  let firstNewUser = nextMessages.length;
  for (let i = prevLength; i < nextMessages.length; i += 1) {
    if (nextMessages[i]!.msg.role === "user") {
      firstNewUser = i;
      break;
    }
  }

  const tailLandmarks =
    firstNewUser < nextMessages.length
      ? extractUserTurnLandmarksFrom(nextMessages, firstNewUser)
      : [];

  if (prevLandmarks.length === 0) return tailLandmarks;
  if (firstNewUser === prevLength) {
    return tailLandmarks.length > 0 ? [...prevLandmarks, ...tailLandmarks] : prevLandmarks;
  }

  const last = prevLandmarks[prevLandmarks.length - 1]!;
  const acc = {
    reply: last.reply,
    toolCount: last.toolCount,
    toolNameSet: new Set<string>(last.toolNames),
  };
  for (let i = prevLength; i < firstNewUser; i += 1) {
    foldAssistantTurnDetail(acc, nextMessages[i]!);
  }
  const updatedLast: UserTurnLandmark = {
    ...last,
    reply: acc.reply,
    toolCount: acc.toolCount,
    toolNames: [...acc.toolNameSet],
  };
  const next = prevLandmarks.slice(0, -1);
  next.push(updatedLast);
  for (let i = 0; i < tailLandmarks.length; i += 1) next.push(tailLandmarks[i]!);
  return next;
}

function findListIndexByDisplayIndex(
  messages: readonly FilteredSessionMessage[],
  displayIndex: number,
): number {
  let lo = 0;
  let hi = messages.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const current = messages[mid]!.index;
    if (current === displayIndex) return mid;
    if (current < displayIndex) lo = mid + 1;
    else hi = mid - 1;
  }
  return 0;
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

function computeActiveTurnIndex(
  turns: readonly VisibleTurnTick[],
  scrollTop: number,
  clientHeight: number,
  scrollHeight: number,
  trackHeight: number,
): number {
  if (turns.length === 0) return -1;
  const thresholdRatio = scrollHeight > 0 ? (scrollTop + clientHeight * 0.3) / scrollHeight : 0;
  const thresholdY = thresholdRatio * trackHeight;
  let active = -1;
  for (let i = 0; i < turns.length; i += 1) {
    if (turns[i]!.y <= thresholdY + 4) {
      active = i;
    } else {
      break;
    }
  }
  return active < 0 ? 0 : active;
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

export function SessionScrollTrackOverlay(props: SessionScrollTrackOverlayProps): JSX.Element {
  const [hoveredTarget, setHoveredTarget] = createSignal<HoverTarget>(null);
  const [measuredRatios, setMeasuredRatios] = createSignal<ReadonlyMap<string, number>>(new Map());
  const jumpFrameRef = { current: 0 };
  const tickButtons = new Map<string, HTMLButtonElement>();
  const tickBars = new Map<string, HTMLSpanElement>();
  const lastBarWidths = new Map<string, number>();
  let activeTickAnchorId: string | null = null;

  onSettled(() => {
    return () => window.cancelAnimationFrame(jumpFrameRef.current);
  });

  const showSearchMarks = createMemo(() => props.findOpen && props.findQuery.trim().length > 0);
  let prevLandmarkMessages: FilteredSessionMessage[] | null = null;
  const landmarks = createMemo<UserTurnLandmark[]>((prev) => {
    const nextMessages = props.filteredMessages;
    const prevMessages = prevLandmarkMessages;
    prevLandmarkMessages = nextMessages;
    if (
      prev !== undefined &&
      prevMessages !== null &&
      prevMessages.length > 0 &&
      nextMessages.length >= prevMessages.length
    ) {
      let isAppend = true;
      for (let i = 0; i < prevMessages.length; i += 1) {
        if (nextMessages[i] !== prevMessages[i]) {
          isAppend = false;
          break;
        }
      }
      if (isAppend) {
        return appendUserTurnLandmarks(prev, prevMessages.length, nextMessages);
      }
    }
    return extractUserTurnLandmarks(nextMessages);
  });
  const showTurnTicks = createMemo(() => landmarks().length >= 2);
  const isVirtualized = createMemo(
    () => props.filteredMessages.length > VIRTUALIZED_MESSAGE_THRESHOLD,
  );

  // Measure DOM offsets only for non-virtualized transcripts after layout settles so active
  // scrolling on large virtualized sessions never triggers forced synchronous layout reads.
  createEffect(
    () => ({
      viewport: props.context.viewport,
      scrollHeight: props.context.scrollHeight,
      trackHeight: props.context.trackHeight,
      isVirtualized: isVirtualized(),
      showSearchMarks: showSearchMarks(),
      showTurnTicks: showTurnTicks(),
      loadedMatches: props.loadedMatches,
      landmarks: landmarks(),
      anchorRegistry: props.anchorRegistry,
    }),
    ({
      viewport,
      scrollHeight,
      trackHeight,
      isVirtualized: virtualized,
      showSearchMarks: searchMarks,
      showTurnTicks: turnTicks,
      loadedMatches,
      landmarks: currentLandmarks,
      anchorRegistry,
    }) => {
      if (!viewport || scrollHeight <= 0 || trackHeight <= 0 || virtualized) return;
      if (!searchMarks && !turnTicks) return;

      let frame = 0;
      const timer = window.setTimeout(() => {
        frame = window.requestAnimationFrame(() => {
          const next = new Map<string, number>();
          const total = Math.max(1, scrollHeight);

          if (searchMarks) {
            for (const match of loadedMatches) {
              if (next.has(match.anchorId)) continue;
              const el = anchorRegistry.get(match.anchorId);
              if (el) {
                next.set(match.anchorId, clampRatio(getElementTop(viewport, el) / total));
              }
            }
          }

          if (turnTicks) {
            for (const turn of currentLandmarks) {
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
      }, MEASURE_IDLE_DEBOUNCE_MS);

      return () => {
        window.clearTimeout(timer);
        if (frame) window.cancelAnimationFrame(frame);
      };
    },
  );

  const activeMeasuredRatios = () => (isVirtualized() ? EMPTY_RATIOS : measuredRatios());
  const totalMessages = () => Math.max(1, props.filteredMessages.length);
  const maxBuckets = createMemo(() => {
    const trackHeight = props.context.trackHeight;
    return trackHeight > 0
      ? Math.min(
          MAX_TRACK_BUCKETS,
          Math.max(MIN_TRACK_BUCKETS, Math.floor(trackHeight / BUCKET_SPACING_PX)),
        )
      : MAX_TRACK_BUCKETS;
  });

  const visibleTurns = createMemo<VisibleTurnTick[]>(() => {
    const trackHeight = props.context.trackHeight;
    if (!showTurnTicks() || trackHeight <= 0) return [];
    const ratios = activeMeasuredRatios();
    const total = totalMessages();
    const allLandmarks = landmarks();
    const buckets = maxBuckets();
    const resolveY = (turn: UserTurnLandmark): number => {
      const measured = ratios.get(turn.anchorId);
      if (measured !== undefined) return measured * trackHeight;
      return clampRatio((turn.listIndex + 0.5) / total) * trackHeight;
    };
    if (allLandmarks.length <= buckets) {
      return allLandmarks.map((turn, turnIndex) => ({ turn, turnIndex, y: resolveY(turn) }));
    }
    const occupied = new Set<number>();
    const bucketed: VisibleTurnTick[] = [];
    for (let turnIndex = 0; turnIndex < allLandmarks.length; turnIndex += 1) {
      const turn = allLandmarks[turnIndex]!;
      const y = resolveY(turn);
      const bucket = Math.min(buckets - 1, Math.max(0, Math.floor((y / trackHeight) * buckets)));
      if (occupied.has(bucket)) continue;
      occupied.add(bucket);
      bucketed.push({ turn, turnIndex, y });
    }
    return bucketed;
  });

  const visibleMatches = createMemo<VisibleMatchMark[]>(() => {
    const trackHeight = props.context.trackHeight;
    if (!showSearchMarks() || trackHeight <= 0) return [];
    const ratios = activeMeasuredRatios();
    const messages = props.filteredMessages;
    const total = totalMessages();
    const loadedMatches = props.loadedMatches;
    const activeFindIndex = props.activeFindIndex;
    const buckets = maxBuckets();
    const resolveY = (match: LoadedSessionFindMatch): number => {
      const measured = ratios.get(match.anchorId);
      if (measured !== undefined) return measured * trackHeight;
      const listIndex = findListIndexByDisplayIndex(messages, match.displayMessageIndex);
      return clampRatio((listIndex + 0.5) / total) * trackHeight;
    };
    if (loadedMatches.length <= buckets) {
      return loadedMatches.map((match, matchIndex) => ({
        match,
        matchIndex,
        y: resolveY(match),
        isActive: matchIndex === activeFindIndex,
      }));
    }
    const byBucket = new Map<number, VisibleMatchMark>();
    for (let matchIndex = 0; matchIndex < loadedMatches.length; matchIndex += 1) {
      const match = loadedMatches[matchIndex]!;
      const y = resolveY(match);
      const bucket = Math.min(buckets - 1, Math.max(0, Math.floor((y / trackHeight) * buckets)));
      const isActive = matchIndex === activeFindIndex;
      const existing = byBucket.get(bucket);
      if (!existing || isActive) {
        byBucket.set(bucket, { match, matchIndex, y, isActive });
      }
    }
    return Array.from(byBucket.values());
  });

  const initialActiveAnchorId = createMemo(() => {
    const turns = visibleTurns();
    const viewport = props.context.viewport;
    const index = computeActiveTurnIndex(
      turns,
      viewport ? viewport.scrollTop : props.context.scrollTop,
      props.context.clientHeight,
      props.context.scrollHeight,
      props.context.trackHeight,
    );
    return index >= 0 ? (turns[index]?.turn.anchorId ?? null) : null;
  });

  // Update active turn indicator imperatively on scroll without re-rendering tick nodes.
  createEffect(
    () => ({
      visibleTurns: visibleTurns(),
      initialAnchorId: initialActiveAnchorId(),
      subscribeScroll: props.context.subscribeScroll,
    }),
    ({ visibleTurns: turns, initialAnchorId, subscribeScroll }) => {
      const applyActiveAnchorId = (nextAnchorId: string | null) => {
        if (activeTickAnchorId === nextAnchorId) return;
        if (activeTickAnchorId !== null) {
          const prevBtn = tickButtons.get(activeTickAnchorId);
          if (prevBtn) delete prevBtn.dataset.active;
        }
        if (nextAnchorId !== null) {
          const nextBtn = tickButtons.get(nextAnchorId);
          if (nextBtn) nextBtn.dataset.active = "true";
        }
        activeTickAnchorId = nextAnchorId;
      };

      if (activeTickAnchorId !== null) {
        const prevBtn = tickButtons.get(activeTickAnchorId);
        if (prevBtn) delete prevBtn.dataset.active;
        activeTickAnchorId = null;
      }
      applyActiveAnchorId(initialAnchorId);

      if (!subscribeScroll || turns.length === 0) return;
      return subscribeScroll((metrics) => {
        const nextIndex = computeActiveTurnIndex(
          turns,
          metrics.scrollTop,
          metrics.clientHeight,
          metrics.scrollHeight,
          metrics.trackHeight,
        );
        const nextAnchorId = nextIndex >= 0 ? (turns[nextIndex]?.turn.anchorId ?? null) : null;
        applyActiveAnchorId(nextAnchorId);
      });
    },
  );

  // Update macOS-dock hover magnification imperatively on pointermove without re-renders.
  createEffect(
    () => ({
      visibleTurns: visibleTurns(),
      subscribePointerY: props.context.subscribePointerY,
    }),
    ({ visibleTurns: turns, subscribePointerY }) => {
      if (!subscribePointerY || turns.length === 0) return;
      return subscribePointerY((pointerY) => {
        for (let i = 0; i < turns.length; i += 1) {
          const tick = turns[i]!;
          const anchorId = tick.turn.anchorId;
          const bar = tickBars.get(anchorId);
          if (!bar) continue;
          const width =
            pointerY === null
              ? DOCK_REST_WIDTH_PX
              : DOCK_MIN_WIDTH_PX +
                DOCK_EXTRA_WIDTH_PX *
                  Math.pow(
                    Math.max(0, 1 - Math.abs(pointerY - tick.y) / DOCK_RADIUS_PX),
                    DOCK_EXPONENT,
                  );
          const rounded = Math.round(width * 10) / 10;
          if (lastBarWidths.get(anchorId) !== rounded) {
            lastBarWidths.set(anchorId, rounded);
            bar.style.width = `${rounded.toFixed(1)}px`;
          }
        }
      });
    },
  );

  const ticksRevealed = () => props.context.zoneHovered || props.context.dragging;
  const activeHover = () => (props.context.zoneHovered ? hoveredTarget() : null);
  const isHoveredTurn = (turnIndex: number) => {
    const hover = activeHover();
    return hover?.kind === "turn" && hover.index === turnIndex;
  };
  const isHoveredMatch = (matchIndex: number) => {
    const hover = activeHover();
    return hover?.kind === "match" && hover.index === matchIndex;
  };

  const handleMatchClick = (index: number, match: LoadedSessionFindMatch) => {
    props.onSelectFindMatch(index);
    const viewport = props.context.viewport;
    if (!viewport) return;
    const el = props.anchorRegistry.get(match.anchorId);
    if (el) {
      const targetTop = getElementTop(viewport, el) - viewport.clientHeight * 0.35;
      animateViewportScrollTo(viewport, targetTop, jumpFrameRef);
    }
  };

  const handleTurnClick = (turn: UserTurnLandmark) => {
    const viewport = props.context.viewport;
    if (viewport) {
      const el = props.anchorRegistry.get(turn.anchorId);
      if (el) {
        const stickyBar = viewport.querySelector<HTMLElement>("[data-session-sticky-bar]");
        const stickyOffset = stickyBar ? stickyBar.offsetHeight : 0;
        const targetTop = getElementTop(viewport, el) - stickyOffset - 24;
        animateViewportScrollTo(viewport, targetTop, jumpFrameRef);
        return;
      }
    }
    props.onJumpToTurn(turn.anchorId, turn.displayMessageIndex);
  };

  const clampedCardY = () => {
    const hover = activeHover();
    return hover ? Math.max(58, Math.min(props.context.trackHeight - 58, hover.y)) : 0;
  };

  const hoveredMatch = createMemo(() => {
    const hover = activeHover();
    return hover?.kind === "match" ? props.loadedMatches[hover.index] : undefined;
  });

  const hoveredTurn = createMemo(() => {
    const hover = activeHover();
    return hover?.kind === "turn" ? landmarks()[hover.index] : undefined;
  });

  return (
    <Show when={props.context.trackHeight > 0 && (showSearchMarks() || showTurnTicks())}>
      <div class="cs-sb-track-overlay">
        <Show when={showTurnTicks()}>
          <For each={visibleTurns()} keyed={(item) => item.turn.anchorId}>
            {(tick, bucketIndex) => {
              let btnEl: HTMLButtonElement | undefined;
              let barEl: HTMLSpanElement | undefined;

              createEffect(
                () => tick().turn.anchorId,
                (anchorId) => {
                  if (btnEl) tickButtons.set(anchorId, btnEl);
                  if (barEl) tickBars.set(anchorId, barEl);
                  return () => {
                    if (tickButtons.get(anchorId) === btnEl) tickButtons.delete(anchorId);
                    if (tickBars.get(anchorId) === barEl) tickBars.delete(anchorId);
                    lastBarWidths.delete(anchorId);
                  };
                },
              );

              return (
                <button
                  ref={(node) => {
                    btnEl = node;
                  }}
                  type="button"
                  tabindex={-1}
                  data-active={
                    tick().turn.anchorId === initialActiveAnchorId() ? "true" : undefined
                  }
                  data-hovered={isHoveredTurn(tick().turnIndex) ? "true" : undefined}
                  class={["cs-sb-track-tick", { "is-revealed": ticksRevealed() }]}
                  style={{
                    top: `${tick().y.toFixed(1)}px`,
                    "transition-delay": ticksRevealed()
                      ? `${Math.min(bucketIndex(), 12) * 30}ms`
                      : "0ms",
                  }}
                  onPointerEnter={() =>
                    setHoveredTarget({ kind: "turn", index: tick().turnIndex, y: tick().y })
                  }
                  onPointerLeave={() =>
                    setHoveredTarget((prev) =>
                      prev?.kind === "turn" && prev.index === tick().turnIndex ? null : prev,
                    )
                  }
                  onClick={(event) => {
                    event.stopPropagation();
                    handleTurnClick(tick().turn);
                  }}
                >
                  <span
                    ref={(node) => {
                      barEl = node;
                    }}
                    class="cs-sb-track-tick-bar"
                    style={{ width: `${DOCK_REST_WIDTH_PX.toFixed(1)}px` }}
                  />
                </button>
              );
            }}
          </For>
        </Show>

        <Show when={showSearchMarks()}>
          <For
            each={visibleMatches()}
            keyed={(item) => `${item.match.anchorId}:${item.matchIndex}`}
          >
            {(mark) => (
              <button
                type="button"
                tabindex={-1}
                data-active={mark().isActive ? "true" : undefined}
                data-hovered={isHoveredMatch(mark().matchIndex) ? "true" : undefined}
                class="cs-sb-track-mark"
                style={{ top: `${mark().y.toFixed(1)}px` }}
                onPointerEnter={() =>
                  setHoveredTarget({ kind: "match", index: mark().matchIndex, y: mark().y })
                }
                onPointerLeave={() =>
                  setHoveredTarget((prev) =>
                    prev?.kind === "match" && prev.index === mark().matchIndex ? null : prev,
                  )
                }
                onClick={(event) => {
                  event.stopPropagation();
                  handleMatchClick(mark().matchIndex, mark().match);
                }}
              >
                <span class="cs-sb-track-mark-pill" />
              </button>
            )}
          </For>
        </Show>

        <Show when={showSearchMarks() && props.unpagedMatchCount > 0}>
          <button
            type="button"
            tabindex={-1}
            data-hovered={activeHover()?.kind === "unpaged" ? "true" : undefined}
            class="cs-sb-track-mark"
            style={{ top: `${Math.max(8, props.context.trackHeight - 8).toFixed(1)}px` }}
            onPointerEnter={() =>
              setHoveredTarget({ kind: "unpaged", y: Math.max(8, props.context.trackHeight - 8) })
            }
            onPointerLeave={() =>
              setHoveredTarget((prev) => (prev?.kind === "unpaged" ? null : prev))
            }
            onClick={(event) => {
              event.stopPropagation();
              props.onSelectFindMatch(props.loadedMatches.length);
            }}
          >
            <span class="cs-sb-track-mark-unpaged" />
          </button>
        </Show>

        <Switch>
          <Match when={hoveredMatch()}>
            {(match) => (
              <div class="cs-sb-hover-card" style={{ top: `${clampedCardY().toFixed(1)}px` }}>
                <div class="mb-1 flex items-center gap-1.5">
                  <span class="console-mono inline-flex items-center rounded-sm bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--console-text-secondary)]">
                    {t(BLOCK_KIND_LABELS[match().blockKind])}
                  </span>
                </div>
                <p class="line-clamp-3 text-xs leading-relaxed break-words text-[var(--console-text)]">
                  {renderHighlightedText(match().snippet, props.findQuery)}
                </p>
              </div>
            )}
          </Match>
          <Match when={activeHover()?.kind === "unpaged"}>
            <div class="cs-sb-hover-card" style={{ top: `${clampedCardY().toFixed(1)}px` }}>
              <p class="text-xs leading-relaxed text-[var(--console-text-secondary)]">
                {t("{0} more matches in unloaded pages", [props.unpagedMatchCount])}
              </p>
            </div>
          </Match>
          <Match when={hoveredTurn()}>
            {(turn) => (
              <div class="cs-sb-hover-card" style={{ top: `${clampedCardY().toFixed(1)}px` }}>
                <p class="line-clamp-2 text-xs leading-snug font-semibold break-words text-[var(--console-text)]">
                  {turn().question || t("User message")}
                </p>
                <Show when={turn().reply}>
                  {(reply) => (
                    <p class="mt-1 line-clamp-2 text-[11px] leading-relaxed break-words text-[var(--console-muted)]">
                      {reply()}
                    </p>
                  )}
                </Show>
                <Show when={turn().toolCount > 0}>
                  <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                    <span class="console-mono inline-flex items-center rounded-sm bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--console-text-secondary)]">
                      {t("{0} tool calls", [turn().toolCount])}
                    </span>
                    <Show when={turn().toolNames.length > 0}>
                      <span class="console-mono truncate text-[10px] text-[var(--console-muted)]">
                        {turn().toolNames.join(" · ")}
                      </span>
                    </Show>
                  </div>
                </Show>
              </div>
            )}
          </Match>
        </Switch>
      </div>
    </Show>
  );
}
