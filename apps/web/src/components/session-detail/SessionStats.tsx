import { Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SessionDetail } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { formatCompact, formatInt, formatShare, formatUsd } from "../../lib/format";
import { cn } from "../../lib/utils";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import type { SessionDetailToc } from "./toc";

function RibbonMetric(props: {
  label: string;
  value: string;
  secondary?: string;
  badge?: string;
  tooltip?: string;
  separated?: boolean;
}): JSX.Element {
  const renderValueContent = () => (
    <>
      <span
        class={cn(
          "console-mono text-[13px] leading-none font-medium text-[var(--console-text)]",
          props.tooltip &&
            !props.secondary &&
            "underline decoration-[var(--console-border-strong)] decoration-dotted underline-offset-4",
        )}
      >
        {props.value}
      </span>
      <Show when={props.secondary}>
        {(secondary) => (
          <span class="console-mono text-[11px] leading-none text-[var(--console-muted)]">
            {secondary()}
          </span>
        )}
      </Show>
      <Show when={props.badge}>
        {(badge) => (
          <span class="inline-flex self-center items-center rounded-full bg-[var(--console-warning-bg)] px-1.5 py-0.5 text-[10px] leading-none font-medium text-[var(--console-warning)]">
            {badge()}
          </span>
        )}
      </Show>
    </>
  );

  return (
    <div
      class={cn(
        "flex min-w-0 flex-wrap items-baseline gap-x-1.5 gap-y-0.5 md:flex-nowrap md:whitespace-nowrap",
        props.separated && "md:ml-3 md:border-l md:border-[var(--console-border)] md:pl-3",
      )}
    >
      <dt class="text-xs text-[var(--console-muted)]">{props.label}</dt>
      <dd class="inline-flex min-w-0 items-baseline">
        <Show
          when={props.tooltip}
          fallback={
            <span class="inline-flex items-baseline gap-1.5 rounded-sm">
              {renderValueContent()}
            </span>
          }
        >
          {(tooltip) => (
            <OverflowTooltip text={tooltip()} always openOnPress>
              <button
                type="button"
                class="inline-flex cursor-pointer items-baseline gap-1.5 rounded-sm focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                {renderValueContent()}
              </button>
            </OverflowTooltip>
          )}
        </Show>
      </dd>
    </div>
  );
}

/** Totals come from the session head; role and tool counts come from the loaded pages. */
export function SessionStats(props: {
  session: SessionDetail;
  toc: SessionDetailToc;
  actions?: JSX.Element;
  class?: string;
}): JSX.Element {
  const stats = () => props.session.stats;
  const messageTotal = () => props.session.message_total ?? stats().message_count;
  const partial = () => props.session.messages.length < messageTotal();
  const loadedNote = () =>
    partial()
      ? t("From {0} of {1} loaded messages", [
          formatInt(props.session.messages.length),
          formatInt(messageTotal()),
        ])
      : undefined;
  const userCount = () => formatInt(props.toc.counts.user);
  const agentCount = () => formatInt(props.toc.counts.agent_message);
  const toolCalls = createMemo(() => props.toc.tools.reduce((sum, tool) => sum + tool.count, 0));
  const topTools = createMemo(() =>
    props.toc.tools
      .toSorted((a, b) => b.count - a.count)
      .slice(0, 2)
      .map((tool) => `${tool.label} ${formatInt(tool.count)}`)
      .join(" · "),
  );
  const tokens = () =>
    stats().total_tokens ?? stats().total_input_tokens + stats().total_output_tokens;
  const cacheRead = () => stats().total_cache_read_tokens ?? 0;
  const cacheHit = () => (tokens() > 0 ? formatShare(cacheRead() / tokens()) : undefined);

  return (
    <OverflowTooltipGroup>
      <div
        class={cn(
          "flex min-h-11 flex-col gap-2 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3.5 py-2 shadow-[var(--shadow-raised)] md:flex-row md:flex-wrap md:items-center md:justify-between md:gap-x-4 md:gap-y-2 md:py-1.5",
          props.class,
        )}
      >
        <dl class="grid grid-cols-2 gap-x-3 gap-y-1.5 md:flex md:min-w-0 md:flex-wrap md:items-center md:gap-x-0 md:gap-y-1.5">
          <RibbonMetric
            label={t("Messages")}
            value={formatInt(messageTotal())}
            secondary={partial() ? undefined : `(${userCount()}/${agentCount()})`}
            tooltip={loadedNote() ?? t("You {0} · Agent {1}", [userCount(), agentCount()])}
          />
          <RibbonMetric
            label={t("Tool calls")}
            value={formatInt(toolCalls())}
            tooltip={loadedNote() ?? (topTools() || undefined)}
            separated
          />
          <RibbonMetric
            label={t("Tokens")}
            value={formatCompact(tokens())}
            secondary={cacheHit() ? `· ${cacheHit()}` : undefined}
            tooltip={cacheHit() ? t("Cache hit {0}", [cacheHit()!]) : undefined}
            separated
          />
          <RibbonMetric
            label={t("Cost")}
            value={formatUsd(stats().total_cost)}
            badge={stats().cost_source === "estimated" ? t("Estimated") : undefined}
            separated
          />
        </dl>
        <Show when={props.actions}>
          <div class="flex min-w-0 items-center justify-end border-t border-[var(--console-border)] pt-2 md:ml-auto md:shrink-0 md:border-t-0 md:pt-0">
            {props.actions}
          </div>
        </Show>
      </div>
    </OverflowTooltipGroup>
  );
}
