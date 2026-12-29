import {
  Match,
  Repeat,
  Show,
  Switch,
  createEffect,
  createMemo,
  createSignal,
  onSettled,
  untrack,
  type Accessor,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import type { ModelPricingState, UnmatchedPricing } from "../../hooks/useModelPricing";
import { t } from "../../i18n/translate";
import type { AgentCatalog } from "../../lib/agents";
import { formatInt } from "../../lib/format";
import { playSound } from "../../lib/sound";
import { DrawerDialog } from "../DrawerDialog";
import { Collapsible } from "../ui/collapsible";
import { EmptyState } from "../ui/empty-state";
import { XCircle } from "../ui/icons";
import { BusyButtonLabel } from "../ui/stable-button-label";
import { PricingOverridesTab } from "./PricingOverridesTab";
import { PricingUnmatchedTab } from "./PricingUnmatchedTab";

export type PricingDrawerTab = "unmatched" | "overrides";

export interface PricingDrawerProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initialTab: PricingDrawerTab;
  agentCatalog: AgentCatalog;
  pricing: ModelPricingState;
  scopeLabel: string | null;
  sessionCount: number;
}

const ELAPSED_VISIBLE_AFTER_SECONDS = 2;

function useElapsedSeconds(): Accessor<number> {
  const startedAt = Date.now();
  const [now, setNow] = createSignal(startedAt);
  onSettled(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  });
  return createMemo(() => Math.floor((now() - startedAt) / 1000));
}

