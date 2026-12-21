import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";
import { Dialog } from "@base-ui/react/dialog";
import { Fragment, useEffect, useRef } from "react";
import { Kbd } from "../ui/kbd";
import {
  BUTTON_GHOST_CLASS,
  DIALOG_BODY_CLASS,
  DIALOG_HEADER_CLASS,
  DIALOG_POPUP_CLASS,
  DIALOG_TITLE_CLASS,
} from "../ui/dialog-styles";
import { SOUND_OPTIONS } from "./SidebarFooter";

const SHORTCUT_GROUPS = [
  {
    title: "Navigation",
    items: [
      { keys: ["J", "K"], description: "Move through sessions or search results", singleKey: true },
      { keys: ["Enter"], description: "Open the current selection", singleKey: false },
      { keys: ["G", "⇧ G"], description: "Jump to the first or last item", singleKey: true },
    ],
  },
  {
    title: "Search & Help",
    items: [
      { keys: ["⌘ K"], description: "Open global search", singleKey: false },
      { keys: ["/"], description: "Focus the search box", singleKey: true },
      { keys: ["F"], description: "Find in session", singleKey: true },
      {
        keys: ["Esc"],
        description: "Exit search or close the current detail view",
        singleKey: false,
      },
      { keys: ["?"], description: "Open this shortcuts panel", singleKey: true },
    ],
  },
] as const;

export function ShortcutHelpDialog({
  open,
  onClose,
  singleKeyShortcutsEnabled = true,
  onChangeSingleKeyShortcutsEnabled,
}: {
  open: boolean;
  onClose: () => void;
  singleKeyShortcutsEnabled?: boolean;
  onChangeSingleKeyShortcutsEnabled?: (enabled: boolean) => void;
}) {
  useLocale();
  const prevOpenRef = useRef(false);

  useEffect(() => {
    if (open === prevOpenRef.current) return;
    prevOpenRef.current = open;
    playSound(open ? "overlay.open" : "overlay.close");
  }, [open]);

  const handleToggleSingleKey = (next: boolean) => {
    onChangeSingleKeyShortcutsEnabled?.(next);
    playSound(next ? "toggle.on" : "toggle.off");
  };

  return (
    <Dialog.Root open={open} onOpenChange={(next) => (!next ? onClose() : undefined)}>
      <Dialog.Portal>
        <Dialog.Backdrop className="motion-backdrop fixed inset-0 z-50 bg-[var(--scrim)]" />
        <Dialog.Popup className={`${DIALOG_POPUP_CLASS} max-w-[720px]`}>
          <div className={DIALOG_HEADER_CLASS}>
            <Dialog.Title className={DIALOG_TITLE_CLASS}>{t("Keyboard Shortcuts")}</Dialog.Title>
            <Dialog.Close aria-label={t("Close")} className={BUTTON_GHOST_CLASS}>
              <Kbd>Esc</Kbd>
              {t("Close")}
            </Dialog.Close>
          </div>
          <div className={`${DIALOG_BODY_CLASS} pb-6`}>
            {onChangeSingleKeyShortcutsEnabled ? (
              <div className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3.5 py-2.5">
                <div className="min-w-0 flex-1">
                  <div className="text-xs font-medium text-[var(--console-text)]">
                    {t("Single-key shortcuts")}
                  </div>
                  <p className="mt-0.5 text-[11px] text-[var(--console-muted)]">
                    {singleKeyShortcutsEnabled
                      ? t("Turn off single-character shortcuts to avoid accidental triggers.")
                      : t("Single-key shortcuts are off. Modifier and control keys stay active.")}
                  </p>
                </div>
                <div
                  role="radiogroup"
                  aria-label={t("Single-key shortcuts")}
                  className="grid w-28 shrink-0 grid-cols-2 gap-1 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px]"
                >
                  {SOUND_OPTIONS.map((option) => {
                    const selected = option.value === (singleKeyShortcutsEnabled ? "on" : "off");
                    return (
                      <button
                        key={option.value}
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        onClick={() => handleToggleSingleKey(option.value === "on")}
                        className={cn(
                          "h-7 rounded-md text-xs font-medium motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                          selected
                            ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                            : "text-[var(--console-muted)] hover:text-[var(--console-text)]",
                        )}
                      >
                        {t(option.label)}
                      </button>
                    );
                  })}
                </div>
              </div>
            ) : null}
            <div className="grid gap-x-8 gap-y-4 md:grid-cols-2">
              {SHORTCUT_GROUPS.map((group) => (
                <section key={group.title}>
                  <h3 className="mb-1 text-xs font-medium text-[var(--console-muted)]">
                    {t(group.title)}
                  </h3>
                  {group.items.map((item) => {
                    const disabled = item.singleKey && !singleKeyShortcutsEnabled;
                    return (
                      <div
                        key={item.description}
                        data-disabled={disabled ? "true" : undefined}
                        className={cn(
                          "flex items-center justify-between gap-4 border-b border-[var(--console-border)] py-2.5 text-[13px] text-[var(--console-text-secondary)] last:border-b-0",
                          disabled && "opacity-50",
                        )}
                      >
                        <span>{t(item.description)}</span>
                        <span className="flex shrink-0 items-center gap-1.5 text-[11px] text-[var(--console-muted)]">
                          {disabled ? (
                            <span className="rounded bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--console-muted)]">
                              {t("Off")}
                            </span>
                          ) : null}
                          <span
                            className={cn(
                              "flex shrink-0 items-center gap-1",
                              disabled && "line-through",
                            )}
                          >
                            {item.keys.map((key, index) => (
                              <Fragment key={key}>
                                {index > 0 ? "/" : null}
                                <Kbd>{key}</Kbd>
                              </Fragment>
                            ))}
                          </span>
                        </span>
                      </div>
                    );
                  })}
                </section>
              ))}
            </div>
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
