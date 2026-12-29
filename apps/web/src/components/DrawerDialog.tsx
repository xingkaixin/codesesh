import { Show, createEffect, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";
import { playSound } from "../lib/sound";
import { Dialog } from "./ui/dialog";
import { X } from "./ui/icons";
import { ScrollArea } from "./ui/scroll-area";

const VARIANT_STYLES = {
  desktop: {
    backdrop: "z-[60] bg-[var(--scrim)]",
    popup: "z-[61] w-[min(92vw,430px)]",
    header: "px-4 pt-4 pb-3",
    body: "px-4 pb-4",
  },
  filters: {
    backdrop: "z-50 bg-[var(--scrim)] min-[1280px]:hidden",
    popup: "z-[51] w-[min(90vw,380px)] min-[1280px]:hidden",
    header: "px-3 pt-3 pb-2.5",
    body: "px-3 pb-3",
  },
  mobile: {
    backdrop: "z-50 bg-[var(--scrim)] min-[1025px]:hidden",
    popup: "z-[51] w-[min(90vw,380px)] min-[1025px]:hidden",
    header: "px-3 pt-3 pb-2.5",
    body: "px-3 pb-3",
  },
  panel: {
    backdrop: "z-[60] bg-[var(--scrim)]",
    popup: "z-[61] w-[min(94vw,520px)]",
    header: "px-4 pt-4 pb-3",
    body: "px-4 pb-4",
  },
} as const;

const SIDE_STYLES = {
  left: "left-0 border-r",
  right: "right-0 border-l",
} as const;

export function DrawerDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  variant: keyof typeof VARIANT_STYLES;
  side?: keyof typeof SIDE_STYLES;
  footer?: JSX.Element;
  children: JSX.Element;
}): JSX.Element {
  const [bodyScrolled, setBodyScrolled] = createSignal(false);
  let prevOpen = false;
  const side = () => props.side ?? "right";
  const styles = () => VARIANT_STYLES[props.variant];

  createEffect(
    () => props.open,
    (open) => {
      if (open === prevOpen) return;
      prevOpen = open;
      playSound(open ? "overlay.open" : "overlay.close");
    },
  );

  const handleOpenChange = (nextOpen: boolean) => {
    if (!nextOpen) setBodyScrolled(false);
    props.onOpenChange(nextOpen);
  };

  return (
    <Dialog.Root open={props.open} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop class={`motion-backdrop fixed inset-0 ${styles().backdrop}`} />
        <Dialog.Popup
          data-drawer-side={side()}
          class={`motion-drawer fixed bottom-0 top-0 flex flex-col overflow-hidden overscroll-contain border-[var(--console-border)] bg-[var(--console-bg)] shadow-[var(--shadow-drawer)] outline-none ${SIDE_STYLES[side()]} ${styles().popup}`}
        >
          <div
            data-scrolled={bodyScrolled() ? "true" : undefined}
            class={`flex shrink-0 items-center justify-between gap-3 border-b transition-colors duration-150 ${bodyScrolled() ? "border-[var(--console-border)]" : "border-transparent"} ${styles().header}`}
          >
            <Dialog.Title class="console-mono text-xs font-semibold uppercase tracking-[0.16em] text-[var(--console-text)]">
              {props.title}
            </Dialog.Title>
            <Dialog.Close
              aria-label={t("Close {0}", [props.title.toLowerCase()])}
              class="motion-hover motion-press rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] p-2 text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none"
            >
              <X class="size-4" aria-hidden="true" />
            </Dialog.Close>
          </div>
          <ScrollArea
            class="min-h-0 flex-1"
            viewportClassName={`overflow-y-auto pt-1 ${styles().body}`}
            onScroll={(event) => {
              const next = event.currentTarget.scrollTop > 4;
              setBodyScrolled((current) => (current === next ? current : next));
            }}
          >
            {props.children}
          </ScrollArea>
          <Show when={props.footer}>
            {(footer) => (
              <div class="shrink-0 border-t border-[var(--console-border)] bg-[var(--console-surface)] px-4 py-3">
                {footer()}
              </div>
            )}
          </Show>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
