import { Loading, Show, createEffect, createMemo, createSignal, lazy, omit } from "solid-js";
import type { JSX } from "@solidjs/web";
import { formatSessionReference, type SessionDetail } from "@codesesh/contract";
import type { SessionMessagePaging } from "../../hooks/useSessionDetail";
import { t } from "../../i18n/translate";
import { DrawerDialog } from "../DrawerDialog";
import { ErrorBoundary } from "../ErrorBoundary";
import { RenderProfiler } from "../RenderProfiler";
import { FileText, Funnel } from "../ui/icons";
import { StableSwapLabel } from "../ui/stable-button-label";
import { FileChangeTracker, getFileTrackerItemCount } from "./FileChangeTracker";
import type { FileChangeSummary } from "./file-change";
import { countActiveFilterChips } from "./FilterChips";
import { SessionFilterPanel, type SessionFilterPanelProps } from "./FilterPanel";
import type { SessionFilterState } from "./filter-state";
import type { SessionAnchorScrollHandler } from "./scroll-behavior";
import type { SessionDetailToc } from "./toc";

// The receipt is only reachable from its drawer, so it downloads on open.
const InteractiveReceipt = lazy(() =>
  import("../InteractiveReceipt").then((m) => ({ default: m.InteractiveReceipt })),
);

function ReceiptPlaceholder(): JSX.Element {
  return (
    <div class="h-[calc(100dvh-5.5rem)] min-h-[420px] rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)]" />
  );
}

export function DeferredInteractiveReceipt(props: {
  session: SessionDetail;
  messagePaging?: SessionMessagePaging;
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
}): JSX.Element {
  const [uncontrolledOpen, setUncontrolledOpen] = createSignal(false);
  const open = () => props.open ?? uncontrolledOpen();
  const setOpen = (next: boolean) => {
    if (props.onOpenChange) props.onOpenChange(next);
    else setUncontrolledOpen(next);
  };
  const [ready, setReady] = createSignal(false);

  createEffect(
    () => ({
      open: open(),
      loading: props.messagePaging?.loading ?? false,
      failed: props.messagePaging?.failed ?? false,
      loadMore: props.messagePaging?.loadMore,
      messageCount: props.session.messages.length,
    }),
    ({ open: isOpen, loading, failed, loadMore }) => {
      if (isOpen && !loading && !failed) loadMore?.();
    },
  );

  createEffect(open, (isOpen) => {
    if (!isOpen) return;

    let secondFrame = 0;
    const firstFrame = requestAnimationFrame(() => {
      secondFrame = requestAnimationFrame(() => setReady(true));
    });

    return () => {
      cancelAnimationFrame(firstFrame);
      if (secondFrame) cancelAnimationFrame(secondFrame);
    };
  });

  return (
    <>
      <button
        type="button"
        aria-expanded={open() ? "true" : "false"}
        aria-label={t("Open session receipt")}
        onClick={() => {
          setReady(false);
          setOpen(true);
        }}
        class="console-mono fixed top-1/2 right-0 z-40 hidden h-32 w-10 -translate-y-1/2 items-center justify-center rounded-l-sm border border-r-0 border-[var(--console-border)] bg-[var(--console-surface)] text-[10px] font-semibold tracking-[0.14em] text-[var(--console-text)] uppercase shadow-[var(--shadow-overlay)] motion-hover hover:bg-[var(--console-surface-muted)] min-[1025px]:flex"
      >
        <span class="[writing-mode:vertical-rl]">{t("Receipt")}</span>
      </button>
      <DrawerDialog
        open={open()}
        onOpenChange={(nextOpen) => {
          setOpen(nextOpen);
          if (!nextOpen) setReady(false);
        }}
        title={t("Session Receipt")}
        variant="desktop"
      >
        <Show
          when={props.messagePaging}
          fallback={
            <Show when={ready()} fallback={<ReceiptPlaceholder />}>
              <RenderProfiler id="InteractiveReceipt">
                <ErrorBoundary>
                  <Loading fallback={<ReceiptPlaceholder />}>
                    <Show when={formatSessionReference(props.session.reference)} keyed>
                      <InteractiveReceipt
                        session={props.session}
                        minWidthQuery="(min-width: 0px)"
                      />
                    </Show>
                  </Loading>
                </ErrorBoundary>
              </RenderProfiler>
            </Show>
          }
        >
          {(paging) => (
            <div
              class="p-4 text-sm text-[var(--console-muted)]"
              role={paging().failed ? "alert" : "status"}
            >
              <p>{paging().failed ? t("Unable to load this session.") : t("Loading…")}</p>
              <Show when={paging().failed}>
                <button
                  type="button"
                  onClick={() => paging().loadMore()}
                  class="mt-3 rounded-sm border border-[var(--console-border)] px-3 py-1.5 text-[var(--console-text)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]"
                >
                  {t("Retry")}
                </button>
              </Show>
            </div>
          )}
        </Show>
      </DrawerDialog>
    </>
  );
}

