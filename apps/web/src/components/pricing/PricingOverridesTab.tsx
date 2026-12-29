import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type {
  ModelPriceOverrideView,
  PricingRatePerMillion,
  UpsertPricingOverrideRequest,
} from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { Collapsible } from "../ui/collapsible";
import { EmptyState } from "../ui/empty-state";
import { Pencil, Receipt, Trash2, X } from "../ui/icons";
import { Popconfirm } from "../ui/popconfirm";
import { PricingRuleEditor } from "./PricingRuleEditor";
import { formatRateSummaryValues, sortOverridesByAttention } from "./pricing-format";

export interface PricingOverridesTabProps {
  overrides: readonly ModelPriceOverrideView[];
  pendingModel: string | null;
  onSave: (request: UpsertPricingOverrideRequest) => Promise<void>;
  onAcknowledge: (model: string) => Promise<void>;
  onDelete: (model: string) => Promise<void>;
}

const ICON_ACTION_CLASS =
  "inline-flex size-7 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50";

function RateStrip(props: { rates: PricingRatePerMillion }): JSX.Element {
  const formatted = createMemo(() => formatRateSummaryValues(props.rates));

  return (
    <dl class="console-mono grid grid-cols-4 gap-2 text-[11px]">
      <div>
        <dt class="text-[10px] text-[var(--console-muted)]">{t("In")}</dt>
        <dd class="font-medium text-[var(--console-text)]">{formatted().input}</dd>
      </div>
      <div>
        <dt class="text-[10px] text-[var(--console-muted)]">{t("Out")}</dt>
        <dd class="font-medium text-[var(--console-text)]">{formatted().output}</dd>
      </div>
      <div>
        <dt class="text-[10px] text-[var(--console-muted)]">{t("CR")}</dt>
        <dd class="font-medium text-[var(--console-text)]">{formatted().cacheRead}</dd>
      </div>
      <div>
        <dt class="text-[10px] text-[var(--console-muted)]">{t("CW")}</dt>
        <dd class="font-medium text-[var(--console-text)]">{formatted().cacheWrite}</dd>
      </div>
    </dl>
  );
}

function RateComparisonTable(props: {
  currentRates: PricingRatePerMillion | null;
  officialRates: PricingRatePerMillion | null;
}): JSX.Element {
  const current = createMemo(() =>
    props.currentRates ? formatRateSummaryValues(props.currentRates) : null,
  );
  const official = createMemo(() =>
    props.officialRates ? formatRateSummaryValues(props.officialRates) : null,
  );
  const diffClass = (a?: string, b?: string) =>
    a !== undefined && b !== undefined && a !== b
      ? "font-semibold text-[var(--console-warning)]"
      : "text-[var(--console-text)]";

  return (
    <table class="w-full border-collapse text-[11px] tabular-nums">
      <thead>
        <tr class="text-[10px] text-[var(--console-muted)]">
          <th scope="col" class="pb-1 text-left font-medium">
            {t("Manual USD / 1M")}
          </th>
          <th scope="col" class="pb-1 text-right font-medium">
            {t("In")}
          </th>
          <th scope="col" class="pb-1 text-right font-medium">
            {t("Out")}
          </th>
          <th scope="col" class="pb-1 text-right font-medium">
            {t("CR")}
          </th>
          <th scope="col" class="pb-1 text-right font-medium">
            {t("CW")}
          </th>
        </tr>
      </thead>
      <tbody class="divide-y divide-[var(--console-warning-border)]/50">
        <tr>
          <th scope="row" class="py-1 text-left font-medium text-[var(--console-text-secondary)]">
            {t("Your rule")}
          </th>
          <Show
            when={current()}
            fallback={
              <td colspan={4} class="py-1 text-right text-[var(--console-muted)]">
                {t("Unavailable")}
              </td>
            }
          >
            {(cur) => (
              <>
                <td class="console-mono py-1 text-right text-[var(--console-text)]">
                  {cur().input}
                </td>
                <td class="console-mono py-1 text-right text-[var(--console-text)]">
                  {cur().output}
                </td>
                <td class="console-mono py-1 text-right text-[var(--console-text)]">
                  {cur().cacheRead}
                </td>
                <td class="console-mono py-1 text-right text-[var(--console-text)]">
                  {cur().cacheWrite}
                </td>
              </>
            )}
          </Show>
        </tr>
        <tr>
          <th scope="row" class="py-1 text-left font-medium text-[var(--console-warning)]">
            {t("Official price")}
          </th>
          <Show
            when={official()}
            fallback={
              <td colspan={4} class="py-1 text-right text-[var(--console-muted)]">
                {t("Unavailable")}
              </td>
            }
          >
            {(off) => (
              <>
                <td
                  class={cn(
                    "console-mono py-1 text-right",
                    diffClass(current()?.input, off().input),
                  )}
                >
                  {off().input}
                </td>
                <td
                  class={cn(
                    "console-mono py-1 text-right",
                    diffClass(current()?.output, off().output),
                  )}
                >
                  {off().output}
                </td>
                <td
                  class={cn(
                    "console-mono py-1 text-right",
                    diffClass(current()?.cacheRead, off().cacheRead),
                  )}
                >
                  {off().cacheRead}
                </td>
                <td
                  class={cn(
                    "console-mono py-1 text-right",
                    diffClass(current()?.cacheWrite, off().cacheWrite),
                  )}
                >
                  {off().cacheWrite}
                </td>
              </>
            )}
          </Show>
        </tr>
      </tbody>
    </table>
  );
}

