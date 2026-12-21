import { useCallback, useEffect, useId, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { useLocale } from "../../hooks/useLocale";
import { useNodeClock, useNodes } from "../../hooks/useNodes";
import { usePopoverDialog } from "../../hooks/usePopoverDialog";
import { useScanStatus } from "../../hooks/useScanStatus";
import type { Theme } from "../../hooks/useUiPreferences";
import {
  getLanguageSnapshot,
  setLanguagePreference,
  subscribeLanguage,
  type LanguagePreference,
} from "../../i18n/language";
import { t } from "../../i18n/translate";
import { hasScanStatusIssue } from "../../lib/scan-format";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";
import { summarizeHubNodes, type HubNodesHealth } from "../nodes/node-status";
import { Globe, X } from "../ui/icons";
import {
  LANGUAGE_OPTIONS,
  LocalSummary,
  NodeSummary,
  PricingTriggerButton,
  SOUND_OPTIONS,
  THEME_OPTIONS,
} from "./SidebarFooter";

declare const __APP_VERSION__: string;

const TRIGGER_DOT_CLASS: Record<HubNodesHealth, string> = {
  healthy: "bg-[var(--positive)]",
  degraded: "bg-[var(--console-warning)]",
  offline: "bg-[var(--console-error)]",
  error: "bg-[var(--console-error)]",
  loading: "bg-[var(--console-muted)]",
};

/**
 * Compact header button shown below 1025px (where the sidebar is replaced by the
 * bottom dock). Houses Hub node status / local scan status, Pricing, Theme, and
 * Language so no sidebar footer functionality is lost on mobile.
 */
export function MobileUtilityMenu({
  hubEnabled,
  sessionCount,
  pricingAttentionCount,
  pricingError,
  onOpenPricing,
  onManageNodes,
  theme,
  onChangeTheme,
  soundEnabled = true,
  onChangeSoundEnabled,
  singleKeyShortcutsEnabled = true,
  onChangeSingleKeyShortcutsEnabled,
}: {
  hubEnabled: boolean;
  sessionCount: number;
  pricingAttentionCount?: number | null;
  pricingError?: boolean;
  onOpenPricing?: () => void;
  onManageNodes?: () => void;
  theme: Theme;
  onChangeTheme: (theme: Theme) => void;
  soundEnabled?: boolean;
  onChangeSoundEnabled?: (enabled: boolean) => void;
  singleKeyShortcutsEnabled?: boolean;
  onChangeSingleKeyShortcutsEnabled?: (enabled: boolean) => void;
}) {
  useLocale();
  const [open, setOpen] = useState(false);
  const [anchor, setAnchor] = useState<{ top: number; right: number }>({ top: 52, right: 12 });
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popupRef = useRef<HTMLDivElement>(null);
  const popupId = useId();

  const closeMenu = useCallback((restoreFocus = false) => {
    setOpen((previous) => {
      if (previous) playSound("overlay.close");
      return false;
    });
    if (restoreFocus) {
      queueMicrotask(() => triggerRef.current?.focus());
    }
  }, []);

  const toggleMenu = useCallback(() => {
    setOpen((previous) => {
      const next = !previous;
      if (next && triggerRef.current) {
        const rect = triggerRef.current.getBoundingClientRect();
        setAnchor({
          top: Math.round(rect.bottom + 8),
          right: Math.max(12, Math.round(window.innerWidth - rect.right)),
        });
      }
      playSound(next ? "overlay.open" : "overlay.close");
      return next;
    });
  }, []);

  usePopoverDialog(open, triggerRef, popupRef, closeMenu);

  useEffect(() => {
    if (!open || typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const mq = window.matchMedia("(min-width: 1025px)");
    const onChange = (event: MediaQueryListEvent) => {
      if (event.matches) setOpen(false);
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [open]);

  const { preference } = useSyncExternalStore(
    subscribeLanguage,
    getLanguageSnapshot,
    getLanguageSnapshot,
  );
  const nodes = useNodes();
  const now = useNodeClock();
  const scanStatus = useScanStatus();
  const health: HubNodesHealth = hubEnabled
    ? summarizeHubNodes(nodes.data?.nodes, now, nodes.isError).health
    : hasScanStatusIssue(scanStatus)
      ? "degraded"
      : "healthy";

  const hasBadgeAlert =
    health === "degraded" ||
    health === "offline" ||
    health === "error" ||
    Boolean(pricingError) ||
    (pricingAttentionCount ?? 0) > 0;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-label={t("Status & preferences")}
        title={t("Status & preferences")}
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-controls={open ? popupId : undefined}
        onClick={toggleMenu}
        className={cn(
          "relative inline-flex size-8 shrink-0 items-center justify-center rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-text-secondary)] motion-hover motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none min-[1025px]:hidden",
          open && "border-[var(--brand-line)] bg-[var(--brand-soft)] text-[var(--brand-ink)]",
        )}
      >
        {open ? (
          <X aria-hidden="true" className="size-4" />
        ) : (
          <Globe aria-hidden="true" className="size-4" />
        )}
        <span
          aria-hidden="true"
          className={cn(
            "absolute top-1 right-1 size-1.5 rounded-full ring-2 ring-[var(--console-surface)]",
            hasBadgeAlert ? "bg-[var(--brand)]" : TRIGGER_DOT_CLASS[health],
          )}
        />
      </button>
      {open && typeof document !== "undefined"
        ? createPortal(
            <div
              className="fixed z-50 min-[1025px]:hidden"
              style={{ top: anchor.top, right: anchor.right }}
            >
              <div
                ref={popupRef}
                id={popupId}
                role="dialog"
                tabIndex={-1}
                aria-label={t("Status & preferences")}
                className="motion-menu w-[min(340px,calc(100vw-24px))] rounded-2xl border border-[var(--console-border)] bg-[var(--console-surface)] p-3.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
              >
                <div className="mb-3 flex items-center justify-between gap-2">
                  <div className="inline-flex items-center gap-2">
                    <img src="/logo.svg?v=3" alt="" className="size-5 rounded-sm" />
                    <span className="console-display text-sm font-bold text-[var(--console-text)]">
                      CodeSesh
                    </span>
                    <span className="console-mono rounded-[6px] bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] text-[var(--console-muted)]">
                      v{__APP_VERSION__}
                    </span>
                  </div>
                  <button
                    type="button"
                    aria-label={t("Close")}
                    onClick={() => closeMenu(true)}
                    className="inline-flex size-7 items-center justify-center rounded-md text-[var(--console-muted)] motion-press hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)]"
                  >
                    <X aria-hidden="true" className="size-4" />
                  </button>
                </div>

                <div className="overflow-hidden rounded-xl bg-[linear-gradient(90deg,var(--ember-from),var(--ember-to))] px-3 py-2.5 text-[var(--ember-fg)] shadow-[var(--shadow-raised)]">
                  <div className="flex flex-col gap-1.5">
                    {hubEnabled ? (
                      <NodeSummary
                        onManage={() => {
                          closeMenu(false);
                          onManageNodes?.();
                        }}
                        sessionCount={sessionCount}
                      />
                    ) : (
                      <LocalSummary sessionCount={sessionCount} />
                    )}
                  </div>
                </div>

                {onOpenPricing ? (
                  <div className="mt-2">
                    <PricingTriggerButton
                      pricingAttentionCount={pricingAttentionCount}
                      pricingError={pricingError}
                      onOpenPricing={() => {
                        closeMenu(false);
                        onOpenPricing();
                      }}
                      className="w-full justify-between"
                    />
                  </div>
                ) : null}

                <div className="mt-3 flex flex-col gap-2.5">
                  <div className="flex flex-col gap-1">
                    <span className="text-[11px] font-medium text-[var(--console-muted)]">
                      {t("Theme")}
                    </span>
                    <div
                      role="radiogroup"
                      aria-label={t("Theme")}
                      className="grid grid-cols-3 gap-1 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px]"
                    >
                      {THEME_OPTIONS.map((option) => {
                        const selected = theme === option.value;
                        return (
                          <button
                            key={option.value}
                            type="button"
                            role="radio"
                            aria-checked={selected}
                            onClick={() => {
                              onChangeTheme(option.value);
                              const prefersDark =
                                typeof window !== "undefined" &&
                                typeof window.matchMedia === "function" &&
                                window.matchMedia("(prefers-color-scheme: dark)").matches;
                              const resolvedDark =
                                option.value === "dark" ||
                                (option.value === "system" && prefersDark);
                              playSound(resolvedDark ? "theme.dark" : "theme.light");
                            }}
                            className={cn(
                              "h-7 rounded-md text-xs font-medium motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                              selected
                                ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                                : "text-[var(--console-muted)]",
                            )}
                          >
                            {t(option.label)}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  {onChangeSoundEnabled ? (
                    <div className="flex flex-col gap-1">
                      <span className="text-[11px] font-medium text-[var(--console-muted)]">
                        {t("Sound")}
                      </span>
                      <div
                        role="radiogroup"
                        aria-label={t("Sound")}
                        className="grid grid-cols-2 gap-1 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px]"
                      >
                        {SOUND_OPTIONS.map((option) => {
                          const selected = option.value === (soundEnabled ? "on" : "off");
                          return (
                            <button
                              key={option.value}
                              type="button"
                              role="radio"
                              aria-checked={selected}
                              onClick={() => {
                                const next = option.value === "on";
                                onChangeSoundEnabled(next);
                                if (next) playSound("toggle.on", { force: true });
                              }}
                              className={cn(
                                "h-7 rounded-md text-xs font-medium motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                                selected
                                  ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                                  : "text-[var(--console-muted)]",
                              )}
                            >
                              {t(option.label)}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}

                  {onChangeSingleKeyShortcutsEnabled ? (
                    <div className="flex flex-col gap-1">
                      <span className="text-[11px] font-medium text-[var(--console-muted)]">
                        {t("Single-key shortcuts")}
                      </span>
                      <div
                        role="radiogroup"
                        aria-label={t("Single-key shortcuts")}
                        className="grid grid-cols-2 gap-1 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px]"
                      >
                        {SOUND_OPTIONS.map((option) => {
                          const selected =
                            option.value === (singleKeyShortcutsEnabled ? "on" : "off");
                          return (
                            <button
                              key={option.value}
                              type="button"
                              role="radio"
                              aria-checked={selected}
                              onClick={() => {
                                const next = option.value === "on";
                                onChangeSingleKeyShortcutsEnabled(next);
                                playSound(next ? "toggle.on" : "toggle.off");
                              }}
                              className={cn(
                                "h-7 rounded-md text-xs font-medium motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                                selected
                                  ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                                  : "text-[var(--console-muted)]",
                              )}
                            >
                              {t(option.label)}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}

                  <div className="flex flex-col gap-1">
                    <span className="text-[11px] font-medium text-[var(--console-muted)]">
                      {t("Language")}
                    </span>
                    <div
                      role="radiogroup"
                      aria-label={t("Language")}
                      className="grid grid-cols-2 gap-1"
                    >
                      {LANGUAGE_OPTIONS.map((option) => {
                        const selected = preference === option.value;
                        return (
                          <button
                            key={option.value}
                            type="button"
                            role="radio"
                            aria-checked={selected}
                            onClick={() =>
                              setLanguagePreference(option.value as LanguagePreference)
                            }
                            className={cn(
                              "h-8 rounded-lg border px-2.5 text-left text-xs font-medium motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                              selected
                                ? "border-[var(--brand-line)] bg-[var(--brand-soft)] text-[var(--brand-ink)]"
                                : "border-[var(--console-border)] bg-[var(--console-surface-muted)] text-[var(--console-text-secondary)]",
                            )}
                          >
                            {option.value === "system" ? t(option.label) : option.label}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                </div>
              </div>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
