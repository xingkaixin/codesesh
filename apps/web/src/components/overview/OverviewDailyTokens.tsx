/**
 * Tokens per calendar day, stacked by kind, with the day's API value drawn as a
 * line on its own right-hand axis.
 */
import { For, Show, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { DashboardDailyBucket } from "@codesesh/contract";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { niceMax, smoothPath, type ChartPoint } from "../../lib/chart-scale";
import { formatCompact, formatInt, formatMonthDay, formatUsd } from "../../lib/format";
import { TOKEN_KINDS, bucketTokens } from "../../lib/token-usage";
import { cn } from "../../lib/utils";
import { ChartKeyboardList } from "../ui/chart-keyboard-list";
import { ChartTooltip, type ChartTooltipPointer } from "../ui/chart-tooltip";
import { EmptyState } from "../ui/empty-state";
import { Panel } from "../ui/panel";
import { ActiveCalendarIllustration } from "../ui/tactile-icons";

const PLOT_HEIGHT = 240;
const TICKS = [1, 0.75, 0.5, 0.25, 0];
/** Above this many days the per-bar labels and weekday names collide. */
const LABELLED_DAYS = 14;
const MAX_DATE_TICKS = 7;

function formatCostTick(value: number): string {
  if (value === 0) return "$0";
  if (value >= 1000) return `$${formatCompact(value)}`;
  if (value >= 1) return `$${Number(value.toFixed(2))}`;
  return `$${Number(value.toPrecision(2))}`;
}

function calendarDay(date: string): Date {
  const [year, month, day] = date.slice(0, 10).split("-").map(Number);
  return new Date(Date.UTC(year!, month! - 1, day!));
}

/** Day index → tick order. Narrow screens show every other tick. */
function dateTicks(count: number): Map<number, number> {
  const indexes =
    count <= LABELLED_DAYS
      ? Array.from({ length: count }, (_, index) => index)
      : Array.from({ length: MAX_DATE_TICKS }, (_, index) =>
          Math.round((index * (count - 1)) / (MAX_DATE_TICKS - 1)),
        );
  return new Map(indexes.map((index, order) => [index, order]));
}

function hasActivity(bucket: DashboardDailyBucket): boolean {
  return (
    bucket.sessions > 0 ||
    bucket.messages > 0 ||
    bucket.cost > 0 ||
    bucket.input + bucket.output + bucket.cache_read + bucket.cache_create > 0
  );
}

export function OverviewDailyTokens(props: {
  daily: readonly DashboardDailyBucket[];
  onSelectDay?: (date: string) => void;
}): JSX.Element {
  const locale = useLocale();
  const [active, setActive] = createSignal<number | null>(null);
  const [pointer, setPointer] = createSignal<ChartTooltipPointer | null>(null);
  let scrollContainerEl: HTMLDivElement | undefined;

  const chart = createMemo(() => {
    const daily = props.daily;
    const totals = daily.map((bucket) => bucketTokens(bucket));
    const tokenMax = niceMax(Math.max(0, ...totals));
    const costMax = niceMax(Math.max(0, ...daily.map((bucket) => bucket.cost)));
    const average = totals.length
      ? totals.reduce((sum, value) => sum + value, 0) / totals.length
      : 0;
    const weekday = new Intl.DateTimeFormat(locale(), { weekday: "short", timeZone: "UTC" });
    const days = daily.map((bucket) => {
      const date = calendarDay(bucket.date);
      return {
        label: formatMonthDay(bucket.date),
        weekday: weekday.format(date),
        weekend: date.getUTCDay() === 0 || date.getUTCDay() === 6,
      };
    });
    const costPoints = daily.map((bucket, index): ChartPoint => [
      index * 100 + 50,
      PLOT_HEIGHT - (bucket.cost / costMax) * PLOT_HEIGHT,
    ]);
    const itemLabels = daily.map((bucket, index) =>
      t("{0}: {1} tokens, API value {2}, {3} sessions", [
        days[index]!.label,
        formatCompact(totals[index]!),
        formatUsd(bucket.cost),
        formatInt(bucket.sessions),
      ]),
    );
    return { totals, tokenMax, costMax, average, days, costPoints, itemLabels };
  });

  const count = () => props.daily.length;
  const labelled = () => count() <= LABELLED_DAYS;
  const hasCost = createMemo(() => props.daily.some((bucket) => bucket.cost > 0));
  const ticks = createMemo(() => dateTicks(count()));
  const hovered = createMemo(() => {
    const idx = active();
    if (idx === null) return null;
    const bucket = props.daily[idx];
    const day = chart().days[idx];
    if (!bucket || !day) return null;
    return { index: idx, bucket, day };
  });
  const minChartWidth = () => {
    const c = count();
    return c > LABELLED_DAYS ? Math.min(Math.max(c * 10 + 120, 480), 960) : c > 7 ? 380 : undefined;
  };

  return (
    <Panel role="region" aria-label={t("Daily tokens")} class="relative">
      <div class="flex min-h-12 flex-wrap items-center gap-x-4 gap-y-2 border-b border-[var(--console-border)] px-[18px] py-2.5">
        <h3 class="text-sm font-semibold text-[var(--console-text)]">{t("Daily tokens")}</h3>
        <ul class="ml-auto flex flex-wrap items-center gap-x-3.5 gap-y-1 text-[11px] text-[var(--console-muted)]">
          <For each={TOKEN_KINDS}>
            {(kind) => (
              <li class="flex items-center gap-1.5">
                <span aria-hidden="true" class={cn("size-2 rounded-[2px]", kind.swatch)} />
                {t(kind.label)}
              </li>
            )}
          </For>
          <Show when={hasCost()}>
            <li class="flex items-center gap-1.5">
              <span aria-hidden="true" class="h-0.5 w-3.5 rounded-full bg-[var(--console-text)]" />
              {t("API value")}
            </li>
          </Show>
        </ul>
      </div>

      <div class="px-[18px] pb-[18px]">
        <Show
          when={count() > 0}
          fallback={
            <div class="py-6">
              <EmptyState
                illustration={<ActiveCalendarIllustration />}
                title={t("No usage data")}
                class="mx-auto max-w-sm"
              />
            </div>
          }
        >
          <div
            ref={(el) => {
              scrollContainerEl = el;
            }}
            onScroll={() => {
              if (pointer() !== null) {
                setPointer(null);
                setActive(null);
              }
            }}
            class="overflow-x-auto pt-6 pb-1"
          >
            <div
              class="grid grid-cols-[44px_minmax(0,1fr)_48px] gap-x-2.5"
              style={minChartWidth() ? { "min-width": `${minChartWidth()}px` } : undefined}
            >
              <div
                aria-hidden="true"
                class="console-mono -mt-1.5 flex h-[252px] flex-col items-end justify-between text-[10px] leading-3 text-[var(--console-muted)]"
              >
                <For each={TICKS}>
                  {(ratio) => <span>{formatCompact(chart().tokenMax * ratio)}</span>}
                </For>
              </div>

              <div
                class="relative border-b border-[var(--console-border-strong)]"
                style={{
                  height: `${PLOT_HEIGHT}px`,
                  "background-image": "linear-gradient(var(--console-border) 1px, transparent 1px)",
                  "background-size": `100% ${PLOT_HEIGHT / (TICKS.length - 1)}px`,
                }}
                onPointerMove={(event) => {
                  if (event.pointerType !== "mouse") return;
                  const rect = event.currentTarget.getBoundingClientRect();
                  if (rect.width <= 0 || rect.height <= 0) return;
                  const scrollRect = scrollContainerEl?.getBoundingClientRect();
                  const visibleLeft = scrollRect ? Math.max(0, scrollRect.left - rect.left) : 0;
                  const visibleRight = scrollRect
                    ? Math.min(rect.width, scrollRect.right - rect.left)
                    : rect.width;
                  setPointer({
                    x: event.clientX - rect.left,
                    y: event.clientY - rect.top,
                    plotWidth: rect.width,
                    plotHeight: rect.height,
                    visibleLeft,
                    visibleRight,
                  });
                }}
                onPointerLeave={(event) => {
                  if (event.pointerType === "mouse") {
                    setPointer(null);
                  }
                }}
              >
                <div class="absolute inset-0 flex">
                  <For each={props.daily} keyed={(bucket) => bucket.date}>
                    {(bucket, index) => (
                      <div
                        data-testid="overview-daily-column"
                        class={cn(
                          "flex min-w-0 flex-1 flex-col items-center justify-end gap-0.5",
                          props.onSelectDay && hasActivity(bucket()) ? "cursor-pointer" : null,
                          active() === index()
                            ? "bg-[var(--brand-soft)]"
                            : chart().days[index()]?.weekend && count() <= 31
                              ? "bg-[var(--console-surface-muted)]"
                              : null,
                        )}
                        onPointerEnter={(event) => {
                          if (event.pointerType === "mouse") setActive(index());
                        }}
                        onPointerMove={(event) => {
                          if (event.pointerType === "mouse") {
                            const idx = index();
                            setActive((current) => (current === idx ? current : idx));
                          }
                        }}
                        onPointerLeave={(event) => {
                          if (event.pointerType === "mouse") setActive(null);
                        }}
                        onClick={() => {
                          const currentBucket = bucket();
                          if (props.onSelectDay && hasActivity(currentBucket)) {
                            props.onSelectDay(currentBucket.date.slice(0, 10));
                          }
                        }}
                      >
                        <Show when={labelled() && (chart().totals[index()] ?? 0) > 0}>
                          <span class="console-mono text-[11px] leading-none font-medium text-[var(--console-text-secondary)] max-sm:hidden">
                            {formatCompact(chart().totals[index()] ?? 0)}
                          </span>
                        </Show>
                        <div
                          class={cn(
                            "flex flex-col-reverse gap-px",
                            labelled() ? "w-[44%] max-w-[60px]" : "w-[70%]",
                          )}
                        >
                          <For each={TOKEN_KINDS}>
                            {(kind) => (
                              <Show when={bucket()[kind.key] > 0}>
                                <span
                                  class={cn(
                                    "block rounded-[2px] last:rounded-t-[6px]",
                                    kind.swatch,
                                  )}
                                  style={{
                                    height: `${Math.max(
                                      (bucket()[kind.key] / chart().tokenMax) * PLOT_HEIGHT,
                                      1.5,
                                    )}px`,
                                  }}
                                />
                              </Show>
                            )}
                          </For>
                        </div>
                      </div>
                    )}
                  </For>
                </div>

                <Show when={chart().average > 0}>
                  <div
                    aria-hidden="true"
                    class="pointer-events-none absolute inset-x-0 border-t border-dashed border-[var(--console-text)]/40"
                    style={{ bottom: `${(chart().average / chart().tokenMax) * PLOT_HEIGHT}px` }}
                  >
                    <span class="console-mono absolute bottom-1 left-1.5 rounded-full bg-[var(--console-surface)] px-1.5 text-[10px] text-[var(--console-text-secondary)] shadow-[inset_0_0_0_1px_var(--console-border)]">
                      {t("Daily average {0}", [formatCompact(chart().average)])}
                    </span>
                  </div>
                </Show>

                <Show when={hasCost()}>
                  <svg
                    aria-hidden="true"
                    viewBox={`0 0 ${count() * 100} ${PLOT_HEIGHT}`}
                    preserveAspectRatio="none"
                    class="pointer-events-none absolute inset-0 h-full w-full"
                  >
                    <path
                      d={smoothPath(chart().costPoints)}
                      fill="none"
                      stroke="var(--console-text)"
                      stroke-width="1.75"
                      vector-effect="non-scaling-stroke"
                    />
                  </svg>
                  <Show when={labelled()}>
                    <For each={props.daily} keyed={(bucket) => bucket.date}>
                      {(bucket, index) => (
                        <span
                          aria-hidden="true"
                          class="pointer-events-none absolute size-[9px] -translate-x-1/2 translate-y-1/2 rounded-full bg-[var(--console-surface)] shadow-[inset_0_0_0_2px_var(--console-text)]"
                          style={{
                            left: `${((index() + 0.5) / count()) * 100}%`,
                            bottom: `${(bucket().cost / chart().costMax) * PLOT_HEIGHT}px`,
                          }}
                        />
                      )}
                    </For>
                  </Show>
                </Show>

                <ChartKeyboardList
                  label={t("Daily tokens chart")}
                  itemLabels={chart().itemLabels}
                  activeIndex={active()}
                  onActiveIndexChange={(next) => {
                    setPointer(null);
                    setActive(next);
                  }}
                  onActivate={
                    props.onSelectDay
                      ? (index) => {
                          const bucket = props.daily[index];
                          if (bucket && hasActivity(bucket)) {
                            props.onSelectDay?.(bucket.date.slice(0, 10));
                          }
                        }
                      : undefined
                  }
                  layout="columns"
                />

                <Show when={hovered()}>
                  {(entry) => (
                    <ChartTooltip index={entry().index} count={count()} pointer={pointer()}>
                      <div class="flex justify-between gap-6 font-semibold">
                        <span>
                          {entry().day.label} {entry().day.weekday}
                        </span>
                        <span class="font-normal text-[var(--console-muted)]">
                          {t("{0} sessions", [formatInt(entry().bucket.sessions)])}
                        </span>
                      </div>
                      <For each={TOKEN_KINDS}>
                        {(kind) => (
                          <div class="mt-1 flex items-center gap-2">
                            <span
                              aria-hidden="true"
                              class={cn("size-2 rounded-[2px]", kind.swatch)}
                            />
                            {t(kind.label)}
                            <span class="ml-auto">{formatCompact(entry().bucket[kind.key])}</span>
                          </div>
                        )}
                      </For>
                      <div class="mt-1.5 flex justify-between gap-6 border-t border-[var(--console-border)] pt-1.5">
                        <span>{t("API value")}</span>
                        <span>{formatUsd(entry().bucket.cost)}</span>
                      </div>
                    </ChartTooltip>
                  )}
                </Show>
              </div>

              <div
                aria-hidden="true"
                class="console-mono -mt-1.5 flex h-[252px] flex-col justify-between text-[10px] leading-3 text-[var(--console-muted)]"
              >
                <Show when={hasCost()}>
                  <For each={TICKS}>
                    {(ratio) => <span>{formatCostTick(chart().costMax * ratio)}</span>}
                  </For>
                </Show>
              </div>

              <div aria-hidden="true" class="col-start-2 flex pt-2 text-center">
                <For each={chart().days} keyed={false}>
                  {(day, index) => (
                    <span
                      class={cn(
                        "flex min-w-0 flex-1 flex-col items-center",
                        ticks().size > 4 && (ticks().get(index) ?? 0) % 2 === 1
                          ? "max-sm:invisible"
                          : null,
                      )}
                    >
                      <Show when={ticks().has(index)}>
                        <span class="console-mono block text-[11px] font-medium whitespace-nowrap text-[var(--console-text)]">
                          {day().label}
                        </span>
                        <Show when={labelled()}>
                          <span class="block text-[10px] text-[var(--console-muted)]">
                            {day().weekday}
                          </span>
                        </Show>
                      </Show>
                    </span>
                  )}
                </For>
              </div>

              <div class="sr-only">
                <table>
                  <caption>{t("Daily tokens data")}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{t("Date")}</th>
                      <For each={TOKEN_KINDS}>{(kind) => <th scope="col">{t(kind.label)}</th>}</For>
                      <th scope="col">{t("API value")}</th>
                      <th scope="col">{t("Sessions")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={props.daily} keyed={(bucket) => bucket.date}>
                      {(bucket) => (
                        <tr>
                          <th scope="row">{formatMonthDay(bucket().date)}</th>
                          <For each={TOKEN_KINDS}>
                            {(kind) => <td>{formatInt(bucket()[kind.key])}</td>}
                          </For>
                          <td>{formatUsd(bucket().cost)}</td>
                          <td>{formatInt(bucket().sessions)}</td>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        </Show>
      </div>
    </Panel>
  );
}
