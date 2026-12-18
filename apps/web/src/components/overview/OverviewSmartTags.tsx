import type { DashboardSmartTagStat, SmartTag } from "@codesesh/contract";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { formatInt, formatUsd } from "../../lib/format";
import { cn } from "../../lib/utils";
import { Panel } from "../ui/panel";

export function OverviewSmartTags({
  distribution,
  onSelectTag,
}: {
  distribution: readonly DashboardSmartTagStat[];
  onSelectTag?: (tag: SmartTag) => void;
}) {
  useLocale();

  const hasCost = distribution.some((entry) => entry.cost > 0);
  const maxValue = Math.max(
    ...distribution.map((entry) => (hasCost ? entry.cost : entry.sessions)),
    0,
  );

  return (
    <Panel
      role="region"
      aria-label={t("Work types")}
      data-testid="overview-smart-tags"
      className="relative flex flex-col"
    >
      <div className="flex min-h-12 items-center gap-3 border-b border-[var(--console-border)] px-[18px] py-2.5">
        <h3 className="text-sm font-semibold text-[var(--console-text)]">{t("Work types")}</h3>
        {distribution.length > 0 ? (
          <span className="ml-auto text-xs text-[var(--console-muted)] tabular-nums">
            {t("{0} tags", [formatInt(distribution.length)])}
          </span>
        ) : null}
      </div>
      {distribution.length === 0 ? (
        <p className="px-[18px] py-8 text-center text-sm text-[var(--console-muted)]">
          {t("No tagged sessions")}
        </p>
      ) : (
        <ul className="divide-y divide-[var(--console-border)] px-[18px] py-1">
          {distribution.map((entry) => {
            const metric = hasCost ? entry.cost : entry.sessions;
            const widthPercent =
              maxValue > 0 && metric > 0 ? Math.max((metric / maxValue) * 100, 2) : 0;
            const colorVar = `var(--tag-${entry.tag}-bar)`;
            const tagLabel = t(entry.tag);
            const rowContent = (
              <>
                <span className="col-start-1 row-start-1 flex min-w-0 items-center gap-2">
                  <span
                    aria-hidden="true"
                    className="size-2 shrink-0 rounded-[2px]"
                    style={{ background: colorVar }}
                  />
                  <span className="truncate text-xs font-medium text-[var(--console-text)]">
                    {tagLabel}
                  </span>
                </span>
                <span
                  aria-hidden="true"
                  className="col-span-3 row-start-2 h-2 min-w-0 self-center overflow-hidden rounded-full bg-[var(--console-surface-muted)] sm:col-span-1 sm:col-start-2 sm:row-start-1"
                >
                  {widthPercent > 0 ? (
                    <span
                      className="block h-full rounded-full transition-[width] duration-200"
                      style={{ width: `${widthPercent}%`, background: colorVar }}
                    />
                  ) : null}
                </span>
                <span className="console-mono col-start-2 row-start-1 shrink-0 text-right text-[11px] whitespace-nowrap text-[var(--console-muted)] tabular-nums sm:col-start-3">
                  {t("{0} sessions", [formatInt(entry.sessions)])}
                </span>
                <span className="console-mono col-start-3 row-start-1 shrink-0 text-right text-xs font-medium whitespace-nowrap text-[var(--console-text)] tabular-nums sm:col-start-4">
                  {hasCost ? formatUsd(entry.cost) : "—"}
                </span>
              </>
            );
            const rowGridClass =
              "grid grid-cols-[minmax(0,1fr)_auto_auto] items-baseline gap-x-2 gap-y-1.5 sm:grid-cols-[9rem_minmax(4rem,1fr)_minmax(5.5rem,auto)_minmax(4rem,auto)] sm:gap-x-3";

            return (
              <li key={entry.tag} data-testid="overview-smart-tag-row">
                {onSelectTag ? (
                  <button
                    type="button"
                    aria-label={t("Search {0} sessions", [tagLabel])}
                    onClick={() => onSelectTag(entry.tag)}
                    className={cn(
                      rowGridClass,
                      "rounded-sm py-2.5 text-left motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                      "-mx-2 w-[calc(100%+1rem)] px-2",
                    )}
                  >
                    {rowContent}
                  </button>
                ) : (
                  <div className={cn(rowGridClass, "py-2.5")}>{rowContent}</div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}
