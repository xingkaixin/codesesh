import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";

export function ResourceLoadFailure(props: {
  title: string;
  message: string;
  onRetry: () => void;
  class?: string;
}): JSX.Element {
  return (
    <div
      role="alert"
      class={`rounded-[10px] bg-[var(--console-error-bg)] px-3 py-2.5 text-[var(--console-error)] shadow-[inset_0_0_0_1px_var(--console-error-border)] ${props.class ?? ""}`}
    >
      <p class="text-xs font-medium">{props.title}</p>
      <p class="console-mono mt-1 break-words text-[11px]">{props.message}</p>
      <button
        type="button"
        onClick={() => props.onRetry()}
        class="mt-2 inline-flex h-6 items-center rounded-md border border-[var(--console-error-border)] bg-[var(--console-surface)] px-2 text-[11px] font-medium motion-hover hover:bg-[var(--console-error-bg)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        {t("Retry")}
      </button>
    </div>
  );
}
