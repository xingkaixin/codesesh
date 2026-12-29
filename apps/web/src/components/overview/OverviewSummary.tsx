/**
 * The three numbers the range is read by — tokens spent, their API value and
 * sessions started — each with its own daily trend, then the token composition
 * the first number is made of.
 */
import { For, Show, createMemo, createUniqueId } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { DashboardDailyBucket, DashboardTotals } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { smoothPath, type ChartPoint } from "../../lib/chart-scale";
import {
  formatCompact,
  formatDelta,
  formatInt,
  formatMonthDay,
  formatShare,
  formatUsd,
} from "../../lib/format";
import { TOKEN_KINDS, bucketTokens, sumTokenKinds } from "../../lib/token-usage";
import { cn } from "../../lib/utils";
import { AnimatedMetricValue, compactUnitKey, MorphText } from "../ui/animated-number";
import { OverflowTooltip } from "../ui/overflow-tooltip";
import { Panel } from "../ui/panel";

const SPARK_WIDTH = 300;
const SPARK_HEIGHT = 40;

function Sparkline(props: {
  values: readonly number[];
  firstLabel: string;
  lastLabel: string;
}): JSX.Element {
  const gradient = createUniqueId();
  const geometry = createMemo(() => {
    const values = props.values;
    if (values.length < 2) return null;
    const max = Math.max(...values);
    const min = Math.min(...values);
    const span = max - min || 1;
    const points = values.map((value, index): ChartPoint => [
      (index / (values.length - 1)) * SPARK_WIDTH,
      4 + (1 - (value - min) / span) * (SPARK_HEIGHT - 8),
    ]);
    return {
      line: smoothPath(points),
      lastY: points.at(-1)![1],
    };
  });

  return (
    <Show when={geometry()}>
      {(geom) => (
        <div aria-hidden="true" class="mt-3">
          <div class="relative">
            <svg
              viewBox={`0 0 ${SPARK_WIDTH} ${SPARK_HEIGHT}`}
              preserveAspectRatio="none"
              class="block h-10 w-full overflow-visible"
            >
              <defs>
                <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0" stop-color="var(--brand)" stop-opacity="0.18" />
                  <stop offset="1" stop-color="var(--brand)" stop-opacity="0" />
                </linearGradient>
              </defs>
              <path
                d={`${geom().line} L${SPARK_WIDTH} ${SPARK_HEIGHT} L0 ${SPARK_HEIGHT} Z`}
                fill={`url(#${gradient})`}
              />
              <path
                d={geom().line}
                fill="none"
                stroke="var(--brand)"
                stroke-width="1.75"
                vector-effect="non-scaling-stroke"
              />
            </svg>
            <span
              class="absolute right-0 size-[7px] translate-x-1/2 translate-y-1/2 rounded-full bg-[var(--brand)] shadow-[0_0_0_2px_var(--console-surface)]"
              style={{ bottom: `${SPARK_HEIGHT - geom().lastY}px` }}
            />
          </div>
          <div class="console-mono mt-1 flex justify-between text-[10px] text-[var(--console-muted)]">
            <span>{props.firstLabel}</span>
            <span>{props.lastLabel}</span>
          </div>
        </div>
      )}
    </Show>
  );
}

function Metric(props: {
  label: string;
  badge?: JSX.Element;
  value: JSX.Element;
  delta: string | null;
  deltaTone?: "neutral" | "warning" | "positive";
  detail?: string;
  divided: boolean;
  children?: JSX.Element;
}): JSX.Element {
  const deltaTone = () => props.deltaTone ?? "neutral";

  return (
    <section
      class={cn(
        "@container/kpi flex min-w-0 flex-col gap-1 px-6 pt-5 pb-4",
        props.divided ? "border-t border-[var(--console-border)] md:border-t-0 md:border-l" : null,
      )}
    >
      <div class="flex min-h-5 items-center gap-1.5 text-xs text-[var(--console-muted)]">
        <h3 class="min-w-0 shrink-0 font-normal whitespace-nowrap">{props.label}</h3>
        {props.badge}
        <Show when={props.delta !== null}>
          <span
            data-testid="overview-kpi-trend"
            class={cn(
              "console-mono ml-auto shrink-0 rounded-full bg-[var(--console-surface-muted)] px-[7px] text-[11px] shadow-[inset_0_0_0_1px_var(--console-border)]",
              deltaTone() === "warning"
                ? "text-[var(--console-warning)]"
                : deltaTone() === "positive"
                  ? "text-[var(--positive)]"
                  : "text-[var(--console-text-secondary)]",
            )}
          >
            <MorphText text={props.delta!} align="center" />
          </span>
        </Show>
      </div>
      <p class="console-mono text-[34px] leading-[1.15] font-light tracking-[-0.02em] whitespace-nowrap text-[var(--console-text)] @max-[290px]/kpi:text-[26px] @max-[220px]/kpi:text-[22px]">
        {props.value}
      </p>
      <Show when={props.detail}>
        {(detail) => (
          <p class="text-[11px] text-[var(--console-muted)] tabular-nums @max-[220px]/kpi:hidden">
            {detail()}
          </p>
        )}
      </Show>
      {props.children}
    </section>
  );
}

