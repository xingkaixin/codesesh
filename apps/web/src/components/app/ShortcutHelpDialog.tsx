import { For, Show, createEffect } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";
import { Dialog } from "../ui/dialog";
import {
  BUTTON_GHOST_CLASS,
  DIALOG_BODY_CLASS,
  DIALOG_HEADER_CLASS,
  DIALOG_POPUP_CLASS,
  DIALOG_TITLE_CLASS,
} from "../ui/dialog-styles";
import { Kbd } from "../ui/kbd";
import { ON_OFF_OPTIONS } from "./SidebarFooter";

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

export function ShortcutHelpDialog(props: {
  open: boolean;
  onClose: () => void;
  singleKeyShortcutsEnabled?: boolean;
  onChangeSingleKeyShortcutsEnabled?: (enabled: boolean) => void;
}): JSX.Element {
  let prevOpen = false;
  const singleKeyShortcutsEnabled = () => props.singleKeyShortcutsEnabled ?? true;

  createEffect(
    () => props.open,
    (open) => {
      if (open === prevOpen) return;
      prevOpen = open;
      playSound(open ? "overlay.open" : "overlay.close");
    },
  );

  const handleToggleSingleKey = (next: boolean) => {
    props.onChangeSingleKeyShortcutsEnabled?.(next);
    playSound(next ? "toggle.on" : "toggle.off");
  };

  return (
    <Dialog.Root open={props.open} onOpenChange={(next) => (!next ? props.onClose() : undefined)}>
      <Dialog.Portal>
        <Dialog.Backdrop class="motion-backdrop fixed inset-0 z-50 bg-[var(--scrim)]" />
        <Dialog.Popup class={`${DIALOG_POPUP_CLASS} max-w-[720px]`}>
          <div class={DIALOG_HEADER_CLASS}>
            <Dialog.Title class={DIALOG_TITLE_CLASS}>{t("Keyboard Shortcuts")}</Dialog.Title>
            <Dialog.Close aria-label={t("Close")} class={BUTTON_GHOST_CLASS}>
              <Kbd>Esc</Kbd>
              {t("Close")}
            </Dialog.Close>
          </div>
          <div class={`${DIALOG_BODY_CLASS} pb-6`}>
            <Show when={props.onChangeSingleKeyShortcutsEnabled}>
              <div class="mb-4 flex items-center justify-between gap-3 border-b border-[var(--console-border)] pb-3">
                <span class="text-xs font-medium text-[var(--console-text)]">
                  {t("Single-key shortcuts")}
                </span>
                <div
                  role="radiogroup"
                  aria-label={t("Single-key shortcuts")}
                  class="grid w-28 shrink-0 grid-cols-2 gap-1 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px]"
                >
                  <For each={ON_OFF_OPTIONS}>
                    {(option) => {
                      const selected = () =>
                        option.value === (singleKeyShortcutsEnabled() ? "on" : "off");
                      return (
                        <button
                          type="button"
                          role="radio"
                          aria-checked={selected() ? "true" : "false"}
                          onClick={() => handleToggleSingleKey(option.value === "on")}
                          class={cn(
                            "h-7 rounded-md text-xs font-medium motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                            selected()
                              ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                              : "text-[var(--console-muted)] hover:text-[var(--console-text)]",
                          )}
                        >
                          {t(option.label)}
                        </button>
                      );
                    }}
                  </For>
                </div>
              </div>
            </Show>
            <div class="grid gap-x-8 gap-y-4 md:grid-cols-2">
              <For each={SHORTCUT_GROUPS}>
                {(group) => (
                  <section>
                    <h3 class="mb-1 text-xs font-medium text-[var(--console-muted)]">
                      {t(group.title)}
                    </h3>
                    <For each={group.items}>
                      {(item) => {
                        const disabled = () => item.singleKey && !singleKeyShortcutsEnabled();
                        return (
                          <div
                            data-disabled={disabled() ? "true" : undefined}
                            class={cn(
                              "flex items-center justify-between gap-4 border-b border-[var(--console-border)] py-2.5 text-[13px] text-[var(--console-text-secondary)] last:border-b-0",
                              disabled() && "opacity-50",
                            )}
                          >
                            <span>{t(item.description)}</span>
                            <span class="flex shrink-0 items-center gap-1.5 text-[11px] text-[var(--console-muted)]">
                              <Show when={disabled()}>
                                <span class="rounded bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--console-muted)]">
                                  {t("Off")}
                                </span>
                              </Show>
                              <span
                                class={cn(
                                  "flex shrink-0 items-center gap-1",
                                  disabled() && "line-through",
                                )}
                              >
                                <For each={item.keys}>
                                  {(key, index) => (
                                    <>
                                      <Show when={index() > 0}>{"/"}</Show>
                                      <Kbd>{key}</Kbd>
                                    </>
                                  )}
                                </For>
                              </span>
                            </span>
                          </div>
                        );
                      }}
                    </For>
                  </section>
                )}
              </For>
            </div>
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
