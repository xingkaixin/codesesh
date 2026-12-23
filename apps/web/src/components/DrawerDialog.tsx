import { useEffect, useRef, useState, type ReactNode } from "react";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import { playSound } from "../lib/sound";
import { Dialog } from "@base-ui/react/dialog";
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

export function DrawerDialog({
  open,
  onOpenChange,
  title,
  variant,
  side = "right",
  footer,
  children,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  variant: keyof typeof VARIANT_STYLES;
  side?: keyof typeof SIDE_STYLES;
  footer?: ReactNode;
  children: ReactNode;
}) {
  useLocale();

  const [bodyScrolled, setBodyScrolled] = useState(false);
  const prevOpenRef = useRef(false);
  const styles = VARIANT_STYLES[variant];

  useEffect(() => {
    if (open === prevOpenRef.current) return;
    prevOpenRef.current = open;
    playSound(open ? "overlay.open" : "overlay.close");
  }, [open]);

  const handleOpenChange = (nextOpen: boolean) => {
    if (!nextOpen) setBodyScrolled(false);
    onOpenChange(nextOpen);
  };

  return (
    <Dialog.Root open={open} onOpenChange={handleOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop className={`motion-backdrop fixed inset-0 ${styles.backdrop}`} />
        <Dialog.Popup
          data-drawer-side={side}
          className={`motion-drawer fixed bottom-0 top-0 flex flex-col overflow-hidden overscroll-contain border-[var(--console-border)] bg-[var(--console-bg)] shadow-[var(--shadow-drawer)] outline-none ${SIDE_STYLES[side]} ${styles.popup}`}
        >
          <div
            data-scrolled={bodyScrolled ? "true" : undefined}
            className={`flex shrink-0 items-center justify-between gap-3 border-b transition-colors duration-150 ${bodyScrolled ? "border-[var(--console-border)]" : "border-transparent"} ${styles.header}`}
          >
            <Dialog.Title className="console-mono text-xs font-semibold uppercase tracking-[0.16em] text-[var(--console-text)]">
              {title}
            </Dialog.Title>
            <Dialog.Close
              aria-label={t("Close {0}", [title.toLowerCase()])}
              className="motion-hover motion-press rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] p-2 text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none"
            >
              <X className="size-4" aria-hidden="true" />
            </Dialog.Close>
          </div>
          <ScrollArea
            className="min-h-0 flex-1"
            viewportClassName={`overflow-y-auto pt-1 ${styles.body}`}
            onScroll={(event) => {
              const next = event.currentTarget.scrollTop > 4;
              setBodyScrolled((current) => (current === next ? current : next));
            }}
          >
            {children}
          </ScrollArea>
          {footer ? (
            <div className="shrink-0 border-t border-[var(--console-border)] bg-[var(--console-surface)] px-4 py-3">
              {footer}
            </div>
          ) : null}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
