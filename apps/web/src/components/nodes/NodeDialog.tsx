import { Show, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { Dialog } from "../ui/dialog";
import { X } from "../ui/icons";
import { ScrollArea } from "../ui/scroll-area";
import {
  BUTTON_GHOST_CLASS,
  BUTTON_OUTLINE_CLASS,
  BUTTON_PRIMARY_CLASS,
  DIALOG_DESCRIPTION_CLASS,
  DIALOG_TITLE_CLASS,
} from "../ui/dialog-styles";

export const nodeButton = BUTTON_OUTLINE_CLASS;
export const nodePrimary = BUTTON_PRIMARY_CLASS;

export function NodeDialog(props: {
  title: string;
  description?: string;
  children: JSX.Element;
  onClose: () => void;
  busy?: boolean;
  wide?: boolean;
  closeRequested?: boolean;
}): JSX.Element {
  const [open, setOpen] = createSignal(true);
  return (
    <Dialog.Root
      open={open() && !props.closeRequested}
      onOpenChange={(value) => {
        if (!props.busy) setOpen(value);
      }}
      onOpenChangeComplete={(value) => {
        if (!value) props.onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop class="motion-backdrop fixed inset-0 z-[70] bg-[var(--scrim)]" />
        <Dialog.Popup
          class={`motion-modal fixed left-1/2 top-1/2 z-[71] flex max-h-[90dvh] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-[16px] border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-overlay)] focus:outline-none ${props.wide ? "w-[min(96vw,960px)]" : "w-[min(94vw,480px)]"}`}
        >
          <ScrollArea
            class="min-h-0 flex-1"
            viewportClassName="max-h-[90dvh] overflow-y-auto px-6 py-5"
          >
            <div class={`flex items-start justify-between gap-4 ${props.wide ? "flex-wrap" : ""}`}>
              <div class={props.wide ? "min-w-0" : "min-w-0 flex-1"}>
                <Dialog.Title class={DIALOG_TITLE_CLASS}>{props.title}</Dialog.Title>
                <Show when={props.description}>
                  {(description) => (
                    <Dialog.Description class={DIALOG_DESCRIPTION_CLASS}>
                      {description()}
                    </Dialog.Description>
                  )}
                </Show>
              </div>
              <div class="ml-auto flex items-center gap-2">
                <Dialog.Close
                  disabled={props.busy}
                  aria-label={t("Close")}
                  class={cn(BUTTON_GHOST_CLASS, "w-8 px-0")}
                >
                  <X aria-hidden="true" class="size-4" />
                </Dialog.Close>
              </div>
            </div>
            {props.children}
          </ScrollArea>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