function formatClock(timestamp: number): string {
  return new Date(timestamp).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

function CountingDots(): JSX.Element {
  return (
    <span aria-hidden="true" class="inline-flex animate-pulse gap-0.5 motion-reduce:animate-none">
      <span class="size-[3px] rounded-full bg-current" />
      <span class="size-[3px] rounded-full bg-current" />
      <span class="size-[3px] rounded-full bg-current" />
    </span>
  );
}

function IndeterminateBar(): JSX.Element {
  return (
    <span
      aria-hidden="true"
      class="relative block h-0.5 flex-1 overflow-hidden rounded-full bg-[var(--console-surface-muted)]"
    >
      <span class="absolute inset-0 animate-pulse rounded-full bg-[var(--brand-line)] motion-reduce:animate-none" />
    </span>
  );
}

function TabCount(props: {
  state: "pending" | "error" | "ready";
  value: number;
  refreshing?: boolean;
}): JSX.Element {
  return (
    <Switch
      fallback={
        <span class="console-mono relative inline-flex h-[18px] min-w-[26px] items-center justify-center rounded-full bg-[var(--console-surface-muted)] px-1.5 text-[11px] text-[var(--console-text-secondary)]">
          {formatInt(props.value)}
          <Show when={props.refreshing}>
            <span
              aria-hidden="true"
              class="absolute -top-0.5 -right-0.5 size-1.5 animate-pulse rounded-full bg-[var(--brand)] motion-reduce:animate-none"
            />
          </Show>
        </span>
      }
    >
      <Match when={props.state === "pending"}>
        <span
          role="img"
          aria-label={t("Counting")}
          class="console-mono inline-flex h-[18px] min-w-[26px] items-center justify-center rounded-full bg-[var(--console-surface-muted)] px-1.5 text-[var(--console-muted)]"
        >
          <CountingDots />
        </span>
      </Match>
      <Match when={props.state === "error"}>
        <span
          role="img"
          aria-label={t("Count failed")}
          class="console-mono inline-flex h-[18px] min-w-[26px] items-center justify-center rounded-full bg-[var(--console-error-bg)] px-1.5 text-[11px] text-[var(--console-error)]"
        >
          !
        </span>
      </Match>
    </Switch>
  );
}

function TabButton(props: {
  selected: boolean;
  onSelect: () => void;
  children: JSX.Element;
}): JSX.Element {
  return (
    <button
      type="button"
      role="tab"
      aria-selected={props.selected ? "true" : "false"}
      onClick={() => props.onSelect()}
      class={`flex items-center justify-center gap-1.5 rounded-sm px-2.5 py-1.5 text-xs font-medium transition-colors focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none ${
        props.selected
          ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-xs"
          : "text-[var(--console-muted)] hover:text-[var(--console-text)]"
      }`}
    >
      {props.children}
    </button>
  );
}

function SkeletonCards(props: { count: number }): JSX.Element {
  return (
    <div aria-hidden="true" class="space-y-2.5 opacity-70">
      <Repeat count={props.count}>
        {() => (
          <div class="animate-pulse rounded-lg border border-dashed border-[var(--console-border-strong)] p-3 motion-reduce:animate-none">
            <div class="h-3 w-1/2 rounded-sm bg-[var(--console-surface-muted)]" />
            <div class="mt-2 h-4 w-1/3 rounded-full bg-[var(--console-surface-muted)]" />
            <div class="mt-2.5 h-8 rounded-md bg-[var(--console-surface-muted)]" />
          </div>
        )}
      </Repeat>
    </div>
  );
}

function UnmatchedCountingPanel(props: {
  scopeLabel: string | null;
  sessionCount: number;
  overrideCount: number | null;
  onShowOverrides: () => void;
}): JSX.Element {
  const elapsed = useElapsedSeconds();

  return (
    <div class="space-y-2.5">
      <div
        role="status"
        class="overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)]"
      >
        <div class="flex">
          <IndeterminateBar />
        </div>
        <div class="space-y-1.5 p-3">
          <p class="text-[13px] font-semibold text-[var(--console-text)]">
            {t("Counting unmatched models")}
          </p>
          <p class="flex flex-wrap gap-x-3 gap-y-1 text-[11px] text-[var(--console-muted)]">
            <Show when={props.scopeLabel}>{(label) => <span>{label()}</span>}</Show>
            <span class="console-mono">{t("{0} sessions", [formatInt(props.sessionCount)])}</span>
            <Show when={elapsed() >= ELAPSED_VISIBLE_AFTER_SECONDS}>
              <span class="console-mono">{t("Waited {0}s", [elapsed()])}</span>
            </Show>
          </p>
          <Show when={props.overrideCount}>
            {(count) => (
              <p class="flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-[var(--console-muted)]">
                <span>{t("{0} pricing rules are active and unaffected.", [count()])}</span>
                <button
                  type="button"
                  onClick={() => props.onShowOverrides()}
                  class="font-medium text-[var(--brand-ink)] underline underline-offset-2 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                >
                  {t("View rules")}
                </button>
              </p>
            )}
          </Show>
        </div>
      </div>
      <SkeletonCards count={2} />
    </div>
  );
}

function LoadError(props: { title: string; detail?: string; onRetry: () => void }): JSX.Element {
  return (
    <EmptyState
      role="alert"
      tone="error"
      icon={<XCircle class="size-5" aria-hidden="true" />}
      title={props.title}
    >
      <Show when={props.detail}>{(detail) => <p>{detail()}</p>}</Show>
      <button
        type="button"
        onClick={() => props.onRetry()}
        class="mt-1 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-1 text-xs font-medium text-[var(--console-text)] hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        {t("Retry")}
      </button>
    </EmptyState>
  );
}

function UnmatchedPanel(props: {
  unmatched: UnmatchedPricing;
  pricing: ModelPricingState;
  agentCatalog: AgentCatalog;
  scopeLabel: string | null;
  sessionCount: number;
  onShowOverrides: () => void;
}): JSX.Element {
  const readyUnmatched = () => (props.unmatched.status === "ready" ? props.unmatched : null);

  return (
    <Switch>
      <Match when={props.unmatched.status === "pending"}>
        <UnmatchedCountingPanel
          scopeLabel={props.scopeLabel}
          sessionCount={props.sessionCount}
          overrideCount={props.pricing.overrides?.length ?? null}
          onShowOverrides={() => props.onShowOverrides()}
        />
      </Match>
      <Match when={props.unmatched.status === "error"}>
        <LoadError
          title={t("Could not count unmatched models")}
          detail={t("Pricing rules are unaffected; session costs still use them.")}
          onRetry={() => props.pricing.retryUnmatched()}
        />
      </Match>
      <Match when={readyUnmatched()}>
        {(ready) => {
          const countedAt = () => formatClock(ready().updatedAt);
          return (
            <div class="space-y-2.5">
              <Collapsible open={ready().refreshing}>
                {() => (
                  <div
                    role="status"
                    class="flex items-center gap-2 pb-1 text-[11px] text-[var(--console-muted)] tabular-nums"
                  >
                    <span>{t("Updating · showing results from {0}", [countedAt()])}</span>
                    <IndeterminateBar />
                  </div>
                )}
              </Collapsible>
              <PricingUnmatchedTab
                unmatchedModels={ready().models}
                agentCatalog={props.agentCatalog}
                savingModel={props.pricing.pendingModel}
                emptySummary={[
                  props.scopeLabel,
                  t("{0} sessions", [formatInt(props.sessionCount)]),
                  t("Counted at {0}", [countedAt()]),
                ]
                  .filter(Boolean)
                  .join(" · ")}
                onSave={async (request) => {
                  await props.pricing.saveOverride(request);
                }}
              />
            </div>
          );
        }}
      </Match>
    </Switch>
  );
}

export function PricingDrawer(props: PricingDrawerProps): JSX.Element {
  const [activeTab, setActiveTab] = createSignal<PricingDrawerTab>(untrack(() => props.initialTab));
  let wasOpen = untrack(() => props.open);

  createEffect(
    () => ({ open: props.open, initialTab: props.initialTab }),
    ({ open, initialTab }) => {
      if (open && !wasOpen) {
        setActiveTab(initialTab);
      }
      wasOpen = open;
    },
  );

  const overrideAttentionCount = createMemo(
    () =>
      (props.pricing.overrides ?? []).filter(
        (item) => item.officialPriceAvailable || item.targetMissing,
      ).length,
  );
  const overridesState = () =>
    props.pricing.overridesError ? "error" : props.pricing.overrides ? "ready" : "pending";

  return (
    <DrawerDialog
      open={props.open}
      onOpenChange={(nextOpen) => props.onOpenChange(nextOpen)}
      title={t("Model pricing")}
      variant="panel"
      side="right"
      footer={
        <div class="flex flex-wrap items-center justify-between gap-2">
          <p role="status" class="min-h-4 min-w-0 flex-1 text-xs text-[var(--console-muted)]">
            <Show when={props.pricing.refreshStatus === "error"}>
              {t("Could not update models and prices.")}
            </Show>
            <Show when={props.pricing.refreshStatus === "changed"}>
              {t("Models and prices updated.")}
            </Show>
            <Show when={props.pricing.refreshStatus === "unchanged"}>
              {t("Models and prices are up to date.")}
            </Show>
            <Show when={props.pricing.historyPhase === "failed"}>
              <span class="block">{t("Could not recalculate session costs.")}</span>
            </Show>
            <Show when={props.pricing.historyPhase === "repricing"}>
              <span class="block">{t("Recalculating session costs…")}</span>
            </Show>
          </p>
          <button
            type="button"
            disabled={props.pricing.refreshStatus === "pending"}
            onClick={() => props.pricing.refreshModels()}
            class="shrink-0 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-1.5 text-xs font-medium text-[var(--console-text)] hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] disabled:opacity-60"
          >
            <BusyButtonLabel
              busy={props.pricing.refreshStatus === "pending"}
              busyLabel={t("Checking for updates…")}
            >
              {t("Update models and prices")}
            </BusyButtonLabel>
          </button>
        </div>
      }
    >
      <div
        role="tablist"
        aria-label={t("Pricing sections")}
        class="mb-3 grid grid-cols-2 gap-1 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-1"
      >
        <TabButton
          selected={activeTab() === "unmatched"}
          onSelect={() => {
            if (activeTab() !== "unmatched") playSound("segment.tick", { index: 0 });
            setActiveTab("unmatched");
          }}
        >
          <span>{t("Unmatched")}</span>
          <TabCount
            state={props.pricing.unmatched.status}
            value={
              props.pricing.unmatched.status === "ready" ? props.pricing.unmatched.models.length : 0
            }
            refreshing={
              props.pricing.unmatched.status === "ready" && props.pricing.unmatched.refreshing
            }
          />
        </TabButton>
        <TabButton
          selected={activeTab() === "overrides"}
          onSelect={() => {
            if (activeTab() !== "overrides") playSound("segment.tick", { index: 1 });
            setActiveTab("overrides");
          }}
        >
          <span>{t("Overrides")}</span>
          <TabCount state={overridesState()} value={props.pricing.overrides?.length ?? 0} />
          <Show when={overrideAttentionCount() > 0}>
            <span aria-hidden="true" class="size-1.5 rounded-full bg-[var(--console-warning)]" />
          </Show>
        </TabButton>
      </div>

      <Switch fallback={<SkeletonCards count={2} />}>
        <Match when={activeTab() === "unmatched"}>
          <UnmatchedPanel
            unmatched={props.pricing.unmatched}
            pricing={props.pricing}
            agentCatalog={props.agentCatalog}
            scopeLabel={props.scopeLabel}
            sessionCount={props.sessionCount}
            onShowOverrides={() => setActiveTab("overrides")}
          />
        </Match>
        <Match when={overridesState() === "error"}>
          <LoadError
            title={t("Could not load pricing rules")}
            onRetry={() => props.pricing.retryOverrides()}
          />
        </Match>
        <Match when={props.pricing.overrides}>
          {(overrides) => (
            <PricingOverridesTab
              overrides={overrides()}
              pendingModel={props.pricing.pendingModel}
              onSave={async (request) => {
                await props.pricing.saveOverride(request);
              }}
              onAcknowledge={async (model) => {
                await props.pricing.acknowledgeOfficial(model);
              }}
              onDelete={async (model) => {
                await props.pricing.deleteOverride(model);
              }}
            />
          )}
        </Match>
      </Switch>
    </DrawerDialog>
  );
}
