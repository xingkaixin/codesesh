/**
 * The reader's content-filter aside: four content kinds, a collapsible tool
 * group with a name filter and quick actions, and a summary shown while filters hide content.
 */
import { For, Show, createMemo, omit } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";

import { SlideNumber } from "../ui/animated-number";
import { ScrollArea } from "../ui/scroll-area";
import { Collapsible } from "../ui/collapsible";
import { ChevronDown } from "../ui/icons";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { TriStateCheckbox, type CheckState } from "../ui/tri-state-checkbox";
import { FileChangeTracker } from "./FileChangeTracker";
import type { FileChangeSummary } from "./file-change";
import {
  countSelectedTools,
  deriveHiddenTools,
  deriveToolsParentState,
  deriveVisibleTools,
  type SessionFilterState,
} from "./filter-state";
import type { SessionAnchorScrollHandler } from "./scroll-behavior";
import { TOC_CONTENT_FILTER_IDS, type SessionDetailToc, type TocContentFilterId } from "./toc";
import type { SessionFilterActions } from "./useSessionFilters";

const CONTENT_LABEL: Record<TocContentFilterId, string> = {
  user: "Your messages",
  agent_message: "Agent replies",
  thinking: "Thinking",
  plan: "Plans",
};

const PARENT_CHECK_STATE: Record<ReturnType<typeof deriveToolsParentState>, CheckState> = {
  all: "checked",
  none: "unchecked",
  partial: "indeterminate",
};

export interface SessionFilterPanelProps {
  toc: SessionDetailToc;
  state: SessionFilterState;
  actions: SessionFilterActions;
  visibleUnitCount: number;
  embedded?: boolean;
}

export function SessionFilterPanel(props: SessionFilterPanelProps): JSX.Element {
  const hiddenTools = createMemo(() => deriveHiddenTools(props.toc, props.state));
  const visibleContentIds = createMemo(() =>
    TOC_CONTENT_FILTER_IDS.filter((id) => props.toc.counts[id] > 0),
  );

  const renderBody = () => (
    <div class="flex flex-1 flex-col gap-2 px-3 py-2.5">
      <div class="flex flex-col gap-0.5">
        <For each={visibleContentIds()}>
          {(id) => (
            <div class="flex items-center gap-2.5 rounded-sm px-1 py-1">
              <TriStateCheckbox
                size={15}
                label={t(CONTENT_LABEL[id])}
                state={props.state.excluded.has(id) ? "unchecked" : "checked"}
                onToggle={() => props.actions.toggleContentKind(id)}
              />
              <span class="min-w-0 flex-1 truncate text-[13px] text-[var(--console-text)]">
                {t(CONTENT_LABEL[id])}
              </span>
              <span class="console-mono shrink-0 text-[10.5px] text-[var(--console-muted)]">
                {props.toc.counts[id]}
              </span>
            </div>
          )}
        </For>
      </div>

      <Show when={props.toc.tools.length > 0}>
        <ToolGroup toc={props.toc} state={props.state} actions={props.actions} />
      </Show>

      <Collapsible open={props.visibleUnitCount < props.toc.totalUnitCount} class="mt-auto">
        {() => (
          <p class="px-1 pt-0.5 text-[11px] leading-relaxed text-[var(--console-muted)]">
            {t("Showing")}{" "}
            <b class="console-mono text-[var(--console-text)]">
              <SlideNumber value={props.visibleUnitCount} />
            </b>{" "}
            / <span class="console-mono">{props.toc.totalUnitCount}</span>
            {hiddenTools().length > 0
              ? t(" · hiding {0}", [
                  hiddenTools()
                    .map((tool) => tool.label)
                    .join(", "),
                ])
              : null}
          </p>
        )}
      </Collapsible>
    </div>
  );

  return (
    <Show when={!props.embedded} fallback={renderBody()}>
      <section
        aria-label={t("Content filters")}
        class="flex flex-col overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]"
      >
        <div class="flex min-h-[43px] items-center gap-3 border-b border-[var(--console-border)] py-1.5 pr-3 pl-4">
          <h2 class="text-sm font-semibold text-[var(--console-text)]">{t("Content filters")}</h2>
          <button
            type="button"
            onClick={() => props.actions.resetAll()}
            class="console-mono motion-hover ml-auto rounded-sm px-1.5 py-0.5 text-[10.5px] text-[var(--brand-ink)] hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            {t("Reset")}
          </button>
        </div>

        {renderBody()}
      </section>
    </Show>
  );
}

