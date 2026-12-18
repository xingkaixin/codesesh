import type { SessionDetail } from "@codesesh/contract";
import { useCopySessionAsMarkdown } from "../../hooks/useCopySessionAsMarkdown";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { Copy, Download } from "../ui/icons";

const ICON_ACTION_CLASS =
  "motion-hover motion-press inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-60";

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
    <div className="flex w-full min-w-0 flex-wrap items-center justify-end gap-x-2 gap-y-1.5 md:w-auto md:flex-nowrap">
      <span
        role="status"
        aria-live="polite"
        className={cn(
          "order-2 w-full text-right text-xs leading-snug break-words text-[var(--console-muted)] md:order-none md:w-auto md:max-w-[220px] md:truncate",
          !sessionCopyNotice && "sr-only",
        )}
      >
        {sessionCopyNotice ?? ""}
      </span>
      <div className="flex shrink-0 items-center gap-0.5">
        <button
          type="button"
          disabled={isCopying}
          aria-label={isCopying ? t("Copying…") : t("Copy as Markdown")}
          title={isCopying ? t("Copying…") : t("Copy as Markdown")}
          onClick={() => void copySessionAsMarkdown(session)}
          className={ICON_ACTION_CLASS}
        >
          <Copy className="size-3.5 shrink-0" aria-hidden="true" />
        </button>
        <button
          type="button"
          disabled={isDownloading}
          aria-label={isDownloading ? t("Downloading…") : t("Download .md")}
          title={isDownloading ? t("Downloading…") : t("Download .md")}
          onClick={() => void downloadSessionAsMarkdown(session)}
          className={ICON_ACTION_CLASS}
        >
          <Download className="size-3.5 shrink-0" aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}