const AUX_BUTTON_CLASS =
  "console-mono motion-hover inline-flex h-9 items-center gap-2 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-3 text-xs font-semibold tracking-[0.12em] text-[var(--console-text)] uppercase shadow-[var(--shadow-raised)] hover:bg-[var(--console-surface-muted)]";

/** Below 1280px the filter chips collapse into this row: one button that opens
 *  the aside in a drawer, labelled with the number of active tool chips. */
export function SessionDetailAuxControls(props: {
  toc: SessionDetailToc;
  state: SessionFilterState;
  fileChangeSummary: FileChangeSummary;
  onOpen: (panel: "toc" | "files") => void;
}): JSX.Element {
  const fileCount = createMemo(() => getFileTrackerItemCount(props.fileChangeSummary));
  const chipCount = createMemo(() => countActiveFilterChips(props.toc, props.state));

  return (
    <div class="hidden flex-wrap gap-2 min-[1025px]:flex min-[1280px]:hidden">
      <button type="button" onClick={() => props.onOpen("toc")} class={AUX_BUTTON_CLASS}>
        <Funnel class="size-3.5 shrink-0 text-[var(--brand)]" />
        <StableSwapLabel
          active={chipCount() > 0}
          activeLabel={t("{0} filters", [chipCount()])}
          inactiveLabel={t("Content filters")}
        />
      </button>
      <Show when={fileCount() > 0}>
        <button type="button" onClick={() => props.onOpen("files")} class={AUX_BUTTON_CLASS}>
          <FileText class="size-3.5 shrink-0 text-[var(--console-accent)]" /> {t("Files")}{" "}
          <span class="tabular-nums text-[var(--console-muted)]">{fileCount()}</span>
        </button>
      </Show>
    </div>
  );
}

export function SessionDetailAuxOverlay(
  props: SessionFilterPanelProps & {
    openPanel: "toc" | "files" | null;
    fileChangeSummary: FileChangeSummary;
    baseDirectory: string;
    onClose: () => void;
    onJumpToAnchor: SessionAnchorScrollHandler;
  },
): JSX.Element {
  const panelProps = omit(
    props,
    "openPanel",
    "fileChangeSummary",
    "baseDirectory",
    "onClose",
    "onJumpToAnchor",
  );

  createEffect(
    () => ({ openPanel: props.openPanel, onClose: props.onClose }),
    ({ openPanel, onClose }) => {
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
    },
  );

  return (
    <DrawerDialog
      open={props.openPanel !== null}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      title={props.openPanel === "files" ? t("File Tracker") : t("Content filters")}
      variant="filters"
    >
      <Show when={props.openPanel}>
        {(panel) => (
          <Show
            when={panel() === "toc"}
            fallback={
              <FileChangeTracker
                summary={props.fileChangeSummary}
                baseDirectory={props.baseDirectory}
                onJumpToAnchor={props.onJumpToAnchor}
              />
            }
          >
            <SessionFilterPanel {...panelProps} />
          </Show>
        )}
      </Show>
    </DrawerDialog>
  );
}
