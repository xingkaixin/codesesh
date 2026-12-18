import type {
  ModelPriceOverrideView,
  PricingRatePerMillion,
  UpsertPricingOverrideRequest,
} from "@codesesh/contract";
import { useState } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { EmptyState } from "../ui/empty-state";
import { Collapsible } from "../ui/collapsible";
import { Popconfirm } from "../ui/popconfirm";
import { Pencil, Receipt, Trash2, X } from "../ui/icons";
import { cn } from "../../lib/utils";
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

function RateStrip({ rates }: { rates: PricingRatePerMillion }) {
  useLocale();
  const formatted = formatRateSummaryValues(rates);

  return (
    <dl className="console-mono grid grid-cols-4 gap-2 text-[11px]">
      <div>
        <dt className="text-[10px] text-[var(--console-muted)]">{t("In")}</dt>
        <dd className="font-medium text-[var(--console-text)]">{formatted.input}</dd>
      </div>
      <div>
        <dt className="text-[10px] text-[var(--console-muted)]">{t("Out")}</dt>
        <dd className="font-medium text-[var(--console-text)]">{formatted.output}</dd>
      </div>
      <div>
        <dt className="text-[10px] text-[var(--console-muted)]">{t("CR")}</dt>
        <dd className="font-medium text-[var(--console-text)]">{formatted.cacheRead}</dd>
      </div>
      <div>
        <dt className="text-[10px] text-[var(--console-muted)]">{t("CW")}</dt>
        <dd className="font-medium text-[var(--console-text)]">{formatted.cacheWrite}</dd>
      </div>
    </dl>
  );
}

function RateComparisonTable({
  currentRates,
  officialRates,
}: {
  currentRates: PricingRatePerMillion | null;
  officialRates: PricingRatePerMillion | null;
}) {
  useLocale();
  const current = currentRates ? formatRateSummaryValues(currentRates) : null;
  const official = officialRates ? formatRateSummaryValues(officialRates) : null;
  const diffClass = (a?: string, b?: string) =>
    a !== undefined && b !== undefined && a !== b
      ? "font-semibold text-[var(--console-warning)]"
      : "text-[var(--console-text)]";

  return (
    <table className="w-full border-collapse text-[11px] tabular-nums">
      <thead>
        <tr className="text-[10px] text-[var(--console-muted)]">
          <th scope="col" className="pb-1 text-left font-medium">
            {t("Manual USD / 1M")}
          </th>
          <th scope="col" className="pb-1 text-right font-medium">
            {t("In")}
          </th>
          <th scope="col" className="pb-1 text-right font-medium">
            {t("Out")}
          </th>
          <th scope="col" className="pb-1 text-right font-medium">
            {t("CR")}
          </th>
          <th scope="col" className="pb-1 text-right font-medium">
            {t("CW")}
          </th>
        </tr>
      </thead>
      <tbody className="divide-y divide-[var(--console-warning-border)]/50">
        <tr>
          <th
            scope="row"
            className="py-1 text-left font-medium text-[var(--console-text-secondary)]"
          >
            {t("Your rule")}
          </th>
          {current ? (
            <>
              <td className="console-mono py-1 text-right text-[var(--console-text)]">
                {current.input}
              </td>
              <td className="console-mono py-1 text-right text-[var(--console-text)]">
                {current.output}
              </td>
              <td className="console-mono py-1 text-right text-[var(--console-text)]">
                {current.cacheRead}
              </td>
              <td className="console-mono py-1 text-right text-[var(--console-text)]">
                {current.cacheWrite}
              </td>
            </>
          ) : (
            <td colSpan={4} className="py-1 text-right text-[var(--console-muted)]">
              {t("Unavailable")}
            </td>
          )}
        </tr>
        <tr>
          <th scope="row" className="py-1 text-left font-medium text-[var(--console-warning)]">
            {t("Official price")}
          </th>
          {official ? (
            <>
              <td
                className={cn(
                  "console-mono py-1 text-right",
                  diffClass(current?.input, official.input),
                )}
              >
                {official.input}
              </td>
              <td
                className={cn(
                  "console-mono py-1 text-right",
                  diffClass(current?.output, official.output),
                )}
              >
                {official.output}
              </td>
              <td
                className={cn(
                  "console-mono py-1 text-right",
                  diffClass(current?.cacheRead, official.cacheRead),
                )}
              >
                {official.cacheRead}
              </td>
              <td
                className={cn(
                  "console-mono py-1 text-right",
                  diffClass(current?.cacheWrite, official.cacheWrite),
                )}
              >
                {official.cacheWrite}
              </td>
            </>
          ) : (
            <td colSpan={4} className="py-1 text-right text-[var(--console-muted)]">
              {t("Unavailable")}
            </td>
          )}
        </tr>
      </tbody>
    </table>
  );
}

