/**
 * One main session on the project timeline. Its numbers are inclusive of every
 * sub-session, which the "incl. sub-sessions" note makes visible; the mode only
 * decides whether those sub-sessions can be revealed.
 */
import { Show, createUniqueId } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SessionReference } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { formatClockTime, formatCompact, formatInt, formatUsd } from "../../lib/format";
import type { SubSessionMode, TimelineRow } from "../../lib/session-timeline";
import { cn } from "../../lib/utils";
import { AgentIcon } from "../AgentIcon";
import { SmartTagChips } from "../SmartTagChips";
import { ChevronDown, GitBranch } from "../ui/icons";
import { TIMELINE_CELL_CLASS, TIMELINE_TIME_CLASS } from "./timeline-cells";
import { TimelineChildPanel } from "./TimelineChildPanel";

export function TimelineSessionRow(props: {
  row: TimelineRow;
  mode: SubSessionMode;
  expanded: boolean;
  agentCatalog: AgentCatalog;
  onToggle: (routeKey: string) => void;
  onOpen: (reference: SessionReference) => void;
}): JSX.Element {
  const panelId = createUniqueId();
  const agent = () => findAgent(props.agentCatalog, props.row.agentKey);
  const agentName = () => agent()?.displayName ?? props.row.agentKey;
  const hasChildren = () => props.row.childCount > 0;

  return (
    <>
      <tbody class="block md:table-row-group">
        <tr class="grid grid-cols-[minmax(0,1fr)_auto] items-start gap-x-2.5 gap-y-1.5 border-b border-[var(--console-border)] px-3.5 py-3 motion-hover hover:bg-[var(--console-surface-muted)] md:table-row md:border-b-0 md:p-0">
          <td class={cn(TIMELINE_CELL_CLASS, TIMELINE_TIME_CLASS, "hidden md:table-cell")}>
            {formatClockTime(props.row.time)}
          </td>
          <td
            class={cn(
              "block min-w-0 p-0 md:table-cell md:max-w-0 md:min-w-[240px]",
              "md:border-b md:border-[var(--console-border)] md:px-3 md:py-2.5 md:align-middle",
            )}
          >
            <button
              type="button"
              onClick={() => props.onOpen(props.row.reference)}
              class="block w-full min-w-0 rounded-sm text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              <span class="flex min-w-0 items-center gap-1.5 leading-[1.35] font-medium">
                <Show when={props.row.isOrphan}>
                  <span class="console-mono inline-flex h-[18px] shrink-0 items-center rounded-[5px] border border-[var(--console-border-strong)] px-1.5 text-[10px] font-normal text-[var(--console-muted)]">
                    {t("Unmounted")}
                  </span>
                </Show>
                <Show when={agent()?.icon}>
                  {(icon) => (
                    <AgentIcon
                      icon={icon()}
                      iconColored={agent()?.iconColored}
                      alt=""
                      class="size-3.5 shrink-0 object-contain"
                    />
                  )}
                </Show>
                <span class="truncate">{props.row.title}</span>
              </span>
              <span class="mt-0.5 block truncate text-[11px] leading-[1.4] text-[var(--console-muted)] tabular-nums">
                {agentName()} · {formatInt(props.row.messageCount)} {t("msgs ·")}{" "}
                {formatCompact(props.row.tokens)} {t("tok")}
                {hasChildren() ? t(" · {0} sub-sessions", [props.row.childCount]) : ""}
              </span>
            </button>
          </td>
          <td class="console-mono row-start-1 col-start-2 flex flex-col items-end gap-0.5 p-0 text-right text-xs whitespace-nowrap md:hidden">
            <span class="text-[11px] text-[var(--console-muted)]">
              {formatClockTime(props.row.time)}
            </span>
            <span class="font-medium text-[var(--console-text)]">{formatUsd(props.row.cost)}</span>
          </td>
          <td
            class={cn(
              "col-span-2 block p-0 md:table-cell",
              "md:border-b md:border-[var(--console-border)] md:px-3 md:py-2.5 md:align-middle",
              props.row.tags.length === 0 && "hidden md:table-cell",
            )}
          >
            <SmartTagChips tags={props.row.tags} limit={3} />
          </td>
          <td
            class={cn(
              "col-span-2 block p-0 md:table-cell",
              "md:border-b md:border-[var(--console-border)] md:px-3 md:py-2.5 md:align-middle",
              !(hasChildren() && props.mode !== "hidden") && "hidden md:table-cell",
            )}
          >
            <Show when={hasChildren() && props.mode !== "hidden"}>
              <button
                type="button"
                aria-expanded={props.expanded ? "true" : "false"}
                aria-controls={props.expanded ? panelId : undefined}
                aria-label={t("{0} sub-sessions", [props.row.childCount])}
                onClick={() => props.onToggle(props.row.routeKey)}
                class={cn(
                  "console-mono motion-hover inline-flex h-6 items-center gap-1.5 rounded-full border bg-[var(--console-surface)] px-2.5 text-[11px] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                  props.expanded
                    ? "border-[var(--brand-line)] text-[var(--brand)]"
                    : "border-[var(--console-border)] text-[var(--console-muted)] hover:border-[var(--console-border-strong)] hover:text-[var(--console-text)]",
                )}
              >
                <GitBranch aria-hidden="true" class="size-3" />
                {props.row.childCount}
                <ChevronDown
                  aria-hidden="true"
                  data-open={props.expanded || undefined}
                  class="motion-chevron size-3"
                />
              </button>
            </Show>
          </td>
          <td
            class={cn(
              TIMELINE_CELL_CLASS,
              "console-mono hidden pr-[18px] text-right text-xs whitespace-nowrap md:table-cell",
            )}
          >
            {formatUsd(props.row.cost)}
            <Show when={hasChildren()}>
              <span class="block font-sans text-[10px] text-[var(--console-muted)]">
                {t("incl. sub-sessions")}
              </span>
            </Show>
          </td>
        </tr>
      </tbody>
      <Show when={props.expanded}>
        <TimelineChildPanel id={panelId} row={props.row} onOpen={props.onOpen} />
      </Show>
    </>
  );
}
