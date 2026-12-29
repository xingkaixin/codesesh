import { Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { DashboardTotals } from "@codesesh/contract";
import { t } from "../../i18n/translate";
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

function Kpi(props: {
  label: string;
  badge?: string;
  value: JSX.Element;
  detail: string;
  warning?: boolean;
  class?: string;
}): JSX.Element {
  return (
    <section
      class={cn(
        "flex min-w-0 flex-col gap-1 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2.5 shadow-[var(--shadow-raised)] sm:px-4 sm:py-3.5",
        props.class,
      )}
    >
      <div class="flex items-center justify-between gap-2 text-xs text-[var(--console-muted)]">
        <h3 class="font-normal">{props.label}</h3>
        <Show when={props.badge}>
          {(badge) => (
            <span class="rounded-full bg-[var(--console-warning-bg)] px-2 text-[11px] font-medium text-[var(--console-warning)]">
              {badge()}
            </span>
          )}
        </Show>
      </div>
      <p class="console-mono truncate text-[19px] leading-[1.25] font-light tracking-[-0.01em] text-[var(--console-text)] tabular-nums sm:text-[22px]">
        {props.value}
      </p>
      <p
        class={cn(
          "truncate text-[11px] tabular-nums",
          props.warning
            ? "font-medium text-[var(--console-warning)]"
            : "text-[var(--console-muted)]",
        )}
      >
        {props.detail || "—"}
      </p>
    </section>
  );
}

export function OverviewProjectKpis(props: {
  totals: DashboardTotals;
  rangeDays?: number;
  agentCatalog: AgentCatalog;
}): JSX.Element {
  const join = (...parts: (string | null)[]) => parts.filter(Boolean).join(" · ");
  const delta = (current: number, base: number | undefined) =>
    base === undefined ? null : formatDelta(current, base);
  const latestAgent = () => {
    const agent = props.totals.latestActivityAgent;
    return agent ? (findAgent(props.agentCatalog, agent)?.displayName ?? agent) : null;
  };

  return (
    <div
      aria-label={t("Usage summary")}
      role="group"
      class="grid grid-cols-2 gap-2.5 sm:grid-cols-[repeat(auto-fit,minmax(170px,1fr))] sm:gap-3"
    >
      <Kpi
        label={t("Sessions")}
        value={<AnimatedMetricValue value={props.totals.sessions} format={formatInt} />}
        detail={join(
          delta(props.totals.sessions, props.totals.previous?.sessions),
          props.rangeDays
            ? t("{0}/day", [(props.totals.sessions / props.rangeDays).toFixed(1)])
            : null,
        )}
      />
      <Kpi
        label={t("Messages")}
        value={<AnimatedMetricValue value={props.totals.messages} format={formatInt} />}
        detail={join(
          delta(props.totals.messages, props.totals.previous?.messages),
          props.totals.sessions > 0
            ? t("{0}/session", [(props.totals.messages / props.totals.sessions).toFixed(1)])
            : null,
        )}
      />
      <Kpi
        label={t("Tokens")}
        value={
          <AnimatedMetricValue
            value={props.totals.tokens}
            format={formatCompact}
            unitKey={compactUnitKey(props.totals.tokens)}
          />
        }
        detail={join(
          delta(props.totals.tokens, props.totals.previous?.tokens),
          props.totals.tokens > 0
            ? t("Cache hit {0}", [formatShare(props.totals.cacheReadTokens / props.totals.tokens)])
            : null,
        )}
      />
      <Kpi
        label={t("Cost")}
        badge={props.totals.costEstimated > 0 ? t("Estimated") : undefined}
        value={<AnimatedMetricValue value={props.totals.cost} format={formatUsd} />}
        detail={join(delta(props.totals.cost, props.totals.previous?.cost))}
        warning={
          props.totals.previous?.cost !== undefined &&
          props.totals.cost > props.totals.previous.cost
        }
      />
      <Kpi
        label={t("Latest Activity")}
        value={props.totals.latestActivity ? formatRelativeTime(props.totals.latestActivity) : "—"}
        detail={latestAgent() ?? ""}
        class="col-span-2 sm:col-span-1"
      />
    </div>
  );
}
