import type { ReactNode } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import type { DashboardTotals } from "@codesesh/contract";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import {
  formatCompact,
  formatDelta,
  formatInt,
  formatRelativeTime,
  formatShare,
  formatUsd,
} from "../../lib/format";
import { cn } from "../../lib/utils";
import { AnimatedMetricValue, compactUnitKey } from "../ui/animated-number";

function Kpi({
  label,
  badge,
  value,
  detail,
  warning = false,
  className,
}: {
  label: string;
  badge?: string;
  value: ReactNode;
  detail: string;
  warning?: boolean;
  className?: string;
}) {
  return (
    <section
      className={cn(
        "flex min-w-0 flex-col gap-1 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2.5 shadow-[var(--shadow-raised)] sm:px-4 sm:py-3.5",
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2 text-xs text-[var(--console-muted)]">
        <h3 className="font-normal">{label}</h3>
        {badge ? (
          <span className="rounded-full bg-[var(--console-warning-bg)] px-2 text-[11px] font-medium text-[var(--console-warning)]">
            {badge}
          </span>
        ) : null}
      </div>
      <p className="console-mono truncate text-[19px] leading-[1.25] font-light tracking-[-0.01em] text-[var(--console-text)] tabular-nums sm:text-[22px]">
        {value}
      </p>
      <p
        className={cn(
          "truncate text-[11px] tabular-nums",
          warning ? "font-medium text-[var(--console-warning)]" : "text-[var(--console-muted)]",
        )}
      >
        {detail || "—"}
      </p>
    </section>
  );
}

export function OverviewProjectKpis({
  totals,
  rangeDays,
  agentCatalog,
}: {
  totals: DashboardTotals;
  rangeDays?: number;
  agentCatalog: AgentCatalog;
}) {
  useLocale();

  const previous = totals.previous;
  const join = (...parts: (string | null)[]) => parts.filter(Boolean).join(" · ");
  const delta = (current: number, base: number | undefined) =>
    base === undefined ? null : formatDelta(current, base);
  const latestAgent = totals.latestActivityAgent
    ? (findAgent(agentCatalog, totals.latestActivityAgent)?.displayName ??
      totals.latestActivityAgent)
    : null;

  return (
    <div
      aria-label={t("Usage summary")}
      role="group"
      className="grid grid-cols-2 gap-2.5 sm:grid-cols-[repeat(auto-fit,minmax(170px,1fr))] sm:gap-3"
    >
      <Kpi
        label={t("Sessions")}
        value={<AnimatedMetricValue value={totals.sessions} format={formatInt} />}
        detail={join(
          delta(totals.sessions, previous?.sessions),
          rangeDays ? t("{0}/day", [(totals.sessions / rangeDays).toFixed(1)]) : null,
        )}
      />
      <Kpi
        label={t("Messages")}
        value={<AnimatedMetricValue value={totals.messages} format={formatInt} />}
        detail={join(
          delta(totals.messages, previous?.messages),
          totals.sessions > 0
            ? t("{0}/session", [(totals.messages / totals.sessions).toFixed(1)])
            : null,
        )}
      />
      <Kpi
        label={t("Tokens")}
        value={
          <AnimatedMetricValue
            value={totals.tokens}
            format={formatCompact}
            unitKey={compactUnitKey(totals.tokens)}
          />
        }
        detail={join(
          delta(totals.tokens, previous?.tokens),
          totals.tokens > 0
            ? t("Cache hit {0}", [formatShare(totals.cacheReadTokens / totals.tokens)])
            : null,
        )}
      />
      <Kpi
        label={t("Cost")}
        badge={totals.costEstimated > 0 ? t("Estimated") : undefined}
        value={<AnimatedMetricValue value={totals.cost} format={formatUsd} />}
        detail={join(delta(totals.cost, previous?.cost))}
        warning={previous?.cost !== undefined && totals.cost > previous.cost}
      />
      <Kpi
        label={t("Latest Activity")}
        value={totals.latestActivity ? formatRelativeTime(totals.latestActivity) : "—"}
        detail={latestAgent ?? ""}
        className="col-span-2 sm:col-span-1"
      />
    </div>
  );
}
