import { For, Show, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { UnmatchedModelStat, UpsertPricingOverrideRequest } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { formatCompact, formatInt } from "../../lib/format";
import { cn } from "../../lib/utils";
import { AgentIcon } from "../AgentIcon";
import { EmptyState } from "../ui/empty-state";
import { StableSwapLabel } from "../ui/stable-button-label";
import { TokenCoinIllustration } from "../ui/tactile-icons";
import { PricingRuleEditor } from "./PricingRuleEditor";

const COMPACT_AGENT_LIMIT = 2;

export interface PricingUnmatchedTabProps {
  unmatchedModels: readonly UnmatchedModelStat[];
  agentCatalog: AgentCatalog;
  savingModel: string | null;
  emptySummary: string;
  onSave: (request: UpsertPricingOverrideRequest) => Promise<void>;
}

export function PricingUnmatchedTab(props: PricingUnmatchedTabProps): JSX.Element {
  const [editingModel, setEditingModel] = createSignal<string | null>(null);

  return (
    <Show
      when={props.unmatchedModels.length > 0}
      fallback={
        <EmptyState
          illustration={<TokenCoinIllustration />}
          title={t("All models in range are priced")}
        >
          <p class="text-[11px]">{props.emptySummary}</p>
        </EmptyState>
      }
    >
      <div class="divide-y divide-[var(--console-border)] overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)]">
        <For each={props.unmatchedModels} keyed={(stat) => stat.modelKey}>
          {(stat) => {
            const isEditing = () => editingModel() === stat().modelKey;
            const saving = () =>
              props.savingModel === stat().modelKey || props.savingModel === stat().displayModel;
            const agentItems = createMemo(() =>
              stat().agents.map((agentKey) => {
                const info = findAgent(props.agentCatalog, agentKey);
                return { key: agentKey, info, label: info?.displayName ?? agentKey };
              }),
            );
            const compactStack = () => agentItems().length > COMPACT_AGENT_LIMIT;
            const visibleAgents = createMemo(() =>
              compactStack() ? agentItems().slice(0, COMPACT_AGENT_LIMIT) : agentItems(),
            );
            const hiddenAgents = createMemo(() =>
              compactStack() ? agentItems().slice(COMPACT_AGENT_LIMIT) : [],
            );
            const allAgentNames = () =>
              agentItems()
                .map((item) => item.label)
                .join(", ");

            return (
              <section class={cn("p-3.5", isEditing() && "bg-[var(--console-surface-muted)]")}>
                <div class="flex items-start justify-between gap-2">
                  <div class="min-w-0 flex-1 space-y-1">
                    <p class="console-mono break-all text-xs font-semibold text-[var(--console-text)]">
                      {stat().displayModel}
                    </p>
                    <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] text-[var(--console-muted)]">
                      <span
                        class="inline-flex items-center gap-1.5 text-[var(--console-text-secondary)]"
                        title={compactStack() ? allAgentNames() : undefined}
                      >
                        <For each={visibleAgents()} keyed={(item) => item.key}>
                          {(agent) => {
                            const iconInfo = () => {
                              const info = agent().info;
                              return info?.icon
                                ? { icon: info.icon, iconColored: info.iconColored }
                                : null;
                            };
                            return (
                              <span class="inline-flex items-center gap-1">
                                <Show when={iconInfo()}>
                                  {(icon) => (
                                    <AgentIcon
                                      icon={icon().icon}
                                      iconColored={icon().iconColored}
                                      alt=""
                                      class="size-3 shrink-0"
                                    />
                                  )}
                                </Show>
                                <span class={compactStack() && iconInfo() ? "sr-only" : undefined}>
                                  {agent().label}
                                </span>
                              </span>
                            );
                          }}
                        </For>
                        <Show when={hiddenAgents().length > 0}>
                          <span class="console-mono text-[10.5px] text-[var(--console-muted)]">
                            +{hiddenAgents().length}
                          </span>
                          <span class="sr-only">
                            {hiddenAgents()
                              .map((item) => item.label)
                              .join(", ")}
                          </span>
                        </Show>
                      </span>
                      <span aria-hidden="true">·</span>
                      <span class="console-mono">
                        {t("{0} sessions", [formatInt(stat().sessionCount)])}
                      </span>
                    </div>
                  </div>
                  <button
                    type="button"
                    onClick={() => setEditingModel(isEditing() ? null : stat().modelKey)}
                    class="shrink-0 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1 text-xs font-medium text-[var(--console-text)] hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                  >
                    <StableSwapLabel
                      active={isEditing()}
                      activeLabel={t("Close")}
                      inactiveLabel={t("Set price")}
                    />
                  </button>
                </div>

                <dl class="mt-2.5 grid grid-cols-4 gap-2 text-[11px]">
                  <div>
                    <dt class="text-[10px] text-[var(--console-muted)]">{t("In")}</dt>
                    <dd
                      title={formatInt(stat().inputTokens)}
                      class="console-mono font-medium text-[var(--console-text)]"
                    >
                      {formatCompact(stat().inputTokens)}
                    </dd>
                  </div>
                  <div>
                    <dt class="text-[10px] text-[var(--console-muted)]">{t("Out")}</dt>
                    <dd
                      title={formatInt(stat().outputTokens)}
                      class="console-mono font-medium text-[var(--console-text)]"
                    >
                      {formatCompact(stat().outputTokens)}
                    </dd>
                  </div>
                  <div>
                    <dt class="text-[10px] text-[var(--console-muted)]">{t("Cache R")}</dt>
                    <dd
                      title={formatInt(stat().cacheReadTokens)}
                      class="console-mono font-medium text-[var(--console-text)]"
                    >
                      {formatCompact(stat().cacheReadTokens)}
                    </dd>
                  </div>
                  <div>
                    <dt class="text-[10px] text-[var(--console-muted)]">{t("Cache W")}</dt>
                    <dd
                      title={formatInt(stat().cacheWriteTokens)}
                      class="console-mono font-medium text-[var(--console-text)]"
                    >
                      {formatCompact(stat().cacheWriteTokens)}
                    </dd>
                  </div>
                </dl>

                <Show when={isEditing()}>
                  <PricingRuleEditor
                    model={stat().displayModel}
                    saving={saving()}
                    onSave={async (request) => {
                      await props.onSave(request);
                      setEditingModel(null);
                    }}
                    onCancel={() => setEditingModel(null)}
                  />
                </Show>
              </section>
            );
          }}
        </For>
      </div>
    </Show>
  );
}