export function PricingOverridesTab(props: PricingOverridesTabProps): JSX.Element {
  const [editingModel, setEditingModel] = createSignal<string | null>(null);
  const [actionError, setActionError] = createSignal<{ modelKey: string; message: string } | null>(
    null,
  );
  const sorted = createMemo(() => sortOverridesByAttention(props.overrides));

  const runCardAction = async (modelKey: string, action: () => Promise<void>) => {
    setActionError(null);
    try {
      await action();
    } catch (error) {
      setActionError({
        modelKey,
        message: error instanceof Error ? error.message : t("Pricing action failed."),
      });
    }
  };

  return (
    <Show
      when={sorted().length > 0}
      fallback={
        <EmptyState
          icon={<Receipt class="size-5" aria-hidden="true" />}
          title={t("No custom pricing overrides yet")}
        />
      }
    >
      <div class="divide-y divide-[var(--console-border)] overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)]">
        <For each={sorted()} keyed={(item) => item.modelKey}>
          {(item) => {
            const isEditing = () => editingModel() === item().modelKey;
            const busy = () =>
              props.pendingModel === item().modelKey || props.pendingModel === item().displayModel;
            const cardError = () => {
              const err = actionError();
              return err?.modelKey === item().modelKey ? err.message : null;
            };
            const rowToneClass = () =>
              isEditing()
                ? "bg-[var(--console-surface-muted)]"
                : item().officialPriceAvailable
                  ? "bg-[color-mix(in_oklab,var(--console-warning-bg)_52%,var(--console-surface))]"
                  : item().targetMissing
                    ? "bg-[color-mix(in_oklab,var(--console-error-bg)_42%,var(--console-surface))]"
                    : "";

            return (
              <section class={cn("p-3.5", rowToneClass())}>
                <div class="flex items-start justify-between gap-2">
                  <div class="min-w-0 flex-1 space-y-0.5">
                    <p class="console-mono break-all text-xs font-semibold text-[var(--console-text)]">
                      {item().displayModel}
                    </p>
                    <div class="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[11px] text-[var(--console-muted)]">
                      <span>{item().kind === "remap" ? t("Remap") : t("Manual USD / 1M")}</span>
                      <Show when={item().kind === "remap" && item().targetModel}>
                        {(targetModel) => (
                          <span class="console-mono truncate">{`→ ${targetModel()}`}</span>
                        )}
                      </Show>
                    </div>
                  </div>

                  <div class="flex shrink-0 items-center gap-0.5">
                    <button
                      type="button"
                      disabled={busy()}
                      aria-label={isEditing() ? t("Close") : t("Edit")}
                      title={isEditing() ? t("Close") : t("Edit")}
                      onClick={() => setEditingModel(isEditing() ? null : item().modelKey)}
                      class={ICON_ACTION_CLASS}
                    >
                      <Show
                        when={isEditing()}
                        fallback={<Pencil class="size-3.5" aria-hidden="true" />}
                      >
                        <X class="size-3.5" aria-hidden="true" />
                      </Show>
                    </button>
                    <Popconfirm
                      title={t("Remove this custom pricing rule?")}
                      description={t(
                        "Affected sessions will fall back to official or unmatched pricing. Your custom rates will not be kept.",
                      )}
                      confirmLabel={t("Remove rule")}
                      disabled={busy()}
                      onConfirm={() =>
                        runCardAction(item().modelKey, () => props.onDelete(item().modelKey))
                      }
                      triggerAriaLabel={t("Remove")}
                      triggerTitle={t("Remove")}
                      triggerClassName={cn(
                        ICON_ACTION_CLASS,
                        "hover:bg-[var(--console-error-bg)] hover:text-[var(--console-error)]",
                      )}
                    >
                      <Trash2 class="size-3.5" aria-hidden="true" />
                    </Popconfirm>
                  </div>
                </div>

                <Switch>
                  <Match when={item().officialPriceAvailable}>
                    <div class="mt-2.5 space-y-2.5">
                      <p class="text-xs font-medium text-[var(--console-warning)]">
                        {t("Official pricing is now available. Your custom rule is still active.")}
                      </p>
                      <RateComparisonTable
                        currentRates={item().effectiveRates}
                        officialRates={item().officialRates}
                      />
                      <div class="flex flex-wrap items-center gap-2 pt-0.5">
                        <Popconfirm
                          title={t("Switch to official pricing?")}
                          description={t(
                            "Your custom pricing rule will be removed and replaced with official rates.",
                          )}
                          confirmLabel={t("Remove rule")}
                          disabled={busy()}
                          onConfirm={() =>
                            runCardAction(item().modelKey, () => props.onDelete(item().modelKey))
                          }
                          triggerClassName="rounded-sm bg-[var(--brand)] px-2.5 py-1 text-xs font-medium text-[var(--brand-fg)] motion-hover hover:bg-[var(--brand-hover)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
                        >
                          {t("Use official price")}
                        </Popconfirm>
                        <button
                          type="button"
                          disabled={busy()}
                          onClick={() => {
                            void runCardAction(item().modelKey, () =>
                              props.onAcknowledge(item().modelKey),
                            );
                          }}
                          class="rounded-sm px-2.5 py-1 text-xs font-medium text-[var(--console-text-secondary)] motion-hover hover:bg-[var(--console-surface)]/70 hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
                        >
                          {t("Keep custom rule")}
                        </button>
                      </div>
                    </div>
                  </Match>
                  <Match when={item().targetMissing}>
                    <p role="alert" class="mt-2 text-xs text-[var(--console-error)]">
                      {t("Target official model {0} is missing. Edit or remove this rule.", [
                        item().targetModel ?? item().displayModel,
                      ])}
                    </p>
                  </Match>
                  <Match when={item().effectiveRates}>
                    {(rates) => (
                      <div class="mt-2.5">
                        <RateStrip rates={rates()} />
                      </div>
                    )}
                  </Match>
                </Switch>

                <Collapsible open={Boolean(cardError())}>
                  {() => (
                    <p role="alert" class="mt-2 text-xs text-[var(--console-error)]">
                      {cardError()}
                    </p>
                  )}
                </Collapsible>

                <Show when={isEditing()}>
                  <PricingRuleEditor
                    model={item().displayModel}
                    initialKind={item().kind}
                    initialTargetModel={item().targetModel}
                    initialRates={item().kind === "manual" ? item().effectiveRates : null}
                    saving={busy()}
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
