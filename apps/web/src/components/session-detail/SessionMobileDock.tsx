import { useEffect, useRef, useState } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { MobileDockTray } from "../app/MobileDockTray";
import { ScrollArea } from "../ui/scroll-area";
import { useMobileSessionDock } from "../app/MobileSessionDockContext";
import {
  ChevronDown,
  ChevronUp,
  FileText,
  Funnel,
  LayoutDashboard,
  LoaderCircle,
  Search,
  X,
} from "../ui/icons";
import { FileChangeTracker, getFileTrackerItemCount } from "./FileChangeTracker";
import type { FileChangeSummary } from "./file-change";
import { countActiveFilterChips } from "./FilterChips";
import { SessionFilterPanel, type SessionFilterPanelProps } from "./FilterPanel";
import type { SessionAnchorScrollHandler } from "./scroll-behavior";

type MobileTray = "filters" | "files" | null;

export interface SessionMobileFindBinding {
  open: boolean;
  query: string;
  activeIndex: number;
  matchCount: number;
  searching: boolean;
  failed: boolean;
  onRetry: () => void;
  onChangeQuery: (query: string) => void;
  onPrev: () => void;
  onNext: () => void;
  onOpen: () => void;
  onClose: () => void;
}

/**
 * Registers the mobile session-context bottom dock (Navigation / Filters / Files / Find)
 * and receipt opener while a session detail view is mounted. Renders nothing inline.
 */