export function OverviewSummary(props: {
  totals: DashboardTotals;
  daily: readonly DashboardDailyBucket[];
  rangeDays?: number;
  unmatchedModelCount?: number;
  onOpenPricing?: () => void;
}): JSX.Element {
  const delta = (current: number, base: number | undefined) =>
    base === undefined ? null : formatDelta(current, base);
  const costTone = () => {
    const prevCost = props.totals.previous?.cost;
    return prevCost === undefined
      ? "neutral"
      : props.totals.cost > prevCost
        ? "warning"
        : "positive";
  };
  const join = (...parts: (string | null)[]) => parts.filter(Boolean).join(" · ");

  const first = () => props.daily[0];
  const last = () => props.daily.at(-1);
  const firstLabel = () => {
    const firstBucket = first();
    return firstBucket ? formatMonthDay(firstBucket.date) : "";
  };
  const lastLabel = (value: string) => {
    const lastBucket = last();
    return lastBucket ? `${formatMonthDay(lastBucket.date)} ${value}` : value;
  };

  const dailyTokens = createMemo(() => props.daily.map((bucket) => bucketTokens(bucket)));
  const dailyCosts = createMemo(() => props.daily.map((bucket) => bucket.cost));
  const dailySessions = createMemo(() => props.daily.map((bucket) => bucket.sessions));

  const kinds = createMemo(() => sumTokenKinds(props.daily));
  const kindTotal = createMemo(() => TOKEN_KINDS.reduce((sum, kind) => sum + kinds()[kind.key], 0));
  const compositionLabel = createMemo(() =>
    TOKEN_KINDS.map(
      (kind) => `${t(kind.label)} ${formatShare(kinds()[kind.key] / kindTotal())}`,
    ).join(", "),
  );
  const showEstimatedBadge = () => props.totals.costEstimated > 0;
  const showUnmatchedBadge = () =>
    (props.unmatchedModelCount ?? 0) > 0 && props.onOpenPricing != null;

  return (
    <Panel aria-label={t("Usage summary")} class="overflow-hidden">
      <div class="grid md:grid-cols-3">
        <Metric
          label={t("Tokens")}
          value={
            <AnimatedMetricValue
              value={props.totals.tokens}
              format={formatCompact}
              unitKey={compactUnitKey(props.totals.tokens)}
            />
          }
          delta={delta(props.totals.tokens, props.totals.previous?.tokens)}
          detail={join(
            props.rangeDays
              ? t("{0}/day", [formatCompact(props.totals.tokens / props.rangeDays)])
              : null,
            props.totals.tokens > 0
              ? t("Cache hit {0}", [
                  formatShare(props.totals.cacheReadTokens / props.totals.tokens),
                ])
              : null,
          )}
          divided={false}
        >
          <Sparkline
            values={dailyTokens()}
            firstLabel={firstLabel()}
            lastLabel={lastLabel(last() ? formatCompact(bucketTokens(last()!)) : "")}
          />
        </Metric>
        <Metric
          label={t("API value")}
          badge={
            <Show when={showEstimatedBadge() || showUnmatchedBadge()}>
              <span class="inline-flex shrink-0 items-center gap-1">
                <Show when={showEstimatedBadge()}>
                  <OverflowTooltip
                    always
                    text={t(
                      "API value prices this usage at public model rates where an agent records no cost. It is not a bill.",
                    )}
                  >
                    <span class="inline-flex items-center whitespace-nowrap rounded-full bg-[var(--console-warning-bg)] px-1.5 text-[11px] font-medium text-[var(--console-warning)]">
                      <span class="@max-[280px]/kpi:sr-only">{t("Estimated")}</span>
                      <span aria-hidden="true" class="console-mono hidden @max-[280px]/kpi:inline">
                        ~
                      </span>
                    </span>
                  </OverflowTooltip>
                </Show>
                <Show when={showUnmatchedBadge()}>
                  <button
                    type="button"
                    onClick={() => props.onOpenPricing?.()}
                    aria-haspopup="dialog"
                    aria-label={t("{0} unmatched", [formatCompact(props.unmatchedModelCount ?? 0)])}
                    class="console-mono whitespace-nowrap rounded-full border border-[var(--console-warning-border)] bg-[var(--console-warning-bg)] px-1.5 text-[11px] font-medium text-[var(--console-warning)] hover:bg-[var(--brand-soft)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                  >
                    <span class="@max-[250px]/kpi:hidden">
                      {t("{0} unmatched", [formatCompact(props.unmatchedModelCount ?? 0)])}
                    </span>
                    <span aria-hidden="true" class="hidden @max-[250px]/kpi:inline">
                      {formatCompact(props.unmatchedModelCount ?? 0)}
                    </span>
                  </button>
                </Show>
              </span>
            </Show>
          }
          value={<AnimatedMetricValue value={props.totals.cost} format={formatUsd} />}
          delta={delta(props.totals.cost, props.totals.previous?.cost)}
          deltaTone={costTone()}
          detail={
            props.rangeDays
              ? t("{0}/day", [formatUsd(props.totals.cost / props.rangeDays)])
              : undefined
          }
          divided
        >
          <Sparkline
            values={dailyCosts()}
            firstLabel={firstLabel()}
            lastLabel={lastLabel(last() ? formatUsd(last()!.cost) : "")}
          />
        </Metric>
        <Metric
          label={t("Sessions")}
          value={<AnimatedMetricValue value={props.totals.sessions} format={formatInt} />}
          delta={delta(props.totals.sessions, props.totals.previous?.sessions)}
          detail={join(
            t("{0} messages", [formatInt(props.totals.messages)]),
            props.totals.sessions > 0
              ? t("{0}/session", [(props.totals.messages / props.totals.sessions).toFixed(1)])
              : null,
          )}
          divided
        >
          <Sparkline
            values={dailySessions()}
            firstLabel={firstLabel()}
            lastLabel={lastLabel(last() ? formatInt(last()!.sessions) : "")}
          />
        </Metric>
      </div>

      <div class="border-t border-[var(--console-border)] bg-[var(--console-bg)] px-6 py-4">
        <div class="flex flex-wrap items-baseline justify-between gap-2">
          <h3 class="text-[13px] font-semibold text-[var(--console-text)]">
            {t("Token composition")}
          </h3>
          <span class="console-mono text-[11px] text-[var(--console-muted)]">
            <AnimatedMetricValue
              value={kindTotal()}
              format={formatCompact}
              unitKey={compactUnitKey(kindTotal())}
            />
          </span>
        </div>
        <Show when={kindTotal() > 0}>
          <div role="img" aria-label={compositionLabel()} class="mt-3 flex h-3.5 gap-0.5">
            <For each={TOKEN_KINDS}>
              {(kind) => (
                <Show when={kinds()[kind.key] > 0}>
                  <span
                    class={cn(
                      "min-w-[3px] rounded-[3px] transition-[flex-grow] duration-500 ease-[var(--ease-out)] motion-reduce:transition-none",
                      kind.swatch,
                    )}
                    style={{ flex: `${kinds()[kind.key]} 1 0` }}
                  />
                </Show>
              )}
            </For>
          </div>
        </Show>
        <dl class="mt-3 grid grid-cols-2 gap-x-6 gap-y-3 md:grid-cols-4">
          <For each={TOKEN_KINDS}>
            {(kind) => (
              <div class="min-w-0">
                <dt class="flex items-center gap-2 text-xs text-[var(--console-text-secondary)]">
                  <span aria-hidden="true" class={cn("size-2.5 rounded-[3px]", kind.swatch)} />
                  {t(kind.label)}
                </dt>
                <dd class="console-mono mt-0.5 text-[13px] text-[var(--console-text)]">
                  {formatCompact(kinds()[kind.key])}{" "}
                  <span class="text-[11px] text-[var(--console-muted)]">
                    {formatShare(kinds()[kind.key] / kindTotal())}
                  </span>
                </dd>
              </div>
            )}
          </For>
        </dl>
      </div>
    </Panel>
  );
}
