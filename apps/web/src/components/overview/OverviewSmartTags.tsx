import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { DashboardSmartTagStat, SmartTag } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { formatInt, formatUsd } from "../../lib/format";
import { cn } from "../../lib/utils";
import { Panel } from "../ui/panel";

const ROW_GRID_CLASS =
  "grid grid-cols-[minmax(0,1fr)_auto_auto] items-baseline gap-x-2 gap-y-1.5 sm:grid-cols-[9rem_minmax(4rem,1fr)_minmax(5.5rem,auto)_minmax(4rem,auto)] sm:gap-x-3";

export function OverviewSmartTags(props: {
  distribution: readonly DashboardSmartTagStat[];
  onSelectTag?: (tag: SmartTag) => void;
}): JSX.Element {
  const hasCost = createMemo(() => props.distribution.some((entry) => entry.cost > 0));
  const maxValue = createMemo(() =>
    Math.max(...props.distribution.map((entry) => (hasCost() ? entry.cost : entry.sessions)), 0),
  );

  return (
    <Panel
      role="region"
      aria-label={t("Work types")}
      data-testid="overview-smart-tags"
      class="relative flex flex-col"
    >
      <div class="flex min-h-12 items-center gap-3 border-b border-[var(--console-border)] px-[18px] py-2.5">
        <h3 class="text-sm font-semibold text-[var(--console-text)]">{t("Work types")}</h3>
        <Show when={props.distribution.length > 0}>
          <span class="ml-auto text-xs text-[var(--console-muted)] tabular-nums">
            {t("{0} tags", [formatInt(props.distribution.length)])}
          </span>
        </Show>
      </div>
      <Show
        when={props.distribution.length > 0}
        fallback={
          <p class="px-[18px] py-8 text-center text-sm text-[var(--console-muted)]">
            {t("No tagged sessions")}
          </p>
        }
      >
        <ul class="divide-y divide-[var(--console-border)] px-[18px] py-1">
          <For each={props.distribution} keyed={(entry) => entry.tag}>
            {(entry) => {
              const widthPercent = () => {
                const metric = hasCost() ? entry().cost : entry().sessions;
                const max = maxValue();
                return max > 0 && metric > 0 ? Math.max((metric / max) * 100, 2) : 0;
              };
              const colorVar = () => `var(--tag-${entry().tag}-bar)`;
              const tagLabel = () => t(entry().tag);
              const renderRowContent = () => (
                <>
                  <span class="col-start-1 row-start-1 flex min-w-0 items-center gap-2">
                    <span
                      aria-hidden="true"
                      class="size-2 shrink-0 rounded-[2px]"
                      style={{ background: colorVar() }}
                    />
                    <span class="truncate text-xs font-medium text-[var(--console-text)]">
                      {tagLabel()}
                    </span>
                  </span>
                  <span
                    aria-hidden="true"
                    class="col-span-3 row-start-2 h-2 min-w-0 self-center overflow-hidden rounded-full bg-[var(--console-surface-muted)] sm:col-span-1 sm:col-start-2 sm:row-start-1"
                  >
                    <Show when={widthPercent() > 0}>
                      <span
                        class="block h-full rounded-full transition-[width] duration-200"
                        style={{ width: `${widthPercent()}%`, background: colorVar() }}
                      />
                    </Show>
                  </span>
                  <span class="console-mono col-start-2 row-start-1 shrink-0 text-right text-[11px] whitespace-nowrap text-[var(--console-muted)] tabular-nums sm:col-start-3">
                    {t("{0} sessions", [formatInt(entry().sessions)])}
                  </span>
                  <span class="console-mono col-start-3 row-start-1 shrink-0 text-right text-xs font-medium whitespace-nowrap text-[var(--console-text)] tabular-nums sm:col-start-4">
                    {hasCost() ? formatUsd(entry().cost) : "—"}
                  </span>
                </>
              );

              return (
                <li data-testid="overview-smart-tag-row">
                  <Show
                    when={props.onSelectTag}
                    fallback={<div class={cn(ROW_GRID_CLASS, "py-2.5")}>{renderRowContent()}</div>}
                  >
                    <button
                      type="button"
                      aria-label={t("Search {0} sessions", [tagLabel()])}
                      onClick={() => props.onSelectTag?.(entry().tag)}
                      class={cn(
                        ROW_GRID_CLASS,
                        "rounded-sm py-2.5 text-left motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                        "-mx-2 w-[calc(100%+1rem)] px-2",
                      )}
                    >
                      {renderRowContent()}
                    </button>
                  </Show>
                </li>
              );
            }}
          </For>
        </ul>
      </Show>
    </Panel>
  );
}
