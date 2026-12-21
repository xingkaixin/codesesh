import { useEffect, useRef, type ReactNode, type RefObject } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { X } from "../ui/icons";

export interface MobileDockTrayProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  titleBadge?: ReactNode;
  headerAction?: ReactNode;
  finalFocusRef?: RefObject<HTMLElement | null>;
  className?: string;
  children: ReactNode;
}

export function MobileDockTray({
  open,
  onOpenChange,
  title,
  titleBadge,
  headerAction,
  finalFocusRef,
  className,
  children,
}: MobileDockTrayProps) {
  useLocale();
  const restoreFocusOnCloseRef = useRef(false);

  useEffect(() => {
    if (open) {
      restoreFocusOnCloseRef.current = false;
    }
  }, [open]);

  const handleOpenChange: Dialog.Root.Props["onOpenChange"] = (nextOpen, eventDetails) => {
    if (nextOpen) {
      restoreFocusOnCloseRef.current = false;
    } else {
      restoreFocusOnCloseRef.current =
        eventDetails.reason === "escape-key" || eventDetails.reason === "close-press";
    }
    onOpenChange(nextOpen);
  };

  return (
    <Dialog.Root
      open={open}
      onOpenChange={handleOpenChange}
      modal="trap-focus"
      disablePointerDismissal
    >
      <Dialog.Portal>
        <Dialog.Popup
          finalFocus={() => {
            const shouldRestore = restoreFocusOnCloseRef.current;
            restoreFocusOnCloseRef.current = false;
            if (!shouldRestore) return false;
            return finalFocusRef?.current ?? true;
          }}
          className={cn(
            "mobile-dock-tray-offset motion-menu fixed z-40 flex max-h-[min(64dvh,480px)] flex-col overflow-hidden rounded-2xl border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-overlay)] outline-none min-[1025px]:hidden",
            className,
          )}
        >
          <div className="flex shrink-0 items-center justify-between border-b border-[var(--console-border)] px-3.5 py-2.5">
            <div className="flex min-w-0 items-center gap-2">
              <Dialog.Title className="truncate text-[13px] font-semibold text-[var(--console-text)]">
                {title}
              </Dialog.Title>
              {titleBadge}
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {headerAction}
              <Dialog.Close
                aria-label={t("Close")}
                className="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-press hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                <X aria-hidden="true" className="size-4" />
              </Dialog.Close>
            </div>
          </div>
          {children}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