function ToolGroup(props: {
  toc: SessionDetailToc;
  state: SessionFilterState;
  actions: SessionFilterActions;
}): JSX.Element {
  const parentState = createMemo(() => deriveToolsParentState(props.toc, props.state));
  const visibleTools = createMemo(() => deriveVisibleTools(props.toc, props.state));

  return (
    <div class="-mx-3 border-y border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3 py-2">
      <div class="flex items-center gap-2.5 px-1 py-0.5">
        <TriStateCheckbox
          size={15}
          label={t("All tools")}
          state={PARENT_CHECK_STATE[parentState()]}
          onToggle={() => props.actions.setAllTools(parentState() !== "all")}
        />
        <button
          type="button"
          aria-expanded={props.state.toolsExpanded ? "true" : "false"}
          onClick={() => props.actions.toggleToolsExpanded()}
          class="flex min-w-0 flex-1 items-center gap-2 text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <span class="mr-auto text-[13px] font-medium text-[var(--console-text)]">
            {t("Tools")}
          </span>
          <Show when={parentState() === "partial"}>
            <span class="console-mono text-[10.5px] text-[var(--console-muted)]">
              {countSelectedTools(props.toc, props.state)} / {props.toc.tools.length}
            </span>
          </Show>
          <ChevronDown
            aria-hidden="true"
            data-open={props.state.toolsExpanded || undefined}
            class="motion-chevron size-3.5 shrink-0 text-[var(--console-muted)]"
          />
        </button>
      </div>

      <Collapsible open={props.state.toolsExpanded}>
        {() => (
          <div class="mt-2 flex flex-col gap-1.5 pl-6">
            <input
              type="search"
              enterkeyhint="search"
              value={props.state.toolQuery}
              aria-label={t("Filter tool names")}
              placeholder={t("Filter tools…")}
              onInput={(event) => props.actions.setToolQuery(event.currentTarget.value)}
              class="console-mono w-full rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-2 py-1 text-[11px] text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            />
            <OverflowTooltipGroup>
              <For each={visibleTools()} keyed={(tool) => tool.id}>
                {(tool) => (
                  <div class="flex items-center gap-2 py-0.5">
                    <TriStateCheckbox
                      size={14}
                      label={tool().label}
                      state={props.state.excluded.has(tool().id) ? "unchecked" : "checked"}
                      onToggle={() => props.actions.toggleTool(tool().id)}
                    />
                    <OverflowTooltip text={tool().label} class="min-w-0 flex-1">
                      <span class="console-mono min-w-0 flex-1 truncate text-xs text-[var(--console-text)]">
                        {tool().label}
                      </span>
                    </OverflowTooltip>
                    <span class="console-mono min-w-5 shrink-0 text-right text-[10px] text-[var(--console-muted)]">
                      {tool().count}
                    </span>
                  </div>
                )}
              </For>
            </OverflowTooltipGroup>
            <div class="flex flex-wrap gap-1 pt-0.5">
              <QuickAction onClick={() => props.actions.setAllTools(true)}>
                {t("Select all")}
              </QuickAction>
              <QuickAction onClick={() => props.actions.setAllTools(false)}>
                {t("Clear all")}
              </QuickAction>
              <QuickAction onClick={() => props.actions.selectWriteToolsOnly()}>
                {t("Writes only")}
              </QuickAction>
            </div>
          </div>
        )}
      </Collapsible>
    </div>
  );
}

function QuickAction(props: { onClick: () => void; children: JSX.Element }): JSX.Element {
  return (
    <button
      type="button"
      onClick={() => props.onClick()}
      class="console-mono motion-hover rounded-sm px-1.5 py-0.5 text-[10px] text-[var(--console-text-secondary)] hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
    >
      {props.children}
    </button>
  );
}

export function SessionFilterAside(
  props: SessionFilterPanelProps & {
    fileChangeSummary: FileChangeSummary;
    baseDirectory: string;
    onJumpToAnchor: SessionAnchorScrollHandler;
  },
): JSX.Element {
  const panelProps = omit(props, "fileChangeSummary", "baseDirectory", "onJumpToAnchor");

  return (
    <ScrollArea
      as="aside"
      capThumb
      class="hidden min-[1280px]:sticky min-[1280px]:top-4 min-[1280px]:col-start-2 min-[1280px]:row-start-1 min-[1280px]:flex min-[1280px]:-mr-3 min-[1280px]:max-h-[calc(100dvh-6rem)]"
      viewportClassName="min-[1280px]:max-h-[calc(100dvh-6rem)] min-[1280px]:overflow-y-auto min-[1280px]:overscroll-contain min-[1280px]:pr-3"
    >
      <div class="space-y-4">
        <SessionFilterPanel {...panelProps} />
        <FileChangeTracker
          summary={props.fileChangeSummary}
          baseDirectory={props.baseDirectory}
          onJumpToAnchor={props.onJumpToAnchor}
        />
      </div>
    </ScrollArea>
  );
}
