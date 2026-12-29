import { Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { formatInt } from "../../lib/format";
import { X } from "../ui/icons";
import type { PricingDrawerTab } from "../pricing/PricingDrawer";

export interface PricingNoticeProps {
  visible: boolean;
  attentionCount: number;
  unmatchedCount: number;
  officialAvailableCount: number;
  unmatchedError?: boolean;
  overridesError?: boolean;
  onRetry?: () => void;
  onOpenPricing: (tab: PricingDrawerTab) => void;
  onDismiss: () => void;
}

export function PricingNotice(props: PricingNoticeProps): JSX.Element {
  const unmatchedError = () => props.unmatchedError ?? false;
  const overridesError = () => props.overridesError ?? false;
  const hasError = () => unmatchedError() || overridesError();
  const show = () => props.visible && (props.attentionCount > 0 || hasError());

  const summary = createMemo(() => {
    if (hasError()) {
      if (unmatchedError() && overridesError()) {
        return t("Couldn't load model pricing.");
      }
      if (unmatchedError()) {
        return t("Could not count unmatched models");
      }
      return t("Couldn't load pricing overrides.");
    }
    if (props.unmatchedCount > 0 && props.officialAvailableCount > 0) {
      return t("{0} unmatched · {1} official updates", [
        formatInt(props.unmatchedCount),
        formatInt(props.officialAvailableCount),
      ]);
    }
    if (props.officialAvailableCount > 0) {
      return t("{0} models now have official pricing", [formatInt(props.officialAvailableCount)]);
    }
    if (props.unmatchedCount > 0) {
      return t("{0} unmatched models missing pricing", [formatInt(props.unmatchedCount)]);
    }
    return t("{0} pricing rules need review", [formatInt(props.attentionCount)]);
  });

  const primaryTab = (): PricingDrawerTab =>
    overridesError() && !unmatchedError()
      ? "overrides"
      : unmatchedError() || props.unmatchedCount > 0
        ? "unmatched"
        : "overrides";

  return (
    <Show when={show()}>
      <div
        role={hasError() ? "alert" : "status"}
        class={
          hasError()
            ? "inline-flex max-w-full flex-wrap items-center gap-2 rounded-[10px] border border-[var(--console-error-border)] bg-[var(--console-error-bg)] px-2.5 py-1.5 text-xs text-[var(--console-error)] shadow-[var(--shadow-overlay)]"
            : "inline-flex max-w-full flex-wrap items-center gap-2 rounded-[10px] border border-[var(--console-warning-border)] bg-[var(--console-warning-bg)] px-2.5 py-1.5 text-xs text-[var(--console-warning)] shadow-[var(--shadow-overlay)]"
        }
      >
        <span class="console-mono font-medium">{summary()}</span>
        <Show when={hasError() && props.onRetry}>
          <button
            type="button"
            onClick={() => props.onRetry?.()}
            class="font-medium underline underline-offset-2 hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            {t("Retry")}
          </button>
        </Show>
        <button
          type="button"
          onClick={() => props.onOpenPricing(primaryTab())}
          class="font-medium underline underline-offset-2 hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          {t("Review pricing")}
        </button>
        <Show when={!hasError() && props.unmatchedCount > 0 && props.officialAvailableCount > 0}>
          <button
            type="button"
            onClick={() => props.onOpenPricing("overrides")}
            class="font-medium underline underline-offset-2 hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            {t("View official rates")}
          </button>
        </Show>
        <button
          type="button"
          onClick={() => props.onDismiss()}
          aria-label={t("Dismiss pricing notice")}
          class={
            hasError()
              ? "rounded-sm p-0.5 text-[var(--console-error)] hover:bg-[var(--console-surface)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              : "rounded-sm p-0.5 text-[var(--console-warning)] hover:bg-[var(--console-surface)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          }
        >
          <X class="size-3.5" aria-hidden="true" />
        </button>
      </div>
    </Show>
  );
}
