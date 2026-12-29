import { For, Show, createMemo, createSignal } from "solid-js";
import { Dynamic, type JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import {
  ChevronDown,
  ChevronUp,
  FilePenLine,
  FileSearch,
  FileText,
  LoaderCircle,
  NotebookPen,
  XCircle,
} from "../ui/icons";
import { Collapsible } from "../ui/collapsible";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { SmartMiddleText } from "../ui/smart-middle-text";
import type { FileChangeKind, FileChangeSummary, FileChangeSummaryItem } from "./file-change";
import { formatTrackedPath } from "./path-extract";
import {
  getActivationScrollBehavior,
  type SessionAnchorScrollBehavior,
  type SessionAnchorScrollHandler,
} from "./scroll-behavior";

const SECTION_DEFS = [
  { key: "read", label: "Read", Icon: FileSearch },
  { key: "edit", label: "Edit", Icon: FilePenLine },
  { key: "write", label: "Write", Icon: NotebookPen },
  { key: "delete", label: "Delete", Icon: XCircle },
] as const satisfies ReadonlyArray<{
  key: FileChangeKind;
  label: string;
  Icon: typeof LoaderCircle;
}>;

export function getFileTrackerItemCount(summary: FileChangeSummary) {
  return summary.read.length + summary.edit.length + summary.write.length + summary.delete.length;
}

export function FileChangeTracker(props: {
  summary: FileChangeSummary;
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
  embedded?: boolean;
}): JSX.Element {
  const sections = createMemo(() =>
    SECTION_DEFS.filter((section) => props.summary[section.key].length > 0),
  );

  const renderBody = () => (
    <div class="divide-y divide-[var(--console-border)]">
      <For each={sections()}>
        {(section) => (
          <FileTrackerSection
            label={t(section.label)}
            Icon={section.Icon}
            items={props.summary[section.key]}
            baseDirectory={props.baseDirectory}
            onJumpToAnchor={props.onJumpToAnchor}
          />
        )}
      </For>
    </div>
  );

  return (
    <Show when={sections().length > 0}>
      <Show when={!props.embedded} fallback={renderBody()}>
        <div class="overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]">
          <div class="flex min-h-[43px] items-center justify-between gap-2 border-b border-[var(--console-border)] px-4 py-2.5">
            <span class="flex items-center gap-2 text-xs font-semibold text-[var(--console-text)]">
              <FileText class="size-3.5 text-[var(--console-muted)]" />
              {t("File Tracker")}
            </span>
            <span class="console-mono text-[10.5px] text-[var(--console-muted)]">
              {getFileTrackerItemCount(props.summary)}
            </span>
          </div>
          {renderBody()}
        </div>
      </Show>
    </Show>
  );
}

function FileTrackerSection(props: {
  label: string;
  Icon: typeof LoaderCircle;
  items: FileChangeSummaryItem[];
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
}): JSX.Element {
  const [expanded, setExpanded] = createSignal(false);

  return (
    <div>
      <button
        type="button"
        aria-expanded={expanded() ? "true" : "false"}
        onClick={() => setExpanded((value) => !value)}
        class="motion-hover flex w-full items-center gap-2 px-4 py-2.5 text-left hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset"
      >
        <Dynamic component={props.Icon} class="size-3.5 shrink-0 text-[var(--console-muted)]" />
        <span class="console-mono min-w-0 flex-1 text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--console-text-secondary)]">
          {props.label}
        </span>
        <span class="console-mono shrink-0 text-[10.5px] text-[var(--console-muted)]">
          {props.items.length}
        </span>
        <ChevronDown
          class="motion-chevron size-3.5 shrink-0 text-[var(--console-muted)]"
          data-open={expanded() || undefined}
        />
      </button>
      <Collapsible open={expanded()}>
        {() => (
          <OverflowTooltipGroup>
            <div class="space-y-0.5 pb-2 pr-3 pl-7">
              <For
                each={props.items}
                keyed={(item) => `${item.path}:${item.latestAnchorId || item.latestTime}`}
              >
                {(item) => (
                  <FileTrackerItem
                    item={item()}
                    baseDirectory={props.baseDirectory}
                    onJumpToAnchor={props.onJumpToAnchor}
                  />
                )}
              </For>
            </div>
          </OverflowTooltipGroup>
        )}
      </Collapsible>
    </div>
  );
}

function FileTrackerItem(props: {
  item: FileChangeSummaryItem;
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
}): JSX.Element {
  const [currentIndex, setCurrentIndex] = createSignal(0);

  function jumpToIndex(nextIndex: number, behavior: SessionAnchorScrollBehavior) {
    const total = props.item.anchors.length;
    if (total === 0) return;
    const normalizedIndex = ((nextIndex % total) + total) % total;
    setCurrentIndex(normalizedIndex);
    const anchor = props.item.anchors[normalizedIndex];
    if (anchor) {
      props.onJumpToAnchor(anchor.anchorId, behavior);
    }
  }

  const trackedPath = createMemo(() => formatTrackedPath(props.item.path, props.baseDirectory));

  return (
    <div class="flex items-center gap-2 rounded-sm px-2 py-1.5 motion-hover hover:bg-[var(--console-surface-muted)]">
      <OverflowTooltip
        text={props.item.path}
        always={trackedPath() !== props.item.path}
        class="min-w-0 flex-1"
      >
        <button
          type="button"
          onClick={(event) =>
            jumpToIndex(currentIndex(), getActivationScrollBehavior(event.detail))
          }
          class="block w-full min-w-0 text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <SmartMiddleText
            value={trackedPath()}
            mode="path"
            trailingSegments={1}
            emphasizeTail
            class="console-mono text-xs text-[var(--console-muted)]"
          />
        </button>
      </OverflowTooltip>
      <Show
        when={props.item.anchors.length > 1}
        fallback={
          <button
            type="button"
            title={t("Jump to tool call")}
            onClick={(event) => jumpToIndex(0, getActivationScrollBehavior(event.detail))}
            class="console-mono shrink-0 text-[10px] text-[var(--console-muted)]"
          >
            {props.item.count}
          </button>
        }
      >
        <div class="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            aria-label={t("Previous {0}", [props.item.path])}
            onClick={(event) =>
              jumpToIndex(currentIndex() - 1, getActivationScrollBehavior(event.detail))
            }
            class="rounded-sm p-1 text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronUp class="size-3" />
          </button>
          <span
            class="console-mono text-center text-[10px] text-[var(--console-muted)]"
            style={{ "min-width": `${String(props.item.anchors.length).length * 2 + 1}ch` }}
          >
            {currentIndex() + 1}/{props.item.anchors.length}
          </span>
          <button
            type="button"
            aria-label={t("Next {0}", [props.item.path])}
            onClick={(event) =>
              jumpToIndex(currentIndex() + 1, getActivationScrollBehavior(event.detail))
            }
            class="rounded-sm p-1 text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronDown class="size-3" />
          </button>
        </div>
      </Show>
    </div>
  );
}
