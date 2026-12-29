/**
 * One calendar day on the project timeline: a group row with the day's counts,
 * then each main session row with its sub-sessions.
 */
import { For, Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SessionReference } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import type { AgentCatalog } from "../../lib/agents";
import {
  isRowExpanded,
  type SubSessionMode,
  type TimelinePageDay,
} from "../../lib/session-timeline";
import { TimelineSessionRow } from "./TimelineSessionRow";

export function TimelineDayGroup(props: {
  day: TimelinePageDay;
  mode: SubSessionMode;
  openIds: ReadonlySet<string>;
  agentCatalog: AgentCatalog;
  onToggle: (routeKey: string) => void;
  onOpen: (reference: SessionReference) => void;
}): JSX.Element {
  return (
    <>
      <tbody data-scroll-group={props.day.label} class="block md:table-row-group">
        <tr class="block md:table-row">
          <th
            scope="colgroup"
            colspan={5}
            class="block border-b border-[var(--console-border)] bg-[var(--console-bg)] px-3.5 py-[7px] text-left text-xs font-normal text-[var(--console-muted)] tabular-nums md:table-cell md:px-[18px]"
          >
            {t("{0} · {1} main sessions", [props.day.label, props.day.mainCount])}
            <Show when={props.day.subCount > 0}>
              {t(" · {0} sub-sessions", [props.day.subCount])}
            </Show>
          </th>
        </tr>
      </tbody>
      <For each={props.day.rows}>
        {(row) => (
          <TimelineSessionRow
            row={row}
            mode={props.mode}
            expanded={isRowExpanded(row, props.mode, props.openIds)}
            agentCatalog={props.agentCatalog}
            onToggle={props.onToggle}
            onOpen={props.onOpen}
          />
        )}
      </For>
    </>
  );
}
