import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { lazy, Suspense, useEffect, useState } from "react";
import { formatSessionReference, type SessionDetail } from "@codesesh/contract";
import { FileText, Funnel } from "../ui/icons";
import { StableSwapLabel } from "../ui/stable-button-label";
import type { SessionMessagePaging } from "../../hooks/useSessionDetail";
import { ErrorBoundary } from "../ErrorBoundary";
import { RenderProfiler } from "../RenderProfiler";
import { DrawerDialog } from "../DrawerDialog";
import type { SessionDetailToc } from "./toc";
import type { SessionFilterState } from "./filter-state";
import type { FileChangeSummary } from "./file-change";
import { FileChangeTracker, getFileTrackerItemCount } from "./FileChangeTracker";
import type { SessionAnchorScrollHandler } from "./scroll-behavior";
import { SessionFilterPanel, type SessionFilterPanelProps } from "./FilterPanel";
import { countActiveFilterChips } from "./FilterChips";

// The receipt is only reachable from its drawer, so it downloads on open.
const InteractiveReceipt = lazy(() =>
  import("../InteractiveReceipt").then((m) => ({ default: m.InteractiveReceipt })),
);

function ReceiptPlaceholder() {
  useLocale();

  return (
    <div className="h-[calc(100dvh-5.5rem)] min-h-[420px] rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)]" />
  );
}

export function DeferredInteractiveReceipt({
  session,
  messagePaging,
  open: controlledOpen,
  onOpenChange,
}: {
  session: SessionDetail;
  messagePaging?: SessionMessagePaging;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
}) {
  useLocale();

  const [uncontrolledOpen, setUncontrolledOpen] = useState(false);
  const open = controlledOpen ?? uncontrolledOpen;
  const setOpen = (next: boolean) => {
    if (onOpenChange) onOpenChange(next);
    else setUncontrolledOpen(next);
  };
  const [ready, setReady] = useState(false);
  const loadMore = messagePaging?.loadMore;
  const pageLoading = messagePaging?.loading ?? false;
  const pageFailed = messagePaging?.failed ?? false;
  useEffect(() => {
    if (open && !pageLoading && !pageFailed) loadMore?.();
  }, [open, pageLoading, pageFailed, loadMore, session.messages.length]);

  useEffect(() => {
    if (!open) return;

    let secondFrame = 0;
    const firstFrame = requestAnimationFrame(() => {
      secondFrame = requestAnimationFrame(() => setReady(true));
    });

    return () => {
      cancelAnimationFrame(firstFrame);
      if (secondFrame) cancelAnimationFrame(secondFrame);
    };
  }, [open]);

  return (
    <>
      <button
        type="button"
        aria-expanded={open}
        aria-label={t("Open session receipt")}
        onClick={() => {
          setReady(false);
          setOpen(true);
        }}
        className="console-mono fixed top-1/2 right-0 z-40 hidden h-32 w-10 -translate-y-1/2 items-center justify-center rounded-l-sm border border-r-0 border-[var(--console-border)] bg-[var(--console-surface)] text-[10px] font-semibold tracking-[0.14em] text-[var(--console-text)] uppercase shadow-[var(--shadow-overlay)] motion-hover hover:bg-[var(--console-surface-muted)] min-[1025px]:flex"
      >
        <span className="[writing-mode:vertical-rl]">{t("Receipt")}</span>
      </button>
      <DrawerDialog
        open={open}
        onOpenChange={(nextOpen) => {
          setOpen(nextOpen);
          if (!nextOpen) setReady(false);
        }}
        title={t("Session Receipt")}
        variant="desktop"
      >
        {messagePaging ? (
          <div
            className="p-4 text-sm text-[var(--console-muted)]"
            role={pageFailed ? "alert" : "status"}
          >
            <p>{pageFailed ? t("Unable to load this session.") : t("Loading…")}</p>
            {pageFailed && (
              <button
                type="button"
                onClick={loadMore}
                className="mt-3 rounded-sm border border-[var(--console-border)] px-3 py-1.5 text-[var(--console-text)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]"
              >
                {t("Retry")}
              </button>
            )}
          </div>
        ) : ready ? (
          <RenderProfiler id="InteractiveReceipt">
            <ErrorBoundary>
              <Suspense fallback={<ReceiptPlaceholder />}>
                <InteractiveReceipt
                  key={formatSessionReference(session.reference)}
                  session={session}
                  minWidthQuery="(min-width: 0px)"
                />
              </Suspense>
            </ErrorBoundary>
          </RenderProfiler>
        ) : (
          <ReceiptPlaceholder />
        )}
      </DrawerDialog>
    </>
  );
}

