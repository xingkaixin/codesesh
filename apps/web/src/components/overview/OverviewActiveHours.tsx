import { For, Show, createMemo, createSignal, createUniqueId } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { DashboardActiveHours } from "@codesesh/contract";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { smoothPath, type ChartPoint } from "../../lib/chart-scale";
import { formatInt, formatShare } from "../../lib/format";
import { cn } from "../../lib/utils";
import { Panel } from "../ui/panel";

const SLOTS = 12;
const CURVE_HEIGHT = 48;
/** Overnight, morning, afternoon, evening: three two-hour slots each. */
const PERIODS = ["Overnight", "Morning", "Afternoon", "Evening"] as const;
const ALL_SLOTS = Array.from({ length: SLOTS }, (_, slot) => slot);
const LEGEND_COUNTS = [1, 4, 9] as const;

function hourRange(slot: number): string {
  return `${String(slot * 2).padStart(2, "0")}:00–${String(slot * 2 + 2).padStart(2, "0")}:00`;
}

/** Area follows the count; the 4px floor keeps a single message visible. */
function dotSize(count: number, peak: number): number {
  return peak > 0 && count > 0 ? Math.max(4, 18 * Math.sqrt(count / peak)) : 0;
}

function dotColor(count: number, peak: number): string {
  const strength = Math.round(30 + Math.sqrt(count / peak) * 70);
  return strength >= 100
    ? "var(--brand)"
    : `color-mix(in oklab, var(--brand) ${strength}%, var(--console-surface))`;
}

function Dot(props: { count: number; peak: number; isPeak?: boolean }): JSX.Element {
  const size = () => dotSize(props.count, props.peak);

  return (
    <Show
      when={size() > 0}
      fallback={
        <span
          aria-hidden="true"
          class="size-[3px] rounded-full bg-[var(--console-border-strong)]"
        />
      }
    >
      <span
        aria-hidden="true"
        class={cn(
          "rounded-full",
          props.isPeak
            ? "shadow-[0_0_0_2px_var(--console-surface),0_0_0_3.5px_var(--console-text)]"
            : null,
        )}
        style={{
          width: `${size()}px`,
          height: `${size()}px`,
          background: dotColor(props.count, props.peak),
        }}
      />
    </Show>
  );
}

