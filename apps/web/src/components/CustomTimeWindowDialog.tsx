import { Show, createEffect, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";
import { playSound } from "../lib/sound";
import { Dialog } from "./ui/dialog";
import { formatIsoDate } from "../lib/scan-format";
import type { TimeWindow } from "../lib/time-window";
import {
  BUTTON_OUTLINE_CLASS,
  BUTTON_PRIMARY_CLASS,
  DIALOG_BODY_CLASS,
  DIALOG_DESCRIPTION_CLASS,
  DIALOG_FOOTER_CLASS,
  DIALOG_HEADER_CLASS,
  DIALOG_POPUP_CLASS,
  DIALOG_TITLE_CLASS,
  FIELD_LABEL_CLASS,
  INPUT_CLASS,
} from "./ui/dialog-styles";

export function CustomTimeWindowDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  window: TimeWindow | null;
  customFrom?: string;
  customTo?: string;
  onSelectCustom: (from: string, to: string) => void;
}): JSX.Element {
  let prevOpen = false;

  createEffect(
    () => props.open,
    (open) => {
      if (open === prevOpen) return;
      prevOpen = open;
      playSound(open ? "overlay.open" : "overlay.close");
    },
  );

  const initialFrom = () =>
    props.customFrom ?? (props.window?.from != null ? formatIsoDate(props.window.from) : "");
  const initialTo = () =>
    props.customTo ?? (props.window?.to != null ? formatIsoDate(props.window.to) : null);

  return (
    <Dialog.Root open={props.open} onOpenChange={(next) => props.onOpenChange(next)}>
      <Show when={props.open}>
        <CustomTimeWindowDialogContent
          initialFrom={initialFrom()}
          initialTo={initialTo()}
          onOpenChange={(next) => props.onOpenChange(next)}
          onSelectCustom={(from, to) => props.onSelectCustom(from, to)}
        />
      </Show>
    </Dialog.Root>
  );
}

function CustomTimeWindowDialogContent(props: {
  initialFrom: string;
  initialTo: string | null;
  onOpenChange: (open: boolean) => void;
  onSelectCustom: (from: string, to: string) => void;
}): JSX.Element {
  const [from, setFrom] = createSignal(props.initialFrom);
  const [to, setTo] = createSignal(props.initialTo ?? formatIsoDate(Date.now()));

  return (
    <Dialog.Portal>
      <Dialog.Backdrop class="motion-backdrop fixed inset-0 z-50 bg-[var(--scrim)]" />
      <Dialog.Popup class={`${DIALOG_POPUP_CLASS} max-w-[440px]`}>
        <div class={DIALOG_HEADER_CLASS}>
          <div>
            <Dialog.Title class={DIALOG_TITLE_CLASS}>{t("Custom time range")}</Dialog.Title>
            <Dialog.Description class={DIALOG_DESCRIPTION_CLASS}>
              {t("Both dates are included.")}
            </Dialog.Description>
          </div>
        </div>
        <div class={DIALOG_BODY_CLASS}>
          <div class="grid grid-cols-2 gap-3">
            <label class={FIELD_LABEL_CLASS}>
              {t("From")}
              <input
                type="date"
                value={from()}
                max={to() || undefined}
                onInput={(event) => setFrom(event.currentTarget.value)}
                onChange={(event) => setFrom(event.currentTarget.value)}
                class={`${INPUT_CLASS} console-mono`}
              />
            </label>
            <label class={FIELD_LABEL_CLASS}>
              {t("To")}
              <input
                type="date"
                value={to()}
                min={from() || undefined}
                onInput={(event) => setTo(event.currentTarget.value)}
                onChange={(event) => setTo(event.currentTarget.value)}
                class={`${INPUT_CLASS} console-mono`}
              />
            </label>
          </div>
        </div>
        <div class={DIALOG_FOOTER_CLASS}>
          <Dialog.Close class={BUTTON_OUTLINE_CLASS}>{t("Cancel")}</Dialog.Close>
          <button
            type="button"
            disabled={!from() || !to() || from() > to()}
            onClick={() => {
              props.onSelectCustom(from(), to());
              props.onOpenChange(false);
            }}
            class={BUTTON_PRIMARY_CLASS}
          >
            {t("Apply range")}
          </button>
        </div>
      </Dialog.Popup>
    </Dialog.Portal>
  );
}