const AUX_BUTTON_CLASS =
  "console-mono motion-hover inline-flex h-9 items-center gap-2 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-3 text-xs font-semibold tracking-[0.12em] text-[var(--console-text)] uppercase shadow-[var(--shadow-raised)] hover:bg-[var(--console-surface-muted)]";

/** Below 1280px the filter chips collapse into this row: one button that opens
 *  the aside in a drawer, labelled with the number of active tool chips. */
export function SessionDetailAuxControls({
  toc,
  state,
  fileChangeSummary,
  onOpen,
}: {
  toc: SessionDetailToc;
  state: SessionFilterState;
  fileChangeSummary: FileChangeSummary;
  onOpen: (panel: "toc" | "files") => void;
}) {
  useLocale();

  const fileCount = getFileTrackerItemCount(fileChangeSummary);
  const chipCount = countActiveFilterChips(toc, state);

  return (
    <div className="hidden flex-wrap gap-2 min-[1025px]:flex min-[1280px]:hidden">
      <button type="button" onClick={() => onOpen("toc")} className={AUX_BUTTON_CLASS}>
        <Funnel className="size-3.5 shrink-0 text-[var(--brand)]" />
        <StableSwapLabel
          active={chipCount > 0}
          activeLabel={t("{0} filters", [chipCount])}
          inactiveLabel={t("Content filters")}
        />
      </button>
      {fileCount > 0 ? (
        <button type="button" onClick={() => onOpen("files")} className={AUX_BUTTON_CLASS}>
          <FileText className="size-3.5 shrink-0 text-[var(--console-accent)]" /> {t("Files")}{" "}
          <span className="tabular-nums text-[var(--console-muted)]">{fileCount}</span>
        </button>
      ) : null}
    </div>
  );
}

export function SessionDetailAuxOverlay({
  openPanel,
  fileChangeSummary,
  baseDirectory,
  onClose,
  onJumpToAnchor,
  ...panelProps
}: SessionFilterPanelProps & {
  openPanel: "toc" | "files" | null;
  fileChangeSummary: FileChangeSummary;
  baseDirectory: string;
  onClose: () => void;
  onJumpToAnchor: SessionAnchorScrollHandler;
}) {
  useLocale();

  useEffect(() => {
    if (!openPanel) return;
    const desktopQuery = window.matchMedia("(min-width: 1280px)");
    const closeOnDesktop = () => {
      if (desktopQuery.matches) onClose();
    };
    desktopQuery.addEventListener("change", closeOnDesktop);
    closeOnDesktop();
    return () => {
      desktopQuery.removeEventListener("change", closeOnDesktop);
    };
  }, [onClose, openPanel]);

  return (
    <DrawerDialog
      open={openPanel !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={openPanel === "files" ? t("File Tracker") : t("Content filters")}
      variant="filters"
    >
      {openPanel ? (
        openPanel === "toc" ? (
          <SessionFilterPanel {...panelProps} />
        ) : (
          <FileChangeTracker
            summary={fileChangeSummary}
            baseDirectory={baseDirectory}
            onJumpToAnchor={onJumpToAnchor}
          />
        )
      ) : null}
    </DrawerDialog>
  );
}