export function OverviewActiveHours(props: { activity: DashboardActiveHours | null }): JSX.Element {
  const locale = useLocale();
  const gradient = createUniqueId();
  const [active, setActive] = createSignal<number | null>(null);

  const weekdays = createMemo(() =>
    locale() === "zh-CN" ? [1, 2, 3, 4, 5, 6, 0] : [0, 1, 2, 3, 4, 5, 6],
  );
  const labels = createMemo(() => {
    const formatter = new Intl.DateTimeFormat(locale(), { weekday: "short", timeZone: "UTC" });
    return weekdays().map((day) => formatter.format(Date.UTC(2026, 8, 6 + day)));
  });
  const counts = createMemo(() => props.activity?.counts ?? []);
  const peak = createMemo(() => Math.max(0, ...counts()));
  const total = createMemo(() => counts().reduce((sum, count) => sum + count, 0));
  const peakIndex = createMemo(() => (peak() > 0 ? counts().indexOf(peak()) : -1));

  const bySlot = createMemo(() =>
    ALL_SLOTS.map((slot) =>
      weekdays().reduce((sum, day) => sum + (counts()[day * SLOTS + slot] ?? 0), 0),
    ),
  );
  const slotPeak = createMemo(() => Math.max(0, ...bySlot()));
  const curve = createMemo(() =>
    smoothPath(
      bySlot().map((count, slot): ChartPoint => [
        slot * 10 + 5,
        CURVE_HEIGHT - 2 - (slotPeak() > 0 ? count / slotPeak() : 0) * (CURVE_HEIGHT - 6),
      ]),
    ),
  );
  const share = (slots: readonly number[], days: readonly number[] = weekdays()) => {
    const currentTotal = total();
    const currentCounts = counts();
    return currentTotal > 0
      ? days.reduce(
          (sum, day) =>
            sum + slots.reduce((acc, slot) => acc + (currentCounts[day * SLOTS + slot] ?? 0), 0),
          0,
        ) / currentTotal
      : 0;
  };

  return (
    <Panel aria-label={t("Active hours")} class="relative">
      <div class="flex min-h-12 flex-wrap items-center gap-x-4 gap-y-1 border-b border-[var(--console-border)] px-[18px] py-2.5">
        <h3 class="text-sm font-semibold text-[var(--console-text)]">{t("Active hours")}</h3>
        <Show when={props.activity}>
          {(activity) => (
            <span class="ml-auto text-xs text-[var(--console-muted)] tabular-nums">
              {t("Time zone: {0}", [activity().timeZone])} ·{" "}
              {t("{0} user messages", [formatInt(total())])}
            </span>
          )}
        </Show>
      </div>
      <Show
        when={props.activity}
        fallback={
          <p class="py-10 text-center text-sm text-[var(--console-muted)]">
            {t("Activity data is unavailable.")}
          </p>
        }
      >
        <div class="grid gap-8 p-[18px] md:grid-cols-[minmax(0,1fr)_200px]">
          <div class="min-w-0">
            <div class="relative overflow-x-auto pb-1">
              <div class="min-w-[420px]">
                <div aria-hidden="true" class="grid grid-cols-[40px_minmax(0,1fr)]">
                  <span class="self-end pb-1 text-[11px] text-[var(--console-muted)]">
                    {t("Total")}
                  </span>
                  <svg
                    viewBox={`0 0 ${SLOTS * 10} ${CURVE_HEIGHT}`}
                    preserveAspectRatio="none"
                    class="block h-12 w-full"
                  >
                    <defs>
                      <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0" stop-color="var(--brand)" stop-opacity="0.26" />
                        <stop offset="1" stop-color="var(--brand)" stop-opacity="0" />
                      </linearGradient>
                    </defs>
                    <Show when={slotPeak() > 0}>
                      <path
                        d={`${curve()} L${SLOTS * 10 - 5} ${CURVE_HEIGHT} L5 ${CURVE_HEIGHT} Z`}
                        fill={`url(#${gradient})`}
                      />
                      <path
                        d={curve()}
                        fill="none"
                        stroke="var(--brand)"
                        stroke-width="1.75"
                        vector-effect="non-scaling-stroke"
                      />
                    </Show>
                  </svg>
                </div>
                <table class="mt-1 w-full table-fixed border-collapse">
                  <caption class="sr-only">{t("Active hours")}</caption>
                  <colgroup>
                    <col class="w-10" />
                  </colgroup>
                  <thead>
                    <tr>
                      <th scope="col">
                        <span class="sr-only">{t("Weekday")}</span>
                      </th>
                      <For each={ALL_SLOTS}>
                        {(slot) => (
                          <th
                            scope="col"
                            class="console-mono pb-1 text-left text-[10px] font-normal text-[var(--console-muted)]"
                          >
                            {slot % 2 === 0 ? String(slot * 2).padStart(2, "0") : null}
                            <span class="sr-only">{slot % 2 === 0 ? null : hourRange(slot)}</span>
                          </th>
                        )}
                      </For>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={weekdays()}>
                      {(day, row) => {
                        const rowLabel = () => labels()[row()] ?? "";
                        return (
                          <tr>
                            <th
                              scope="row"
                              class="text-left text-[11px] font-normal text-[var(--console-muted)]"
                            >
                              {rowLabel()}
                            </th>
                            <For each={ALL_SLOTS}>
                              {(slot) => {
                                const index = day * SLOTS + slot;
                                const count = () => counts()[index] ?? 0;
                                const summary = () =>
                                  `${rowLabel()} · ${hourRange(slot)} · ${t("{0} user messages", [formatInt(count())])}`;
                                return (
                                  <td class="relative p-0">
                                    <button
                                      type="button"
                                      aria-label={summary()}
                                      class="flex h-7 w-full items-center justify-center rounded-sm outline-none hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)]"
                                      onPointerEnter={(event) => {
                                        if (event.pointerType === "mouse") setActive(index);
                                      }}
                                      onPointerLeave={(event) => {
                                        if (event.pointerType === "mouse") setActive(null);
                                      }}
                                      onFocus={(event) => {
                                        if (event.currentTarget.matches(":focus-visible")) {
                                          setActive(index);
                                        }
                                      }}
                                      onBlur={() => setActive(null)}
                                      onClick={() =>
                                        setActive((cur) => (cur === index ? null : index))
                                      }
                                      onKeyDown={(event) => {
                                        if (event.key === "Escape") setActive(null);
                                      }}
                                    >
                                      <Dot
                                        count={count()}
                                        peak={peak()}
                                        isPeak={index === peakIndex()}
                                      />
                                    </button>
                                    <Show when={active() === index}>
                                      <span
                                        role="tooltip"
                                        class={cn(
                                          "pointer-events-none absolute bottom-full z-10 w-max max-w-[180px] rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-2 text-left text-[11px] text-[var(--console-text)] shadow-[var(--shadow-overlay)]",
                                          slot < SLOTS / 2 ? "left-0" : "right-0",
                                        )}
                                      >
                                        {`${rowLabel()} · ${hourRange(slot)} · `}
                                        <span class="font-semibold text-[var(--brand-ink)]">
                                          {t("{0} user messages", [formatInt(count())])}
                                        </span>
                                      </span>
                                    </Show>
                                  </td>
                                );
                              }}
                            </For>
                          </tr>
                        );
                      }}
                    </For>
                  </tbody>
                </table>
              </div>
            </div>
            <div class="mt-3 flex min-h-6 flex-wrap items-center justify-end gap-4 text-[11px] text-[var(--console-muted)]">
              <Show
                when={peak() > 0}
                fallback={<span>{t("No user messages in this range.")}</span>}
              >
                <span class="flex items-center gap-1.5" aria-label={t("Size reference (messages)")}>
                  {t("Less")}
                  <For each={LEGEND_COUNTS}>{(count) => <Dot count={count} peak={9} />}</For>
                  {t("More")}
                </span>
              </Show>
            </div>
          </div>

          <Show when={peak() > 0}>
            <div class="flex flex-col gap-3.5">
              <div class="rounded-lg bg-[var(--brand-soft)] px-3.5 py-3 shadow-[inset_0_0_0_1px_var(--brand-line)]">
                <p class="text-[11px] font-medium text-[var(--brand-ink)]">{t("Most active")}</p>
                <p class="console-mono mt-0.5 text-base text-[var(--console-text)]">
                  {labels()[weekdays().indexOf(Math.floor(peakIndex() / SLOTS))]}{" "}
                  {hourRange(peakIndex() % SLOTS)}
                </p>
                <p class="text-[11px] text-[var(--console-muted)] tabular-nums">
                  {t("{0} user messages", [formatInt(peak())])}
                </p>
              </div>
              <dl class="flex flex-col gap-3 text-xs">
                <For each={PERIODS}>
                  {(period, group) => {
                    const ratio = () => share([group() * 3, group() * 3 + 1, group() * 3 + 2]);
                    return (
                      <div>
                        <div class="flex justify-between gap-2">
                          <dt class="text-[var(--console-text-secondary)]">{t(period)}</dt>
                          <dd class="console-mono text-[var(--console-text)]">
                            {formatShare(ratio())}
                          </dd>
                        </div>
                        <div
                          aria-hidden="true"
                          class="mt-1 h-1 rounded-full bg-[var(--console-sidebar-accent)]"
                        >
                          <span
                            class="block h-full rounded-full bg-[var(--console-text-secondary)]"
                            style={{ width: `${ratio() * 100}%` }}
                          />
                        </div>
                      </div>
                    );
                  }}
                </For>
                <div class="flex justify-between gap-2 border-t border-[var(--console-border)] pt-3">
                  <dt class="text-[var(--console-text-secondary)]">{t("Weekend")}</dt>
                  <dd class="console-mono text-[var(--console-text)]">
                    {formatShare(share(ALL_SLOTS, [0, 6]))}
                  </dd>
                </div>
              </dl>
            </div>
          </Show>
        </div>
      </Show>
    </Panel>
  );
}
