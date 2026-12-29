import { Show, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { MobileDockTray } from "../app/MobileDockTray";
import { useMobileSessionDock, type SessionDockOverride } from "../app/MobileSessionDockContext";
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
import { ScrollArea } from "../ui/scroll-area";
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

export interface SessionMobileDockBridgeProps extends SessionFilterPanelProps {
  fileChangeSummary: FileChangeSummary;
  baseDirectory: string;
  onJumpToAnchor: SessionAnchorScrollHandler;
  find: SessionMobileFindBinding;
  onOpenReceipt: () => void;
}

/**
 * Registers the mobile session-context bottom dock (Navigation / Filters / Files / Find)
 * and receipt opener while a session detail view is mounted. Renders nothing inline.
 */
export function SessionMobileDockBridge(props: SessionMobileDockBridgeProps): JSX.Element {
  const mobileDock = useMobileSessionDock();
  const [tray, setTray] = createSignal<MobileTray>(null);
  const quickNavTriggerRef: { current: HTMLButtonElement | null } = { current: null };
  const filtersTriggerRef: { current: HTMLButtonElement | null } = { current: null };
  const filesTriggerRef: { current: HTMLButtonElement | null } = { current: null };

  const activeFilterCount = createMemo(() => countActiveFilterChips(props.toc, props.state));
  const fileCount = createMemo(() => getFileTrackerItemCount(props.fileChangeSummary));
  const isMobileViewport = () => mobileDock.isMobileViewport ?? true;

  createEffect(
    () => ({ setOpenReceipt: mobileDock.setOpenReceipt, onOpenReceipt: props.onOpenReceipt }),
    ({ setOpenReceipt, onOpenReceipt }) => {
      setOpenReceipt(() => {
        onOpenReceipt();
      });
      return () => setOpenReceipt(null);
    },
  );

  const closeTray = () => setTray(null);

  const dockOverride: SessionDockOverride = {
    get disableFold() {
      return props.find.open || tray() !== null || mobileDock.quickNavOpen;
    },
    get trayOpen() {
      return tray() !== null;
    },
    onCloseTray: closeTray,
    quickNavTriggerRef,
    get foldedLabel() {
      const count = activeFilterCount();
      return count > 0 ? t("{0} filters", [count]) : t("Filters");
    },
    foldedIcon: () => (
      <Show when={activeFilterCount() > 0} fallback={<Search aria-hidden="true" class="size-4" />}>
        <Funnel aria-hidden="true" class="size-4" />
      </Show>
    ),
    tray: () => (
      <>
        <MobileDockTray
          open={tray() === "filters"}
          onOpenChange={(nextOpen) => {
            if (!nextOpen) setTray(null);
          }}
          title={t("Content filters")}
          headerAction={
            <button
              type="button"
              onClick={() => props.actions.resetAll()}
              class="console-mono motion-hover rounded-sm px-1.5 py-0.5 text-[10.5px] text-[var(--brand-ink)] hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              {t("Reset")}
            </button>
          }
          finalFocusRef={filtersTriggerRef}
        >
          <ScrollArea
            capThumb
            class="min-h-0 flex-1"
            viewportClassName="overflow-y-auto overscroll-contain"
          >
            <SessionFilterPanel
              toc={props.toc}
              state={props.state}
              actions={props.actions}
              visibleUnitCount={props.visibleUnitCount}
              embedded
            />
          </ScrollArea>
        </MobileDockTray>
        <MobileDockTray
          open={tray() === "files"}
          onOpenChange={(nextOpen) => {
            if (!nextOpen) setTray(null);
          }}
          title={t("File Tracker")}
          titleBadge={
            <Show when={fileCount() > 0}>
              <span class="console-mono inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-[var(--console-surface-muted)] px-1.5 text-[10.5px] font-semibold text-[var(--console-muted)]">
                {fileCount()}
              </span>
            </Show>
          }
          finalFocusRef={filesTriggerRef}
        >
          <ScrollArea
            capThumb
            class="min-h-0 flex-1"
            viewportClassName="overflow-y-auto overscroll-contain"
          >
            <FileChangeTracker
              summary={props.fileChangeSummary}
              baseDirectory={props.baseDirectory}
              onJumpToAnchor={(anchorId, behavior) => {
                setTray(null);
                props.onJumpToAnchor(anchorId, behavior);
              }}
              embedded
            />
          </ScrollArea>
        </MobileDockTray>
      </>
    ),
    bar: () => (
      <Show
        when={props.find.open}
        fallback={
          <div class="grid h-full grid-cols-4 items-center">
            <button
              ref={(el) => {
                quickNavTriggerRef.current = el;
              }}
              type="button"
              aria-expanded={mobileDock.quickNavOpen ? "true" : "false"}
              aria-haspopup="dialog"
              onClick={() => {
                setTray(null);
                mobileDock.toggleQuickNav();
              }}
              class={[
                "flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                mobileDock.quickNavOpen
                  ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                  : "text-[var(--console-muted)]",
              ]}
            >
              <LayoutDashboard aria-hidden="true" class="size-[19px] shrink-0" />
              <span class="flex max-w-full items-center gap-0.5 text-[10.5px] leading-[13px]">
                <span class="truncate">{t("Navigation")}</span>
                <Show
                  when={mobileDock.quickNavOpen}
                  fallback={<ChevronUp aria-hidden="true" class="size-3 shrink-0" />}
                >
                  <ChevronDown aria-hidden="true" class="size-3 shrink-0" />
                </Show>
              </span>
            </button>

            <button
              ref={(el) => {
                filtersTriggerRef.current = el;
              }}
              type="button"
              aria-expanded={tray() === "filters" ? "true" : "false"}
              aria-haspopup="dialog"
              onClick={() => {
                mobileDock.closeQuickNav();
                setTray((cur) => (cur === "filters" ? null : "filters"));
              }}
              class={[
                "relative flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                tray() === "filters" || activeFilterCount() > 0
                  ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                  : "text-[var(--console-muted)]",
              ]}
            >
              <Funnel aria-hidden="true" class="size-[19px] shrink-0" />
              <span class="flex max-w-full items-center gap-0.5 text-[10.5px] leading-[13px]">
                <span class="truncate">{t("Filters")}</span>
                <Show
                  when={tray() === "filters"}
                  fallback={<ChevronUp aria-hidden="true" class="size-3 shrink-0" />}
                >
                  <ChevronDown aria-hidden="true" class="size-3 shrink-0" />
                </Show>
              </span>
              <Show when={activeFilterCount() > 0}>
                <span class="console-mono absolute top-1 right-3.5 inline-flex h-[15px] min-w-[15px] items-center justify-center rounded-full bg-[var(--brand)] px-1 text-[9px] font-bold text-[var(--brand-fg)]">
                  {activeFilterCount()}
                </span>
              </Show>
            </button>

            <button
              ref={(el) => {
                filesTriggerRef.current = el;
              }}
              type="button"
              disabled={fileCount() === 0}
              aria-expanded={tray() === "files" ? "true" : "false"}
              aria-haspopup="dialog"
              onClick={() => {
                mobileDock.closeQuickNav();
                setTray((cur) => (cur === "files" ? null : "files"));
              }}
              class={[
                "relative flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-40",
                tray() === "files"
                  ? "bg-[var(--dock-active-pill)] font-semibold text-[var(--brand-ink)]"
                  : "text-[var(--console-muted)]",
              ]}
            >
              <FileText aria-hidden="true" class="size-[19px] shrink-0" />
              <span class="flex max-w-full items-center gap-0.5 text-[10.5px] leading-[13px]">
                <span class="truncate">{t("Files")}</span>
                <Show when={fileCount() > 0}>
                  <Show
                    when={tray() === "files"}
                    fallback={<ChevronUp aria-hidden="true" class="size-3 shrink-0" />}
                  >
                    <ChevronDown aria-hidden="true" class="size-3 shrink-0" />
                  </Show>
                </Show>
              </span>
              <Show when={fileCount() > 0}>
                <span
                  class={[
                    "console-mono absolute top-1 right-3.5 inline-flex h-[15px] min-w-[15px] items-center justify-center rounded-full px-1 text-[9px] font-bold",
                    tray() === "files"
                      ? "bg-[var(--brand)] text-[var(--brand-fg)]"
                      : "bg-[var(--console-accent)] text-[var(--console-accent-fg)]",
                  ]}
                >
                  {fileCount()}
                </span>
              </Show>
            </button>

            <button
              type="button"
              onClick={() => {
                mobileDock.closeQuickNav();
                setTray(null);
                props.find.onOpen();
              }}
              class="flex h-full min-w-0 flex-col items-center justify-center gap-0.5 rounded-full px-1 text-[var(--console-muted)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            >
              <Search aria-hidden="true" class="size-[19px] shrink-0" />
              <span class="max-w-full truncate text-[10.5px] leading-[13px]">{t("Find")}</span>
            </button>
          </div>
        }
      >
        <div
          role="search"
          aria-label={t("Find in session")}
          class="focus-ring-within flex h-full items-center gap-1.5 rounded-full px-2.5"
        >
          <Search aria-hidden="true" class="size-4 shrink-0 text-[var(--brand-ink)]" />
          <input
            ref={(el) => {
              queueMicrotask(() => {
                if (el.isConnected) el.focus();
              });
            }}
            type="search"
            enterkeyhint="search"
            autofocus
            value={props.find.query}
            onInput={(event) => props.find.onChangeQuery(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.isComposing) return;
              if (event.key === "Enter") {
                event.preventDefault();
                if (event.shiftKey) props.find.onPrev();
                else props.find.onNext();
              } else if (event.key === "Escape") {
                event.preventDefault();
                props.find.onClose();
              }
            }}
            placeholder={t("Find in session…")}
            aria-label={t("Find in session")}
            class="focus-ring-input min-w-0 flex-1 bg-transparent text-base text-[var(--console-text)] placeholder:text-[var(--console-muted)]"
          />
          <Show when={props.find.query.trim().length > 0}>
            <span
              aria-live="polite"
              class="console-mono inline-flex shrink-0 items-center gap-1 text-[11px] text-[var(--console-muted)] tabular-nums"
            >
              <Show when={props.find.searching}>
                <LoaderCircle aria-hidden="true" class="size-3 animate-spin" />
              </Show>
              <Show
                when={props.find.failed}
                fallback={
                  props.find.matchCount > 0
                    ? `${props.find.activeIndex + 1} / ${props.find.matchCount}`
                    : "0 / 0"
                }
              >
                <button type="button" class="underline" onClick={() => props.find.onRetry()}>
                  {t("Retry")}
                </button>
              </Show>
            </span>
          </Show>
          <div class="flex shrink-0 items-center gap-0.5 border-l border-[var(--console-border)] pl-1">
            <button
              type="button"
              onClick={() => props.find.onPrev()}
              disabled={props.find.matchCount === 0}
              aria-label={t("Previous match")}
              class="focus-ring inline-flex size-8 items-center justify-center rounded-full text-[var(--console-text)] motion-press disabled:opacity-40"
            >
              <ChevronUp aria-hidden="true" class="size-4" />
            </button>
            <button
              type="button"
              onClick={() => props.find.onNext()}
              disabled={props.find.matchCount === 0}
              aria-label={t("Next match")}
              class="focus-ring inline-flex size-8 items-center justify-center rounded-full text-[var(--console-text)] motion-press disabled:opacity-40"
            >
              <ChevronDown aria-hidden="true" class="size-4" />
            </button>
            <button
              type="button"
              onClick={() => props.find.onClose()}
              aria-label={t("Close find")}
              class="focus-ring inline-flex size-8 items-center justify-center rounded-full bg-[var(--console-surface-muted)] text-[var(--console-text)] motion-press"
            >
              <X aria-hidden="true" class="size-4" />
            </button>
          </div>
        </div>
      </Show>
    ),
  };

  createEffect(
    () => ({ mobile: isMobileViewport(), setSessionDock: mobileDock.setSessionDock }),
    ({ mobile, setSessionDock }) => {
      if (!mobile) {
        setSessionDock(null);
        return;
      }
      setSessionDock(dockOverride);
      return () => setSessionDock(null);
    },
  );

  return null;
}
