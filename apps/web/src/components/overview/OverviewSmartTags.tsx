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
                <span className="flex w-28 shrink-0 items-center gap-2 sm:w-36">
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
                  className="h-2 min-w-0 flex-1 overflow-hidden rounded-full bg-[var(--console-surface-muted)]"
                >
                  {widthPercent > 0 ? (
                    <span
                      className="block h-full rounded-full transition-[width] duration-200"
                      style={{ width: `${widthPercent}%`, background: colorVar }}
                    />
                  ) : null}
                </span>
                <span className="console-mono w-20 shrink-0 text-right text-[11px] text-[var(--console-muted)] tabular-nums sm:w-24">
                  {t("{0} sessions", [formatInt(entry.sessions)])}
                </span>
                <span className="console-mono w-16 shrink-0 text-right text-xs font-medium text-[var(--console-text)] tabular-nums">
                  {hasCost ? formatUsd(entry.cost) : "—"}
                </span>
              </>
            );

            return (
              <li key={entry.tag} data-testid="overview-smart-tag-row">
                {onSelectTag ? (
                  <button
                    type="button"
                    aria-label={t("Search {0} sessions", [tagLabel])}
                    onClick={() => onSelectTag(entry.tag)}
                    className={cn(
                      "flex w-full items-center gap-3 rounded-sm py-2.5 text-left motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                      "-mx-2 w-[calc(100%+1rem)] px-2",
                    )}
                  >
                    {rowContent}
                  </button>
                ) : (
                  <div className="flex items-center gap-3 py-2.5">{rowContent}</div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}
