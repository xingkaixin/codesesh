import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
/**
 * The reader's content-filter aside: four content kinds, a collapsible tool
 * group with a name filter and quick actions, and a summary shown while filters hide content.
 */
import type * as React from "react";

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

export function SessionFilterPanel({
  toc,
  state,
  actions,
  visibleUnitCount,
  embedded = false,
}: SessionFilterPanelProps) {
  useLocale();

  const hiddenTools = deriveHiddenTools(toc, state);

  const body = (
    <div className="flex flex-1 flex-col gap-2 px-3 py-2.5">
      <div className="flex flex-col gap-0.5">
        {TOC_CONTENT_FILTER_IDS.filter((id) => toc.counts[id] > 0).map((id) => (
          <div key={id} className="flex items-center gap-2.5 rounded-sm px-1 py-1">
            <TriStateCheckbox
              size={15}
              label={t(CONTENT_LABEL[id])}
              state={state.excluded.has(id) ? "unchecked" : "checked"}
              onToggle={() => actions.toggleContentKind(id)}
            />
            <span className="min-w-0 flex-1 truncate text-[13px] text-[var(--console-text)]">
              {t(CONTENT_LABEL[id])}
            </span>
            <span className="console-mono shrink-0 text-[10.5px] text-[var(--console-muted)]">
              {toc.counts[id]}
            </span>
          </div>
        ))}
      </div>

      {toc.tools.length > 0 ? <ToolGroup toc={toc} state={state} actions={actions} /> : null}

      <Collapsible open={visibleUnitCount < toc.totalUnitCount} className="mt-auto">
        {() => (
          <p className="px-1 pt-0.5 text-[11px] leading-relaxed text-[var(--console-muted)]">
            {t("Showing")}{" "}
            <b className="console-mono text-[var(--console-text)]">
              <SlideNumber value={visibleUnitCount} />
            </b>{" "}
            / <span className="console-mono">{toc.totalUnitCount}</span>
            {hiddenTools.length > 0
              ? t(" · hiding {0}", [hiddenTools.map((tool) => tool.label).join(", ")])
              : null}
          </p>
        )}
      </Collapsible>
    </div>
  );

  if (embedded) return body;

  return (
    <section
      aria-label={t("Content filters")}
      className="flex flex-col overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]"
    >
      <div className="flex min-h-[43px] items-center gap-3 border-b border-[var(--console-border)] py-1.5 pr-3 pl-4">
        <h2 className="text-sm font-semibold text-[var(--console-text)]">{t("Content filters")}</h2>
        <button
          type="button"
          onClick={actions.resetAll}
          className="console-mono motion-hover ml-auto rounded-sm px-1.5 py-0.5 text-[10.5px] text-[var(--brand-ink)] hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          {t("Reset")}
        </button>
      </div>

      {body}
    </section>
  );
}

function ToolGroup({
  toc,
  state,
  actions,
}: {
  toc: SessionDetailToc;
  state: SessionFilterState;
  actions: SessionFilterActions;
}) {
  useLocale();

  const parentState = deriveToolsParentState(toc, state);
  const visibleTools = deriveVisibleTools(toc, state);

  return (
    <div className="-mx-3 border-y border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3 py-2">
      <div className="flex items-center gap-2.5 px-1 py-0.5">
        <TriStateCheckbox
          size={15}
          label={t("All tools")}
          state={PARENT_CHECK_STATE[parentState]}
          onToggle={() => actions.setAllTools(parentState !== "all")}
        />
        <button
          type="button"
          aria-expanded={state.toolsExpanded}
          onClick={actions.toggleToolsExpanded}
          className="flex min-w-0 flex-1 items-center gap-2 text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <span className="mr-auto text-[13px] font-medium text-[var(--console-text)]">
            {t("Tools")}
          </span>
          {parentState === "partial" ? (
            <span className="console-mono text-[10.5px] text-[var(--console-muted)]">
              {countSelectedTools(toc, state)} / {toc.tools.length}
            </span>
          ) : null}
          <ChevronDown
            aria-hidden="true"
            data-open={state.toolsExpanded || undefined}
            className="motion-chevron size-3.5 shrink-0 text-[var(--console-muted)]"
          />
        </button>
      </div>

      <Collapsible open={state.toolsExpanded}>
        {() => (
          <div className="mt-2 flex flex-col gap-1.5 pl-6">
            <input
              type="search"
              enterKeyHint="search"
              value={state.toolQuery}
              aria-label={t("Filter tool names")}
              placeholder={t("Filter tools…")}
              onChange={(event) => actions.setToolQuery(event.target.value)}
              className="console-mono w-full rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-2 py-1 text-[11px] text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            />
            <OverflowTooltipGroup>
              {visibleTools.map((tool) => (
                <div key={tool.id} className="flex items-center gap-2 py-0.5">
                  <TriStateCheckbox
                    size={14}
                    label={tool.label}
                    state={state.excluded.has(tool.id) ? "unchecked" : "checked"}
                    onToggle={() => actions.toggleTool(tool.id)}
                  />
                  <OverflowTooltip text={tool.label} className="min-w-0 flex-1">
                    <span className="console-mono min-w-0 flex-1 truncate text-xs text-[var(--console-text)]">
                      {tool.label}
                    </span>
                  </OverflowTooltip>
                  <span className="console-mono min-w-5 shrink-0 text-right text-[10px] text-[var(--console-muted)]">
                    {tool.count}
                  </span>
                </div>
              ))}
            </OverflowTooltipGroup>
            <div className="flex flex-wrap gap-1 pt-0.5">
              <QuickAction onClick={() => actions.setAllTools(true)}>{t("Select all")}</QuickAction>
              <QuickAction onClick={() => actions.setAllTools(false)}>{t("Clear all")}</QuickAction>
              <QuickAction onClick={actions.selectWriteToolsOnly}>{t("Writes only")}</QuickAction>
            </div>
          </div>
        )}
      </Collapsible>
    </div>
  );
}

function QuickAction({ onClick, children }: { onClick: () => void; children: React.ReactNode }) {
  useLocale();

  return (
    <button
      type="button"
      onClick={onClick}
      className="console-mono motion-hover rounded-sm px-1.5 py-0.5 text-[10px] text-[var(--console-text-secondary)] hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
    >
      {children}
    </button>
  );
}

export function SessionFilterAside({
  fileChangeSummary,
  baseDirectory,
  onJumpToAnchor,
  ...panelProps
}: SessionFilterPanelProps & {
  fileChangeSummary: FileChangeSummary;
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
}) {
  useLocale();

  return (
    <ScrollArea
      as="aside"
      capThumb
      className="hidden min-[1280px]:sticky min-[1280px]:top-4 min-[1280px]:col-start-2 min-[1280px]:row-start-1 min-[1280px]:flex min-[1280px]:-mr-3 min-[1280px]:max-h-[calc(100dvh-6rem)]"
      viewportClassName="min-[1280px]:max-h-[calc(100dvh-6rem)] min-[1280px]:overflow-y-auto min-[1280px]:overscroll-contain min-[1280px]:pr-3"
    >
      <div className="space-y-4">
        <SessionFilterPanel {...panelProps} />
        <FileChangeTracker
          summary={fileChangeSummary}
          baseDirectory={baseDirectory}
          onJumpToAnchor={onJumpToAnchor}
        />
      </div>
    </ScrollArea>
  );
}