export function PricingOverridesTab({
  overrides,
  pendingModel,
  onSave,
  onAcknowledge,
  onDelete,
}: PricingOverridesTabProps) {
  useLocale();

  const [editingModel, setEditingModel] = useState<string | null>(null);
  const [actionError, setActionError] = useState<{ modelKey: string; message: string } | null>(
    null,
  );
  const sorted = sortOverridesByAttention(overrides);

  if (sorted.length === 0) {
    return (
      <EmptyState
        icon={<Receipt className="size-5" aria-hidden="true" />}
        title={t("No custom pricing overrides yet")}
      />
    );
  }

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
    <div className="divide-y divide-[var(--console-border)] overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)]">
      {sorted.map((item) => {
        const isEditing = editingModel === item.modelKey;
        const busy = pendingModel === item.modelKey || pendingModel === item.displayModel;
        const cardError = actionError?.modelKey === item.modelKey ? actionError.message : null;
        const rowToneClass = isEditing
          ? "bg-[var(--console-surface-muted)]"
          : item.officialPriceAvailable
            ? "bg-[color-mix(in_oklab,var(--console-warning-bg)_52%,var(--console-surface))]"
            : item.targetMissing
              ? "bg-[color-mix(in_oklab,var(--console-error-bg)_42%,var(--console-surface))]"
              : "";

        return (
          <section key={item.modelKey} className={cn("p-3.5", rowToneClass)}>
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0 flex-1 space-y-0.5">
                <p className="console-mono break-all text-xs font-semibold text-[var(--console-text)]">
                  {item.displayModel}
                </p>
                <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[11px] text-[var(--console-muted)]">
                  <span>{item.kind === "remap" ? t("Remap") : t("Manual USD / 1M")}</span>
                  {item.kind === "remap" && item.targetModel ? (
                    <span className="console-mono truncate">{`→ ${item.targetModel}`}</span>
                  ) : null}
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-0.5">
                <button
                  type="button"
                  disabled={busy}
                  aria-label={isEditing ? t("Close") : t("Edit")}
                  title={isEditing ? t("Close") : t("Edit")}
                  onClick={() => setEditingModel(isEditing ? null : item.modelKey)}
                  className={ICON_ACTION_CLASS}
                >
                  {isEditing ? (
                    <X className="size-3.5" aria-hidden="true" />
                  ) : (
                    <Pencil className="size-3.5" aria-hidden="true" />
                  )}
                </button>
                <Popconfirm
                  title={t("Remove this custom pricing rule?")}
                  description={t(
                    "Affected sessions will fall back to official or unmatched pricing. Your custom rates will not be kept.",
                  )}
                  confirmLabel={t("Remove rule")}
                  disabled={busy}
                  onConfirm={() => runCardAction(item.modelKey, () => onDelete(item.modelKey))}
                  triggerAriaLabel={t("Remove")}
                  triggerTitle={t("Remove")}
                  triggerClassName={cn(
                    ICON_ACTION_CLASS,
                    "hover:bg-[var(--console-error-bg)] hover:text-[var(--console-error)]",
                  )}
                >
                  <Trash2 className="size-3.5" aria-hidden="true" />
                </Popconfirm>
              </div>
            </div>

            {item.officialPriceAvailable ? (
              <div className="mt-2.5 space-y-2.5">
                <p className="text-xs font-medium text-[var(--console-warning)]">
                  {t("Official pricing is now available. Your custom rule is still active.")}
                </p>
                <RateComparisonTable
                  currentRates={item.effectiveRates}
                  officialRates={item.officialRates}
                />
                <div className="flex flex-wrap items-center gap-2 pt-0.5">
                  <Popconfirm
                    title={t("Switch to official pricing?")}
                    description={t(
                      "Your custom pricing rule will be removed and replaced with official rates.",
                    )}
                    confirmLabel={t("Remove rule")}
                    disabled={busy}
                    onConfirm={() => runCardAction(item.modelKey, () => onDelete(item.modelKey))}
                    triggerClassName="rounded-sm bg-[var(--brand)] px-2.5 py-1 text-xs font-medium text-[var(--brand-fg)] motion-hover hover:bg-[var(--brand-hover)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
                  >
                    {t("Use official price")}
                  </Popconfirm>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      void runCardAction(item.modelKey, () => onAcknowledge(item.modelKey));
                    }}
                    className="rounded-sm px-2.5 py-1 text-xs font-medium text-[var(--console-text-secondary)] motion-hover hover:bg-[var(--console-surface)]/70 hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
                  >
                    {t("Keep custom rule")}
                  </button>
                </div>
              </div>
            ) : item.targetMissing ? (
              <p role="alert" className="mt-2 text-xs text-[var(--console-error)]">
                {t("Target official model {0} is missing. Edit or remove this rule.", [
                  item.targetModel ?? item.displayModel,
                ])}
              </p>
            ) : item.effectiveRates ? (
              <div className="mt-2.5">
                <RateStrip rates={item.effectiveRates} />
              </div>
            ) : null}

            <Collapsible open={Boolean(cardError)}>
              {() => (
                <p role="alert" className="mt-2 text-xs text-[var(--console-error)]">
                  {cardError}
                </p>
              )}
            </Collapsible>

            {isEditing ? (
              <PricingRuleEditor
                model={item.displayModel}
                initialKind={item.kind}
                initialTargetModel={item.targetModel}
                initialRates={item.kind === "manual" ? item.effectiveRates : null}
                saving={busy}
                onSave={async (request) => {
                  await onSave(request);
                  setEditingModel(null);
                }}
                onCancel={() => setEditingModel(null)}
              />
            ) : null}
          </section>
        );
      })}
    </div>
  );
}
