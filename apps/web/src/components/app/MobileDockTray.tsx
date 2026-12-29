import { createEffect } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { Dialog, type DialogRootProps } from "../ui/dialog";
import { X } from "../ui/icons";

export interface MobileDockTrayProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  titleBadge?: JSX.Element;
  headerAction?: JSX.Element;
  finalFocusRef?: { readonly current: HTMLElement | null };
  class?: string;
  children: JSX.Element;
}

export function MobileDockTray(props: MobileDockTrayProps): JSX.Element {
  let restoreFocusOnClose = false;
  let currentFinalFocusRef: { readonly current: HTMLElement | null } | undefined;

  createEffect(
    () => props.finalFocusRef,
    (nextRef) => {
      currentFinalFocusRef = nextRef;
    },
  );

  createEffect(
    () => props.open,
    (isOpen) => {
      if (isOpen) {
        restoreFocusOnClose = false;
      }
    },
  );

  const handleOpenChange: DialogRootProps["onOpenChange"] = (nextOpen, eventDetails) => {
    if (nextOpen) {
      restoreFocusOnClose = false;
    } else {
      restoreFocusOnClose =
        eventDetails.reason === "escape-key" || eventDetails.reason === "close-press";
    }
    props.onOpenChange(nextOpen);
  };

  return (
    <Dialog.Root
      open={props.open}
      onOpenChange={handleOpenChange}
      modal="trap-focus"
      disablePointerDismissal
    >
      <Dialog.Portal>
        <Dialog.Popup
          finalFocus={() => {
            const shouldRestore = restoreFocusOnClose;
            restoreFocusOnClose = false;
            if (!shouldRestore) return false;
            return currentFinalFocusRef?.current ?? true;
          }}
          class={cn(
            "mobile-dock-tray-offset motion-menu fixed z-40 flex max-h-[min(64dvh,480px)] flex-col overflow-hidden rounded-2xl border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-overlay)] outline-none min-[1025px]:hidden",
            props.class,
          )}
        >
          <div class="flex shrink-0 items-center justify-between border-b border-[var(--console-border)] px-3.5 py-2.5">
            <div class="flex min-w-0 items-center gap-2">
              <Dialog.Title class="truncate text-[13px] font-semibold text-[var(--console-text)]">
                {props.title}
              </Dialog.Title>
              {props.titleBadge}
            </div>
            <div class="flex shrink-0 items-center gap-1.5">
              {props.headerAction}
              <Dialog.Close
                aria-label={t("Close")}
                class="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-press hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                <X aria-hidden="true" class="size-4" />
              </Dialog.Close>
            </div>
          </div>
          {props.children}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
