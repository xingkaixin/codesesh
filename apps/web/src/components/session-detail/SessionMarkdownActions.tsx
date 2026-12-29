import type { JSX } from "@solidjs/web";
import type { SessionDetail } from "@codesesh/contract";
import { useCopySessionAsMarkdown } from "../../hooks/useCopySessionAsMarkdown";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { Copy, Download } from "../ui/icons";

const ICON_ACTION_CLASS =
  "motion-hover motion-press inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-60";

export function SessionMarkdownActions(props: { session: SessionDetail }): JSX.Element {
  const markdownActions = useCopySessionAsMarkdown();

  return (
    <div class="flex w-full min-w-0 flex-wrap items-center justify-end gap-x-2 gap-y-1.5 md:w-auto md:flex-nowrap">
      <span
        role="status"
        aria-live="polite"
        class={cn(
          "order-2 w-full text-right text-xs leading-snug break-words text-[var(--console-muted)] md:order-none md:w-auto md:max-w-[220px] md:truncate",
          !markdownActions.sessionCopyNotice && "sr-only",
        )}
      >
        {markdownActions.sessionCopyNotice ?? ""}
      </span>
      <div class="flex shrink-0 items-center gap-0.5">
        <button
          type="button"
          disabled={markdownActions.isCopying}
          aria-label={markdownActions.isCopying ? t("Copying…") : t("Copy as Markdown")}
          title={markdownActions.isCopying ? t("Copying…") : t("Copy as Markdown")}
          onClick={() => void markdownActions.copySessionAsMarkdown(props.session)}
          class={ICON_ACTION_CLASS}
        >
          <Copy class="size-3.5 shrink-0" aria-hidden="true" />
        </button>
        <button
          type="button"
          disabled={markdownActions.isDownloading}
          aria-label={markdownActions.isDownloading ? t("Downloading…") : t("Download .md")}
          title={markdownActions.isDownloading ? t("Downloading…") : t("Download .md")}
          onClick={() => void markdownActions.downloadSessionAsMarkdown(props.session)}
          class={ICON_ACTION_CLASS}
        >
          <Download class="size-3.5 shrink-0" aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}
