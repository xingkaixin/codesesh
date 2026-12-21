import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { useState } from "react";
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

export function getFileTrackerItemCount(summary: FileChangeSummary) {
  return summary.read.length + summary.edit.length + summary.write.length + summary.delete.length;
}

export function FileChangeTracker({
  summary,
  baseDirectory,
  onJumpToAnchor,
  embedded = false,
}: {
  summary: FileChangeSummary;
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
  embedded?: boolean;
}) {
  useLocale();

  const sections = [
    { key: "read" as const, label: t("Read"), Icon: FileSearch, items: summary.read },
    { key: "edit" as const, label: t("Edit"), Icon: FilePenLine, items: summary.edit },
    { key: "write" as const, label: t("Write"), Icon: NotebookPen, items: summary.write },
    { key: "delete" as const, label: t("Delete"), Icon: XCircle, items: summary.delete },
  ].filter((section) => section.items.length > 0) satisfies Array<{
    key: FileChangeKind;
    label: string;
    Icon: typeof LoaderCircle;
    items: FileChangeSummaryItem[];
  }>;

  if (sections.length === 0) return null;

  const body = (
    <div className="divide-y divide-[var(--console-border)]">
      {sections.map(({ key, label, Icon, items }) => (
        <FileTrackerSection
          key={key}
          label={label}
          Icon={Icon}
          items={items}
          baseDirectory={baseDirectory}
          onJumpToAnchor={onJumpToAnchor}
        />
      ))}
    </div>
  );

  if (embedded) return body;

  const totalItems = getFileTrackerItemCount(summary);

  return (
    <div className="overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]">
      <div className="flex min-h-[43px] items-center justify-between gap-2 border-b border-[var(--console-border)] px-4 py-2.5">
        <span className="flex items-center gap-2 text-xs font-semibold text-[var(--console-text)]">
          <FileText className="size-3.5 text-[var(--console-muted)]" />
          {t("File Tracker")}
        </span>
        <span className="console-mono text-[10.5px] text-[var(--console-muted)]">{totalItems}</span>
      </div>
      {body}
    </div>
  );
}

function FileTrackerSection({
  label,
  Icon,
  items,
  baseDirectory,
  onJumpToAnchor,
}: {
  label: string;
  Icon: typeof LoaderCircle;
  items: FileChangeSummaryItem[];
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
}) {
  useLocale();

  const [expanded, setExpanded] = useState(false);

  return (
    <div>
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((value) => !value)}
        className="motion-hover flex w-full items-center gap-2 px-4 py-2.5 text-left hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset"
      >
        <Icon className="size-3.5 shrink-0 text-[var(--console-muted)]" />
        <span className="console-mono min-w-0 flex-1 text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--console-text-secondary)]">
          {label}
        </span>
        <span className="console-mono shrink-0 text-[10.5px] text-[var(--console-muted)]">
          {items.length}
        </span>
        <ChevronDown
          className="motion-chevron size-3.5 shrink-0 text-[var(--console-muted)]"
          data-open={expanded || undefined}
        />
      </button>
      <Collapsible open={expanded}>
        {() => (
          <OverflowTooltipGroup>
            <div className="space-y-0.5 pb-2 pr-3 pl-7">
              {items.map((item) => (
                <FileTrackerItem
                  key={`${item.path}:${item.latestAnchorId || item.latestTime}`}
                  item={item}
                  baseDirectory={baseDirectory}
                  onJumpToAnchor={onJumpToAnchor}
                />
              ))}
            </div>
          </OverflowTooltipGroup>
        )}
      </Collapsible>
    </div>
  );
}

function FileTrackerItem({
  item,
  baseDirectory,
  onJumpToAnchor,
}: {
  item: FileChangeSummaryItem;
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
}) {
  useLocale();

  const [currentIndex, setCurrentIndex] = useState(0);

  function jumpToIndex(nextIndex: number, behavior: SessionAnchorScrollBehavior) {
    const total = item.anchors.length;
    if (total === 0) return;
    const normalizedIndex = ((nextIndex % total) + total) % total;
    setCurrentIndex(normalizedIndex);
    const anchor = item.anchors[normalizedIndex];
    if (anchor) {
      onJumpToAnchor(anchor.anchorId, behavior);
    }
  }

  const trackedPath = formatTrackedPath(item.path, baseDirectory);

  return (
    <div className="flex items-center gap-2 rounded-sm px-2 py-1.5 motion-hover hover:bg-[var(--console-surface-muted)]">
      <OverflowTooltip
        text={item.path}
        always={trackedPath !== item.path}
        className="min-w-0 flex-1"
      >
        <button
          type="button"
          onClick={(event) => jumpToIndex(currentIndex, getActivationScrollBehavior(event.detail))}
          className="block w-full min-w-0 text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <SmartMiddleText
            value={trackedPath}
            mode="path"
            trailingSegments={1}
            emphasizeTail
            className="console-mono text-xs text-[var(--console-muted)]"
          />
        </button>
      </OverflowTooltip>
      {item.anchors.length > 1 ? (
        <div className="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            aria-label={t("Previous {0}", [item.path])}
            onClick={(event) =>
              jumpToIndex(currentIndex - 1, getActivationScrollBehavior(event.detail))
            }
            className="rounded-sm p-1 text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronUp className="size-3" />
          </button>
          <span
            className="console-mono text-center text-[10px] text-[var(--console-muted)]"
            style={{ minWidth: `${String(item.anchors.length).length * 2 + 1}ch` }}
          >
            {currentIndex + 1}/{item.anchors.length}
          </span>
          <button
            type="button"
            aria-label={t("Next {0}", [item.path])}
            onClick={(event) =>
              jumpToIndex(currentIndex + 1, getActivationScrollBehavior(event.detail))
            }
            className="rounded-sm p-1 text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <ChevronDown className="size-3" />
          </button>
        </div>
      ) : (
        <button
          type="button"
          title={t("Jump to tool call")}
          onClick={(event) => jumpToIndex(0, getActivationScrollBehavior(event.detail))}
          className="console-mono shrink-0 text-[10px] text-[var(--console-muted)]"
        >
          {item.count}
        </button>
      )}
    </div>
  );
}