export function SessionMobileDockBridge({
  toc,
  state,
  actions,
  visibleUnitCount,
  fileChangeSummary,
  baseDirectory,
  onJumpToAnchor,
  find,
  onOpenReceipt,
}: SessionFilterPanelProps & {
  fileChangeSummary: FileChangeSummary;
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
  find: SessionMobileFindBinding;
  onOpenReceipt: () => void;
}) {
  const locale = useLocale();
  const {
    setSessionDock,
    setOpenReceipt,
    toggleQuickNav,
    quickNavOpen,
    closeQuickNav,
    isMobileViewport = true,
  } = useMobileSessionDock();
  const [tray, setTray] = useState<MobileTray>(null);
  const quickNavTriggerRef = useRef<HTMLButtonElement>(null);
  const filtersTriggerRef = useRef<HTMLButtonElement>(null);
  const filesTriggerRef = useRef<HTMLButtonElement>(null);

  const activeFilterCount = countActiveFilterChips(toc, state);
  const fileCount = getFileTrackerItemCount(fileChangeSummary);
  const {
    open: findOpen,
    query: findQuery,
    activeIndex: findActiveIndex,
    matchCount: findMatchCount,
    searching: findSearching,
    failed: findFailed,
    onRetry: onFindRetry,
    onChangeQuery: onFindChangeQuery,
    onPrev: onFindPrev,
    onNext: onFindNext,
    onOpen: onFindOpen,
    onClose: onFindClose,
  } = find;

  useEffect(() => {
    setOpenReceipt(() => onOpenReceipt);
    return () => setOpenReceipt(null);
  }, [onOpenReceipt, setOpenReceipt]);

  useEffect(() => {
    if (!isMobileViewport) {
      setSessionDock(null);
      return;
    }
    const closeTray = () => setTray(null);

    const trayContent = (
      <>
        <MobileDockTray
          open={tray === "filters"}
          onOpenChange={(nextOpen) => {
            if (!nextOpen) setTray(null);
          }}
          title={t("Content filters")}
          headerAction={
            <button
              type="button"
              onClick={actions.resetAll}
              className="console-mono motion-hover rounded-sm px-1.5 py-0.5 text-[10.5px] text-[var(--brand-ink)] hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              {t("Reset")}
            </button>
          }
          finalFocusRef={filtersTriggerRef}
        >
          <ScrollArea
            capThumb
            className="min-h-0 flex-1"
            viewportClassName="overflow-y-auto overscroll-contain"
          >
            <SessionFilterPanel
              toc={toc}
              state={state}
              actions={actions}
              visibleUnitCount={visibleUnitCount}
              embedded
            />
          </ScrollArea>
        </MobileDockTray>
        <MobileDockTray
          open={tray === "files"}
          onOpenChange={(nextOpen) => {
            if (!nextOpen) setTray(null);
          }}
          title={t("File Tracker")}
          titleBadge={
            fileCount > 0 ? (
              <span className="console-mono inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--console-surface-muted)] px-1.5 text-[10.5px] font-semibold text-[var(--console-muted)]">
                {fileCount}
              </span>
            ) : null
          }
          finalFocusRef={filesTriggerRef}
        >
          <ScrollArea
            capThumb
            className="min-h-0 flex-1"
            viewportClassName="overflow-y-auto overscroll-contain"
          >
            <FileChangeTracker
              summary={fileChangeSummary}
              baseDirectory={baseDirectory}
              onJumpToAnchor={(anchorId, behavior) => {
                setTray(null);
                onJumpToAnchor(anchorId, behavior);
              }}
              embedded
            />
          </ScrollArea>
        </MobileDockTray>
      </>
    );

    const counterText = findMatchCount > 0 ? `${findActiveIndex + 1} / ${findMatchCount}` : "0 / 0";
    const hasFindQuery = findQuery.trim().length > 0;

    const bar = findOpen ? (
      <div
        role="search"
        aria-label={t("Find in session")}
        className="focus-ring-within flex h-full items-center gap-1.5 rounded-full px-2.5"
      >
        <Search aria-hidden="true" className="size-4 shrink-0 text-[var(--brand-ink)]" />
        <input
          type="search"
          enterKeyHint="search"
          autoFocus
          value={findQuery}
          onChange={(event) => onFindChangeQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === "Enter") {
              event.preventDefault();
              if (event.shiftKey) onFindPrev();
              else onFindNext();
            } else if (event.key === "Escape") {
              event.preventDefault();
              onFindClose();
            }
          }}
          placeholder={t("Find in session…")}
          aria-label={t("Find in session")}
          className="focus-ring-input min-w-0 flex-1 bg-transparent text-base text-[var(--console-text)] placeholder:text-[var(--console-muted)]"
        />
        {hasFindQuery ? (
          <span
            aria-live="polite"
            className="console-mono inline-flex shrink-0 items-center gap-1 text-[11px] text-[var(--console-muted)] tabular-nums"
          >
            {findSearching ? (
              <LoaderCircle aria-hidden="true" className="size-3 animate-spin" />
            ) : null}
            {findFailed ? (
              <button type="button" className="underline" onClick={onFindRetry}>
                {t("Retry")}
              </button>
            ) : (
              counterText
            )}
          </span>
        ) : null}
        <div className="flex shrink-0 items-center gap-0.5 border-l border-[var(--console-border)] pl-1">
          <button
            type="button"
            onClick={onFindPrev}
            disabled={findMatchCount === 0}
            aria-label={t("Previous match")}
            className="focus-ring inline-flex size-8 items-center justify-center rounded-full text-[var(--console-text)] motion-press disabled:opacity-40"
          >
            <ChevronUp aria-hidden="true" className="size-4" />
          </button>
          <button
            type="button"
            onClick={onFindNext}
            disabled={findMatchCount === 0}
            aria-label={t("Next match")}
            className="focus-ring inline-flex size-8 items-center justify-center rounded-full text-[var(--console-text)] motion-press disabled:opacity-40"
          >
            <ChevronDown aria-hidden="true" className="size-4" />
          </button>
          <button
            type="button"
            onClick={onFindClose}
            aria-label={t("Close find")}
            className="focus-ring inline-flex size-8 items-center justify-center rounded-full bg-[var(--console-surface-muted)] text-[var(--console-text)] motion-press"
          >
            <X aria-hidden="true" className="size-4" />
          </button>
        </div>
      </div>
    ) : (
      <div className="grid h-full grid-cols-4 items-center">
        <button
          ref={quickNavTriggerRef}
          type="button"
          aria-expanded={quickNavOpen}
          aria-haspopup="dialog"
          onClick={() => {
            setTray(null);
            toggleQuickNav();
          }}
          className={cn(
            "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
            quickNavOpen
              ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
              : "text-[var(--console-muted)]",
          )}
        >
          <LayoutDashboard aria-hidden="true" className="size-[19px] shrink-0" />
          <span className="flex max-w-full items-center gap-0.5 text-[10.5px] leading-[13px]">
            <span className="truncate">{t("Navigation")}</span>
            {quickNavOpen ? (
              <ChevronDown aria-hidden="true" className="size-3 shrink-0" />
            ) : (
              <ChevronUp aria-hidden="true" className="size-3 shrink-0" />
            )}
          </span>
        </button>

        <button
          ref={filtersTriggerRef}
          type="button"
          aria-expanded={tray === "filters"}
          aria-haspopup="dialog"
          onClick={() => {
            closeQuickNav();
            setTray((cur) => (cur === "filters" ? null : "filters"));
          }}
          className={cn(
            "relative flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
            tray === "filters" || activeFilterCount > 0
              ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
              : "text-[var(--console-muted)]",
          )}
        >
          <Funnel aria-hidden="true" className="size-[19px] shrink-0" />
          <span className="flex max-w-full items-center gap-0.5 text-[10.5px] leading-[13px]">
            <span className="truncate">{t("Filters")}</span>
            {tray === "filters" ? (
              <ChevronDown aria-hidden="true" className="size-3 shrink-0" />
            ) : (
              <ChevronUp aria-hidden="true" className="size-3 shrink-0" />
            )}
          </span>
          {activeFilterCount > 0 ? (
            <span className="console-mono absolute top-1 right-3.5 inline-flex h-[15px] min-w-[15px] items-center justify-center rounded-full bg-[var(--brand)] px-1 text-[9px] font-bold text-[var(--brand-fg)]">
              {activeFilterCount}
            </span>
          ) : null}
        </button>

        <button
          ref={filesTriggerRef}
          type="button"
          disabled={fileCount === 0}
          aria-expanded={tray === "files"}
          aria-haspopup="dialog"
          onClick={() => {
            closeQuickNav();
            setTray((cur) => (cur === "files" ? null : "files"));
          }}
          className={cn(
            "relative flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-40",
            tray === "files"
              ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
              : "text-[var(--console-muted)]",
          )}
        >
          <FileText aria-hidden="true" className="size-[19px] shrink-0" />
          <span className="flex max-w-full items-center gap-0.5 text-[10.5px] leading-[13px]">
            <span className="truncate">{t("Files")}</span>
            {fileCount > 0 ? (
              tray === "files" ? (
                <ChevronDown aria-hidden="true" className="size-3 shrink-0" />
              ) : (
                <ChevronUp aria-hidden="true" className="size-3 shrink-0" />
              )
            ) : null}
          </span>
          {fileCount > 0 ? (
            <span
              className={cn(
                "console-mono absolute top-1 right-3.5 inline-flex h-[15px] min-w-[15px] items-center justify-center rounded-full px-1 text-[9px] font-bold",
                tray === "files"
                  ? "bg-[var(--brand)] text-[var(--brand-fg)]"
                  : "bg-[var(--console-accent)] text-[var(--console-accent-fg)]",
              )}
            >
              {fileCount}
            </span>
          ) : null}
        </button>

        <button
          type="button"
          onClick={() => {
            closeQuickNav();
            setTray(null);
            onFindOpen();
          }}
          className="flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 text-[var(--console-muted)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <Search aria-hidden="true" className="size-[19px] shrink-0" />
          <span className="max-w-full truncate text-[10.5px] leading-[13px]">{t("Find")}</span>
        </button>
      </div>
    );

    setSessionDock({
      disableFold: findOpen || tray !== null || quickNavOpen,
      tray: trayContent,
      trayOpen: tray !== null,
      onCloseTray: closeTray,
      quickNavTriggerRef,
      foldedIcon:
        activeFilterCount > 0 ? (
          <Funnel aria-hidden="true" className="size-4" />
        ) : (
          <Search aria-hidden="true" className="size-4" />
        ),
      foldedLabel: activeFilterCount > 0 ? t("{0} filters", [activeFilterCount]) : t("Filters"),
      bar,
    });
  }, [
    actions,
    activeFilterCount,
    baseDirectory,
    closeQuickNav,
    fileChangeSummary,
    fileCount,
    findActiveIndex,
    findFailed,
    findMatchCount,
    findOpen,
    findQuery,
    findSearching,
    isMobileViewport,
    locale,
    onFindChangeQuery,
    onFindClose,
    onFindNext,
    onFindOpen,
    onFindPrev,
    onFindRetry,
    onJumpToAnchor,
    quickNavOpen,
    setSessionDock,
    state,
    toc,
    toggleQuickNav,
    tray,
    visibleUnitCount,
  ]);

  useEffect(() => {
    return () => setSessionDock(null);
  }, [setSessionDock]);

  return null;
}
