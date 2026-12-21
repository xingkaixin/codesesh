import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
/**
 * One main session on the project timeline. Its numbers are inclusive of every
 * sub-session, which the "incl. sub-sessions" note makes visible; the mode only
 * decides whether those sub-sessions can be revealed.
 */
import { useId } from "react";
import type { SessionReference } from "@codesesh/contract";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { formatClockTime, formatCompact, formatInt, formatUsd } from "../../lib/format";
import type { SubSessionMode, TimelineRow } from "../../lib/session-timeline";
import { cn } from "../../lib/utils";
import { AgentIcon } from "../AgentIcon";
import { SmartTagChips } from "../SmartTagChips";
import { ChevronDown, GitBranch } from "../ui/icons";
import { TIMELINE_CELL_CLASS, TIMELINE_TIME_CLASS } from "./timeline-cells";
import { TimelineChildPanel } from "./TimelineChildPanel";

export function TimelineSessionRow({
  row,
  mode,
  expanded,
  agentCatalog,
  onToggle,
  onOpen,
}: {
  row: TimelineRow;
  mode: SubSessionMode;
  expanded: boolean;
  agentCatalog: AgentCatalog;
  onToggle: (routeKey: string) => void;
  onOpen: (reference: SessionReference) => void;
}) {
  useLocale();

  const panelId = useId();
  const agent = findAgent(agentCatalog, row.agentKey);
  const agentName = agent?.displayName ?? row.agentKey;
  const hasChildren = row.childCount > 0;

  return (
    <>
      <tbody className="block md:table-row-group">
        <tr className="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-x-2.5 gap-y-1.5 border-b border-[var(--console-border)] px-3.5 py-3 motion-hover hover:bg-[var(--console-surface-muted)] md:table-row md:border-b-0 md:p-0">
          <td className={cn(TIMELINE_CELL_CLASS, TIMELINE_TIME_CLASS, "hidden md:table-cell")}>
            {formatClockTime(row.time)}
          </td>
          <td
            className={cn(
              "block min-w-0 p-0 md:table-cell md:max-w-0 md:min-w-[240px]",
              "md:border-b md:border-[var(--console-border)] md:px-3 md:py-2.5 md:align-middle",
            )}
          >
            <button
              type="button"
              onClick={() => onOpen(row.reference)}
              className="block w-full min-w-0 rounded-sm text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              <span className="flex min-w-0 items-center gap-1.5 leading-[1.35] font-medium">
                {row.isOrphan ? (
                  <span className="console-mono inline-flex h-[18px] shrink-0 items-center rounded-[5px] border border-[var(--console-border-strong)] px-1.5 text-[10px] font-normal text-[var(--console-muted)]">
                    {t("Unmounted")}
                  </span>
                ) : null}
                {agent?.icon ? (
                  <AgentIcon
                    icon={agent.icon}
                    iconColored={agent.iconColored}
                    alt=""
                    className="size-3.5 shrink-0 object-contain"
                  />
                ) : null}
                <span className="truncate">{row.title}</span>
              </span>
              <span className="mt-0.5 block truncate text-[11px] leading-[1.4] text-[var(--console-muted)] tabular-nums">
                {agentName} · {formatInt(row.messageCount)} {t("msgs ·")}{" "}
                {formatCompact(row.tokens)} {t("tok")}
                {hasChildren ? t(" · {0} sub-sessions", [row.childCount]) : ""}
              </span>
            </button>
          </td>
          <td className="console-mono row-start-1 col-start-2 flex flex-col items-end gap-0.5 p-0 text-right text-xs whitespace-nowrap md:hidden">
            <span className="text-[11px] text-[var(--console-muted)]">
              {formatClockTime(row.time)}
            </span>
            <span className="font-medium text-[var(--console-text)]">{formatUsd(row.cost)}</span>
          </td>
          <td
            className={cn(
              "col-span-2 block p-0 md:table-cell",
              "md:border-b md:border-[var(--console-border)] md:px-3 md:py-2.5 md:align-middle",
              row.tags.length === 0 && row.customTags.length === 0 && "hidden md:table-cell",
            )}
          >
            <SmartTagChips tags={row.tags} customTags={row.customTags} limit={3} />
          </td>
          <td
            className={cn(
              "col-span-2 block p-0 md:table-cell",
              "md:border-b md:border-[var(--console-border)] md:px-3 md:py-2.5 md:align-middle",
              !(hasChildren && mode !== "hidden") && "hidden md:table-cell",
            )}
          >
            {hasChildren && mode !== "hidden" ? (
              <button
                type="button"
                aria-expanded={expanded}
                aria-controls={expanded ? panelId : undefined}
                aria-label={t("{0} sub-sessions", [row.childCount])}
                onClick={() => onToggle(row.routeKey)}
                className={cn(
                  "console-mono motion-hover inline-flex h-6 items-center gap-1.5 rounded-full border bg-[var(--console-surface)] px-2.5 text-[11px] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                  expanded
                    ? "border-[var(--brand-line)] text-[var(--brand)]"
                    : "border-[var(--console-border)] text-[var(--console-muted)] hover:border-[var(--console-border-strong)] hover:text-[var(--console-text)]",
                )}
              >
                <GitBranch aria-hidden="true" className="size-3" />
                {row.childCount}
                <ChevronDown
                  aria-hidden="true"
                  data-open={expanded || undefined}
                  className="motion-chevron size-3"
                />
              </button>
            ) : null}
          </td>
          <td
            className={cn(
              TIMELINE_CELL_CLASS,
              "console-mono hidden pr-[18px] text-right text-xs whitespace-nowrap md:table-cell",
            )}
          >
            {formatUsd(row.cost)}
            {hasChildren ? (
              <span className="block font-sans text-[10px] text-[var(--console-muted)]">
                {t("incl. sub-sessions")}
              </span>
            ) : null}
          </td>
        </tr>
      </tbody>
      {expanded ? <TimelineChildPanel id={panelId} row={row} onOpen={onOpen} /> : null}
    </>
  );
}
