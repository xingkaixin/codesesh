/**
 * Where the tokens went, by model and by agent. Each card pairs a double ring —
 * token share outside, API value share inside — with the table it is drawn from,
 * so a model that is cheap per token reads as a thinner inner arc.
 */
import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import type {
  DashboardAgentStat,
  DashboardTotals,
  ModelCostEntry,
  ModelDistributionEntry,
} from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { formatCompact, formatInt, formatShare, formatUsd } from "../../lib/format";
import { modelColor } from "../../lib/model-breakdown";
import { cn } from "../../lib/utils";
import { AgentIcon } from "../AgentIcon";
import { AnimatedMetricValue, compactUnitKey } from "../ui/animated-number";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { Panel } from "../ui/panel";
import { SmartMiddleText } from "../ui/smart-middle-text";

const MODEL_LIMIT = 5;
const AGENT_LIMIT = 6;
const OTHER_COLOR = "var(--console-border-strong)";
const AGENT_COLORS = [
  "var(--brand)",
  "var(--console-text)",
  "var(--chart-1)",
  "var(--chart-2)",
  "var(--chart-4)",
  "var(--chart-3)",
];
const RING_GAP_DEGREES = 1.2;

interface BreakdownRowIcon {
  src: string;
  colored?: boolean;
  alt: string;
}

interface BreakdownRow {
  key: string;
  label: string;
  mono?: boolean;
  sub?: string;
  icon?: BreakdownRowIcon;
  color: string;
  tokens: number;
  cost: number | null;
  active?: boolean;
  actionLabel?: string;
  onSelect?: () => void;
}

function conicGradient(values: readonly number[], colors: readonly string[]): string {
  const total = values.reduce((sum, value) => sum + Math.max(value, 0), 0);
  if (total <= 0) return "var(--console-surface-muted)";
  const gap = values.filter((value) => value > 0).length > 1 ? RING_GAP_DEGREES : 0;
  const stops: string[] = [];
  let angle = 0;
  values.forEach((value, index) => {
    if (value <= 0) return;
    const span = (value / total) * 360;
    const end = angle + Math.max(span - gap, Math.min(span, 0.8));
    stops.push(
      `${colors[index]} ${angle}deg ${end}deg`,
      `transparent ${end}deg ${angle + span}deg`,
    );
    angle += span;
  });
  return `conic-gradient(${stops.join(", ")})`;
}

function ringMask(thickness: number): string {
  return `radial-gradient(farthest-side, transparent calc(100% - ${thickness}px), #000 calc(100% - ${thickness - 0.5}px))`;
}

const OUTER_RING_MASK = ringMask(16);
const INNER_RING_MASK = ringMask(7);

function UsageRing(props: {
  rows: readonly BreakdownRow[];
  centerValue: JSX.Element;
  centerLabel: string;
}): JSX.Element {
  const colors = createMemo(() => props.rows.map((row) => row.color));
  const hasCost = createMemo(() => props.rows.some((row) => (row.cost ?? 0) > 0));

  return (
    <div aria-hidden="true" class="relative size-[148px] shrink-0">
      <span
        class="absolute inset-0 rounded-full"
        style={{
          background: conicGradient(
            props.rows.map((row) => row.tokens),
            colors(),
          ),
          mask: OUTER_RING_MASK,
          "-webkit-mask": OUTER_RING_MASK,
        }}
      />
      <Show when={hasCost()}>
        <span
          class="absolute inset-6 rounded-full"
          style={{
            background: conicGradient(
              props.rows.map((row) => row.cost ?? 0),
              colors(),
            ),
            mask: INNER_RING_MASK,
            "-webkit-mask": INNER_RING_MASK,
          }}
        />
      </Show>
      <span class="absolute inset-0 flex flex-col items-center justify-center">
        <span class="console-mono text-[17px] text-[var(--console-text)]">{props.centerValue}</span>
        <span class="text-[10px] text-[var(--console-muted)]">{props.centerLabel}</span>
      </span>
    </div>
  );
}

