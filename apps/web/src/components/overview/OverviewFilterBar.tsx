/**
 * The overview hero: which range the cards cover, plus the source and agent pickers.
 *
 * Which project the dashboard covers is decided by navigation (the sidebar),
 * not by a control inside the page — so there is no scope switcher here. The
 * time range itself is changed from the page bar.
 */
import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import type { AgentCatalog } from "../../lib/agents";
import type { TimeWindow, TimeWindowPreset } from "../../lib/time-window";
import { NativeSelect } from "../ui/native-select";

const ALL_AGENTS = "__all__";

const PRESET_TITLE: Record<TimeWindowPreset, string> = {
  "7d": "Last 7 days",
  "14d": "Last 14 days",
  "30d": "Last 30 days",
  "90d": "Last 90 days",
  all: "All time",
  custom: "Custom range",
};

export function OverviewFilterBar(props: {
  agent?: string;
  onAgentChange?: (agent?: string) => void;
  agentCatalog: AgentCatalog;
  scopeCounts?: { projects: number; agents: number };
  window: TimeWindow | null;
  rangePreset: TimeWindowPreset | null;
  sourcePicker?: JSX.Element;
}): JSX.Element {
  const details = createMemo(() => {
    const win = props.window;
    const bounded = win && win.days !== 0 && win.from != null && win.to != null;
    return [
      props.scopeCounts ? t("{0} agents", [props.scopeCounts.agents]) : null,
      props.scopeCounts ? t("{0} projects", [props.scopeCounts.projects]) : null,
      bounded && win.days ? t("Compared with the previous {0} days", [win.days]) : null,
    ].filter(Boolean);
  });

  return (
    <div class="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
      <div class="flex min-w-0 flex-col gap-1">
        <h2 class="console-display text-2xl leading-tight font-light text-[var(--console-text)] sm:text-[28px]">
          {t(PRESET_TITLE[props.rangePreset ?? "all"])}
        </h2>
        <p class="min-h-4 text-xs leading-4 text-[var(--console-muted)] tabular-nums">
          {details().length > 0 ? details().join(" · ") : "\u00a0"}
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        {props.sourcePicker}
        <Show when={props.onAgentChange}>
          <NativeSelect
            aria-label={t("Filter by agent")}
            value={props.agent ?? ALL_AGENTS}
            onChange={(event) =>
              props.onAgentChange?.(
                event.currentTarget.value === ALL_AGENTS ? undefined : event.currentTarget.value,
              )
            }
            class="h-7 rounded-lg border-[var(--console-border)] bg-[var(--console-bg)] py-0 pl-3 text-xs font-medium shadow-[var(--shadow-raised)]"
          >
            <option value={ALL_AGENTS}>{t("All agents")}</option>
            <For each={props.agentCatalog.active} keyed={(entry) => entry.name}>
              {(entry) => <option value={entry().name.toLowerCase()}>{entry().displayName}</option>}
            </For>
          </NativeSelect>
        </Show>
      </div>
    </div>
  );
}
