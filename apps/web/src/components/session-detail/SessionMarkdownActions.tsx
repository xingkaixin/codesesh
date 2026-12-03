import type { SessionDetail } from "@codesesh/contract";
import { useCopySessionAsMarkdown } from "../../hooks/useCopySessionAsMarkdown";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { Copy, Download } from "../ui/icons";
import { BusyButtonLabel } from "../ui/stable-button-label";

const ACTION_BUTTON_CLASS =
  "motion-hover motion-press inline-flex h-7 shrink-0 items-center gap-1.5 rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs font-medium text-[var(--console-text-secondary)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-60";

export function SessionMarkdownActions({ session }: { session: SessionDetail }) {
  useLocale();

  const {
    copySessionAsMarkdown,
    downloadSessionAsMarkdown,
    isCopying,
    isDownloading,
    sessionCopyNotice,
  } = useCopySessionAsMarkdown();

  return (
    <div className="flex items-center justify-end gap-2">
      <span
        role="status"
        aria-live="polite"
        className="min-w-0 truncate text-xs text-[var(--console-muted)]"
      >
        {sessionCopyNotice ?? ""}
      </span>
      <button
        type="button"
        disabled={isCopying}
        onClick={() => void copySessionAsMarkdown(session)}
        className={ACTION_BUTTON_CLASS}
      >
        <BusyButtonLabel busy={isCopying} busyLabel={t("Copying…")}>
          <Copy className="size-3.5 text-[var(--console-muted)]" aria-hidden="true" />
          {t("Copy as Markdown")}
        </BusyButtonLabel>
      </button>
      <button
        type="button"
        disabled={isDownloading}
        onClick={() => void downloadSessionAsMarkdown(session)}
        className={ACTION_BUTTON_CLASS}
      >
        <BusyButtonLabel busy={isDownloading} busyLabel={t("Downloading…")}>
          <Download className="size-3.5 text-[var(--console-muted)]" aria-hidden="true" />
          {t("Download .md")}
        </BusyButtonLabel>
      </button>
    </div>
  );
}