function BreakdownCard(props: {
  title: string;
  meta: string;
  nameHeader: string;
  rows: readonly BreakdownRow[];
  centerValue: JSX.Element;
  centerLabel: string;
  rowTestId?: string;
  emptyText: string;
}): JSX.Element {
  const totalTokens = createMemo(() => props.rows.reduce((sum, row) => sum + row.tokens, 0));
  const totalCost = createMemo(() => props.rows.reduce((sum, row) => sum + (row.cost ?? 0), 0));
  const hasCost = () => totalCost() > 0;

  return (
    <Panel role="region" aria-label={props.title} class="relative flex flex-col">
      <div class="flex min-h-12 items-center gap-3 border-b border-[var(--console-border)] px-[18px] py-2.5">
        <h3 class="text-sm font-semibold text-[var(--console-text)]">{props.title}</h3>
        <span class="ml-auto text-xs text-[var(--console-muted)]">{props.meta}</span>
      </div>
      <Show
        when={props.rows.length > 0}
        fallback={
          <p class="flex-1 px-[18px] py-10 text-center text-sm text-[var(--console-muted)]">
            {props.emptyText}
          </p>
        }
      >
        <div class="grid flex-1 items-start gap-6 p-[18px] sm:grid-cols-[148px_minmax(0,1fr)]">
          <div class="flex flex-col items-center gap-3">
            <UsageRing
              rows={props.rows}
              centerValue={props.centerValue}
              centerLabel={props.centerLabel}
            />
            <div
              aria-hidden="true"
              class="flex flex-col gap-1 text-[11px] whitespace-nowrap text-[var(--console-muted)]"
            >
              <span class="flex items-center gap-1.5">
                <span class="h-1.5 w-3 rounded-full bg-[var(--console-border-strong)]" />
                {t("Outer: tokens")}
              </span>
              <Show when={hasCost()}>
                <span class="flex items-center gap-1.5">
                  <span class="h-[3px] w-3 rounded-full bg-[var(--console-border-strong)]" />
                  {t("Inner: API value")}
                </span>
              </Show>
            </div>
          </div>
          <table class="w-full table-fixed text-xs">
            <caption class="sr-only">{props.title}</caption>
            <colgroup>
              <col />
              <col class="w-16" />
              <col class="w-24" />
            </colgroup>
            <thead>
              <tr class="text-[11px] text-[var(--console-muted)]">
                <th scope="col" class="pb-1.5 text-left font-normal">
                  {props.nameHeader}
                </th>
                <th scope="col" class="pb-1.5 text-right font-normal">
                  {t("Tokens")}
                </th>
                <th scope="col" class="pb-1.5 text-right font-normal">
                  {t("API value")}
                </th>
              </tr>
            </thead>
            <OverflowTooltipGroup>
              <tbody>
                <For each={props.rows} keyed={(row) => row.key}>
                  {(row) => {
                    const renderLabelContent = () => (
                      <>
                        <span
                          aria-hidden="true"
                          class="size-2 shrink-0 rounded-[2px]"
                          style={{ background: row().color }}
                        />
                        <Show when={row().icon}>
                          {(icon) => (
                            <AgentIcon
                              icon={icon().src}
                              iconColored={icon().colored}
                              alt={icon().alt}
                              class="size-3.5 shrink-0 text-[var(--console-text)]"
                            />
                          )}
                        </Show>
                        <span class="min-w-0 flex-1">
                          <OverflowTooltip text={row().label} class="block w-full">
                            <Show
                              when={row().mono}
                              fallback={
                                <span class="block truncate font-medium text-[var(--console-text)]">
                                  {row().label}
                                </span>
                              }
                            >
                              <SmartMiddleText
                                value={row().label}
                                mode="suffix"
                                class="console-mono font-medium text-[var(--console-text)]"
                              />
                            </Show>
                          </OverflowTooltip>
                          <Show when={row().sub}>
                            {(sub) => (
                              <OverflowTooltip
                                text={sub()}
                                bindFocusOwner={false}
                                class="block w-full"
                              >
                                <span class="block truncate text-[10px] text-[var(--console-muted)]">
                                  {sub()}
                                </span>
                              </OverflowTooltip>
                            )}
                          </Show>
                        </span>
                      </>
                    );

                    const costValue = () => row().cost;

                    return (
                      <tr
                        data-testid={props.rowTestId}
                        class={cn(
                          "border-t border-[var(--console-border)]",
                          row().onSelect
                            ? "cursor-pointer motion-hover hover:bg-[var(--console-surface-muted)]"
                            : null,
                          row().active ? "bg-[var(--brand-soft)]" : null,
                        )}
                        onClick={(event) => {
                          const select = row().onSelect;
                          if (!select) return;
                          if (event.target instanceof Element && event.target.closest("button")) {
                            return;
                          }
                          select();
                        }}
                      >
                        <th scope="row" class="py-2 text-left font-normal">
                          <Show
                            when={row().onSelect}
                            fallback={
                              <span class="flex min-w-0 items-center gap-2">
                                {renderLabelContent()}
                              </span>
                            }
                          >
                            <button
                              type="button"
                              aria-pressed={
                                row().active === undefined
                                  ? undefined
                                  : row().active
                                    ? "true"
                                    : "false"
                              }
                              aria-label={row().actionLabel}
                              onClick={() => row().onSelect?.()}
                              class="flex w-full min-w-0 items-center gap-2 rounded-sm text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                            >
                              {renderLabelContent()}
                            </button>
                          </Show>
                        </th>
                        <td class="console-mono py-2 text-right text-[var(--console-text)]">
                          {formatCompact(row().tokens)}
                          <span class="block text-[10px] text-[var(--console-muted)]">
                            {formatShare(row().tokens / totalTokens())}
                          </span>
                        </td>
                        <td class="console-mono py-2 text-right text-[var(--console-text)]">
                          {costValue() === null || !hasCost() ? "—" : formatUsd(costValue()!)}
                          <Show when={costValue() !== null && hasCost()}>
                            <span class="block text-[10px] text-[var(--console-muted)]">
                              {formatShare(costValue()! / totalCost())}
                            </span>
                          </Show>
                        </td>
                      </tr>
                    );
                  }}
                </For>
              </tbody>
            </OverflowTooltipGroup>
          </table>
        </div>
      </Show>
    </Panel>
  );
}

