import { For, Show, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { Collapsible } from "../ui/collapsible";
import { ChevronLeft, ChevronRight } from "../ui/icons";
import type { SessionAnchorScrollBehavior } from "./scroll-behavior";
import type { SessionTimelineEntry, SessionTimelineEntryKind } from "./timeline";
import type { TimelineAnchorRegistry } from "./TimelineAnchorRegistry";
import {
  getTrackLayout,
  getVirtualizedSegmentStyle,
  TIMELINE_SEGMENT_MIN_WIDTH,
} from "./session-message-timeline-layout";
import { SessionMessageTimelineMinimap } from "./SessionMessageTimelineMinimap";
import {
  SessionMessageTimelineTooltip,
  type TimelineTooltip,
  useSessionMessageTimelineTooltip,
} from "./SessionMessageTimelineTooltip";
import { useActiveTimelineIndex } from "./useActiveTimelineIndex";
import { useSessionMessageTimelineNavigation } from "./useSessionMessageTimelineNavigation";
import { useSessionMessageTimelineViewport } from "./useSessionMessageTimelineViewport";

export { VIRTUALIZED_TIMELINE_THRESHOLD } from "./session-message-timeline-layout";

export interface SessionMessageTimelineProps {
  entries: SessionTimelineEntry[];
  anchorRegistry: TimelineAnchorRegistry;
  onNavigate: (entry: SessionTimelineEntry, behavior: SessionAnchorScrollBehavior) => void;
}

const KIND_CLASS: Record<SessionTimelineEntryKind, string> = {
  user: "bg-[var(--timeline-user)]",
  agent: "bg-[var(--timeline-agent)]",
  "tool-read": "bg-[var(--timeline-tool-read)]",
  "tool-write": "bg-[var(--timeline-tool-write)]",
  "tool-execute": "bg-[var(--timeline-tool-execute)]",
};

interface TimelineSegmentProps {
  entry: SessionTimelineEntry;
  index: number;
  isActive: boolean;
  isTooltipVisible: boolean;
  virtualized: boolean;
  entryCount: number;
  gapWidth: number;
  onShowTooltip: (
    entry: SessionTimelineEntry,
    trigger: HTMLElement,
    source: TimelineTooltip["source"],
  ) => void;
  onHideTooltip: (entryId: string) => void;
}

function TimelineSegment(props: TimelineSegmentProps): JSX.Element {
  const tooltipId = () => `timeline-tooltip-${props.entry.id}`;

  return (
    <span
      class="session-timeline-item min-w-0"
      style={
        props.virtualized
          ? getVirtualizedSegmentStyle(props.index, props.entryCount, props.gapWidth)
          : undefined
      }
    >
      <button
        type="button"
        data-timeline-index={props.index}
        data-timeline-kind={props.entry.kind}
        aria-current={props.isActive ? "location" : undefined}
        aria-describedby={props.isTooltipVisible ? tooltipId() : undefined}
        aria-label={t("Go to {0}", [props.entry.tooltip])}
        class={[
          "t-tt-trigger session-timeline-segment h-full w-full rounded-[2px] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--brand)]",
          KIND_CLASS[props.entry.kind],
        ]}
        onPointerEnter={(event) => props.onShowTooltip(props.entry, event.currentTarget, "pointer")}
        onPointerLeave={() => props.onHideTooltip(props.entry.id)}
        onFocus={(event) => props.onShowTooltip(props.entry, event.currentTarget, "focus")}
        onBlur={() => props.onHideTooltip(props.entry.id)}
      />
    </span>
  );
}

export function SessionMessageTimeline(props: SessionMessageTimelineProps): JSX.Element {
  const [rootEl, setRootEl] = createSignal<HTMLDivElement | null>(null, { ownedWrite: true });
  const activeIndex = useActiveTimelineIndex({
    root: rootEl,
    entries: () => props.entries,
    anchorRegistry: () => props.anchorRegistry,
  });
  const trackLayout = createMemo(() => getTrackLayout(props.entries.length));
  const viewport = useSessionMessageTimelineViewport({
    activeIndex,
    entryCount: () => props.entries.length,
    gapWidth: () => trackLayout().gapWidth,
  });
  const tooltipController = useSessionMessageTimelineTooltip();
  const navigation = useSessionMessageTimelineNavigation({
    entries: () => props.entries,
    track: viewport.trackEl,
    focusIndex: viewport.focusIndex,
    onNavigate: (entry, behavior) => props.onNavigate(entry, behavior),
  });
  const renderedEntries = createMemo(() =>
    props.entries
      .slice(viewport.renderStart, viewport.renderEnd)
      .map((entry, offset) => ({ entry, index: viewport.renderStart + offset })),
  );

  const handleTimelineScroll = () => {
    viewport.update();
    tooltipController.handleScroll();
  };

  return (
    <div
      ref={(el) => setRootEl(el)}
      class="session-message-timeline relative rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2.5 shadow-[var(--shadow-raised)]"
    >
      <div class="relative">
        <div
          ref={viewport.scrollRef}
          id="session-timeline-viewport"
          role="navigation"
          aria-label={t("Session message timeline")}
          tabindex={0}
          class="session-timeline-viewport overflow-x-auto overflow-y-hidden overscroll-x-contain py-1"
          onScroll={handleTimelineScroll}
        >
          <div
            ref={viewport.trackRef}
            data-testid="session-timeline-track"
            class={[
              viewport.virtualized
                ? "relative"
                : ["grid items-stretch", trackLayout().gapClassName],
              "h-5 w-full select-none",
            ]}
            style={
              viewport.virtualized
                ? { "min-width": `${trackLayout().minWidth}px` }
                : {
                    "grid-template-columns": `repeat(${props.entries.length}, minmax(${TIMELINE_SEGMENT_MIN_WIDTH}px, 1fr))`,
                    "min-width": `${trackLayout().minWidth}px`,
                  }
            }
            onKeyDown={navigation.handleKeyDown}
            onPointerDown={navigation.handlePointerDown}
            onPointerMove={navigation.handlePointerMove}
            onPointerUp={navigation.handlePointerUp}
            onPointerCancel={navigation.handlePointerCancel}
            onClick={navigation.handleClick}
          >
            <For each={renderedEntries()} keyed={(item) => item.entry.id}>
              {(item) => (
                <TimelineSegment
                  entry={item().entry}
                  index={item().index}
                  isActive={item().index === activeIndex()}
                  isTooltipVisible={tooltipController.tooltip?.entryId === item().entry.id}
                  virtualized={viewport.virtualized}
                  entryCount={props.entries.length}
                  gapWidth={trackLayout().gapWidth}
                  onShowTooltip={tooltipController.show}
                  onHideTooltip={tooltipController.hide}
                />
              )}
            </For>
          </div>
        </div>
        <Show when={viewport.scrollAvailability.left}>
          <button
            type="button"
            aria-label={t("Scroll timeline left")}
            class="absolute inset-y-0 left-0 z-10 flex w-8 items-center justify-start bg-[linear-gradient(to_right,var(--console-surface)_55%,transparent)] pl-0.5 text-[var(--console-muted)] hover:text-[var(--console-text)] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--brand)]"
            onClick={() => viewport.scrollByPage(-1)}
          >
            <ChevronLeft size={14} aria-hidden="true" />
          </button>
        </Show>
        <Show when={viewport.scrollAvailability.right}>
          <button
            type="button"
            aria-label={t("Scroll timeline right")}
            class="absolute inset-y-0 right-0 z-10 flex w-8 items-center justify-end bg-[linear-gradient(to_left,var(--console-surface)_55%,transparent)] pr-0.5 text-[var(--console-muted)] hover:text-[var(--console-text)] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--brand)]"
            onClick={() => viewport.scrollByPage(1)}
          >
            <ChevronRight size={14} aria-hidden="true" />
          </button>
        </Show>
      </div>
      <Collapsible open={Boolean(viewport.minimapWindow)}>
        {() => (
          <Show when={viewport.minimapWindow}>
            {(visibleWindow) => (
              <SessionMessageTimelineMinimap
                entries={props.entries}
                viewport={viewport.scrollEl}
                visibleWindow={visibleWindow()}
              />
            )}
          </Show>
        )}
      </Collapsible>
      <SessionMessageTimelineTooltip
        tooltip={tooltipController.tooltip}
        tooltipRef={tooltipController.tooltipRef}
      />
    </div>
  );
}