export function OverviewModelBreakdown(props: {
  models: readonly ModelDistributionEntry[];
  modelCost: readonly ModelCostEntry[] | null;
  totals: DashboardTotals;
  onSelectModel?: (model: string) => void;
}): JSX.Element {
  const ranked = createMemo(() =>
    props.models.filter((entry) => entry.tokens > 0).toSorted((a, b) => b.tokens - a.tokens),
  );

  const rows = createMemo<BreakdownRow[]>(() => {
    const modelCost = props.modelCost;
    const costByModel = new Map(modelCost?.map((entry) => [entry.model, entry.cost]));
    const hasSelect = Boolean(props.onSelectModel);
    const items: BreakdownRow[] = ranked()
      .slice(0, MODEL_LIMIT)
      .map((entry) => ({
        key: entry.model,
        label: entry.model,
        mono: true,
        sub: t("{0} sessions", [formatInt(entry.sessions)]),
        color: modelColor(entry.model),
        tokens: entry.tokens,
        cost: modelCost ? (costByModel.get(entry.model) ?? 0) : null,
        actionLabel: hasSelect ? t("Search sessions using {0}", [entry.model]) : undefined,
        onSelect: hasSelect ? () => props.onSelectModel?.(entry.model) : undefined,
      }));
    const rest = ranked().slice(MODEL_LIMIT);
    const otherTokens = Math.max(
      props.totals.tokens - items.reduce((sum, row) => sum + row.tokens, 0),
      0,
    );
    const otherCost = modelCost
      ? Math.max(props.totals.cost - items.reduce((sum, row) => sum + (row.cost ?? 0), 0), 0)
      : null;
    if (otherTokens > 0 || (otherCost ?? 0) >= 0.005) {
      items.push({
        key: "__other",
        label: t("Other"),
        mono: false,
        sub: rest.length > 0 ? rest.map((entry) => entry.model).join(" · ") : undefined,
        color: OTHER_COLOR,
        tokens: otherTokens,
        cost: otherCost,
      });
    }
    return items;
  });

  return (
    <BreakdownCard
      title={t("By model")}
      meta={`${t("{0} models", [ranked().length])} · ${t("by tokens")}`}
      nameHeader={t("Model")}
      rows={rows()}
      centerValue={
        <AnimatedMetricValue
          value={props.totals.tokens}
          format={formatCompact}
          unitKey={compactUnitKey(props.totals.tokens)}
        />
      }
      centerLabel={t("Tokens")}
      rowTestId="overview-model-row"
      emptyText={t("No model data")}
    />
  );
}

export function OverviewAgentBreakdown(props: {
  perAgent: readonly DashboardAgentStat[];
  totals: DashboardTotals;
  activeAgent?: string;
  onSelectAgent?: (agent: string) => void;
}): JSX.Element {
  const rows = createMemo<BreakdownRow[]>(() => {
    const hasCost = props.perAgent.some((agent) => agent.cost > 0);
    const hasSelect = Boolean(props.onSelectAgent);
    const ranked = props.perAgent.toSorted(
      (a, b) => b.tokens - a.tokens || b.sessions - a.sessions,
    );
    const items: BreakdownRow[] = ranked.slice(0, AGENT_LIMIT).map((agent, index) => {
      const agentKey = agent.name.toLowerCase();
      return {
        key: agent.name,
        label: agent.displayName,
        sub: t("{0} sessions", [formatInt(agent.sessions)]),
        icon: {
          src: agent.icon,
          colored: agent.iconColored,
          alt: agent.displayName,
        },
        color: AGENT_COLORS[index] ?? OTHER_COLOR,
        tokens: agent.tokens,
        cost: hasCost ? agent.cost : null,
        active: hasSelect ? props.activeAgent === agentKey : undefined,
        actionLabel: hasSelect ? t("Filter by {0}", [agent.displayName]) : undefined,
        onSelect: hasSelect ? () => props.onSelectAgent?.(agentKey) : undefined,
      };
    });
    const rest = ranked.slice(AGENT_LIMIT);
    if (rest.length > 0) {
      items.push({
        key: "__other",
        label: t("Other"),
        sub: t("{0} sessions", [formatInt(rest.reduce((sum, agent) => sum + agent.sessions, 0))]),
        color: OTHER_COLOR,
        tokens: rest.reduce((sum, agent) => sum + agent.tokens, 0),
        cost: hasCost ? rest.reduce((sum, agent) => sum + agent.cost, 0) : null,
      });
    }
    return items;
  });

  return (
    <BreakdownCard
      title={t("By agent")}
      meta={`${t("{0} agents", [props.perAgent.length])} · ${t("by tokens")}`}
      nameHeader={t("Agent")}
      rows={rows()}
      centerValue={<AnimatedMetricValue value={props.totals.sessions} format={formatInt} />}
      centerLabel={t("Sessions")}
      rowTestId="overview-agent-row"
      emptyText={t("No data")}
    />
  );
}
