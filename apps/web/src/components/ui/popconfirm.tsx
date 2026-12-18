import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { useLocale } from "../../hooks/useLocale";
import { usePopoverDialog } from "../../hooks/usePopoverDialog";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { BUTTON_OUTLINE_CLASS } from "./dialog-styles";

const OFFSET_PX = 8;
const EDGE_PADDING = 12;

export interface PopconfirmProps {
  title: string;
  description?: string;
  confirmLabel: string;
  disabled?: boolean;
  onConfirm: () => void | Promise<void>;
  triggerClassName?: string;
  triggerAriaLabel?: string;
  triggerTitle?: string;
  children: ReactNode;
}

export function Popconfirm({
  title,
  description,
  confirmLabel,
  disabled = false,
  onConfirm,
  triggerClassName,
  triggerAriaLabel,
  triggerTitle,
  children,
}: PopconfirmProps) {
  useLocale();

  const [open, setOpen] = useState(false);
  const [starting, setStarting] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [portalContainer, setPortalContainer] = useState<HTMLElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const popupRef = useRef<HTMLDivElement | null>(null);
  const popupId = useId();
  const titleId = useId();
  const descriptionId = useId();

  const close = useCallback((restoreFocus = false) => {
    setOpen(false);
    setStarting(false);
    if (restoreFocus) {
      queueMicrotask(() => triggerRef.current?.focus());
    }
  }, []);

  usePopoverDialog(open, triggerRef, popupRef, close);

  // Intercept Escape in capture phase before an enclosing Base UI Dialog can handle it and close the drawer.
  useEffect(() => {
    if (!open) return;
    const onCaptureKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      event.stopImmediatePropagation();
      close(true);
    };
    document.addEventListener("keydown", onCaptureKeyDown, true);
    return () => document.removeEventListener("keydown", onCaptureKeyDown, true);
  }, [close, open]);

  useEffect(() => {
    if (!open || !starting) return;
    const frame = requestAnimationFrame(() => setStarting(false));
    return () => cancelAnimationFrame(frame);
  }, [open, starting]);

  useLayoutEffect(() => {
    if (!open) return;
    const trigger = triggerRef.current;
    const popup = popupRef.current;
    if (!trigger || !popup) return;

    const container = portalContainer;
    const inSubContainer = Boolean(container && container !== document.body);

    const updatePosition = () => {
      const rect = trigger.getBoundingClientRect();
      const measuredRect = popup.getBoundingClientRect();
      // Use offsetWidth/offsetHeight so starting scaleY(0.94) does not under-measure height.
      const popupWidth = popup.offsetWidth || measuredRect.width;
      const popupHeight = popup.offsetHeight || measuredRect.height;
      const bounds = inSubContainer
        ? container!.getBoundingClientRect()
        : { left: 0, top: 0, width: window.innerWidth, height: window.innerHeight };

      const relTop = rect.top - bounds.top;
      const relBottom = rect.bottom - bounds.top;
      const relRight = rect.right - bounds.left;

      const spaceBelow = bounds.height - relBottom - OFFSET_PX - EDGE_PADDING;
      const spaceAbove = relTop - OFFSET_PX - EDGE_PADDING;
      const side: "bottom" | "top" =
        popupHeight > spaceBelow && spaceAbove > spaceBelow ? "top" : "bottom";

      let top = side === "top" ? relTop - popupHeight - OFFSET_PX : relBottom + OFFSET_PX;
      top = Math.max(
        EDGE_PADDING,
        Math.min(top, Math.max(EDGE_PADDING, bounds.height - popupHeight - EDGE_PADDING)),
      );

      let left = relRight - popupWidth;
      left = Math.max(
        EDGE_PADDING,
        Math.min(left, Math.max(EDGE_PADDING, bounds.width - popupWidth - EDGE_PADDING)),
      );

      popup.dataset.side = side;
      popup.style.setProperty("--transform-origin", side === "top" ? "bottom right" : "top right");
      popup.style.top = `${top}px`;
      popup.style.left = `${left}px`;
    };

    const handleScroll = (event: Event) => {
      const target = event.target as Node | null;
      if (target && popup.contains(target)) return;
      close(false);
    };

    updatePosition();
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", handleScroll, true);
    return () => {
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", handleScroll, true);
    };
  }, [close, open, portalContainer]);

  const handleToggle = () => {
    if (disabled || confirming) return;
    setOpen((current) => {
      if (!current && typeof document !== "undefined") {
        // Stay inside an enclosing DrawerDialog so focus traps and outside-click handling treat the popover as internal.
        const enclosingDialog = triggerRef.current?.closest<HTMLElement>("[data-drawer-side]");
        setPortalContainer(enclosingDialog ?? document.body);
        setStarting(true);
      } else {
        setStarting(false);
      }
      return !current;
    });
  };

  const handleConfirm = async () => {
    if (confirming) return;
    setConfirming(true);
    try {
      await onConfirm();
      setOpen(false);
      setStarting(false);
    } finally {
      setConfirming(false);
    }
  };

  const inSubContainer = Boolean(portalContainer && portalContainer !== document.body);

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        disabled={disabled || confirming}
        aria-label={triggerAriaLabel}
        title={triggerTitle}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? popupId : undefined}
        onClick={handleToggle}
        className={triggerClassName}
      >
        {children}
      </button>
      {open && portalContainer
        ? createPortal(
            <div
              ref={popupRef}
              id={popupId}
              role="dialog"
              aria-labelledby={titleId}
              aria-describedby={description ? descriptionId : undefined}
              data-starting-style={starting ? "" : undefined}
              tabIndex={-1}
              style={{ position: inSubContainer ? "absolute" : "fixed", top: 0, left: 0 }}
              className="motion-menu z-[70] w-[min(272px,calc(100vw-24px))] rounded-lg border border-[var(--console-border-strong)] bg-[var(--console-surface)] p-3 text-left text-[var(--console-text)] shadow-[var(--shadow-overlay)] outline-none"
            >
              <p
                id={titleId}
                className="text-xs leading-snug font-semibold text-[var(--console-text)]"
              >
                {title}
              </p>
              {description ? (
                <p
                  id={descriptionId}
                  className="mt-1 text-[11.5px] leading-relaxed text-[var(--console-text-secondary)]"
                >
                  {description}
                </p>
              ) : null}
              <div className="mt-3 flex items-center justify-end gap-1.5">
                <button
                  type="button"
                  disabled={confirming}
                  onClick={() => close(true)}
                  className={cn(BUTTON_OUTLINE_CLASS, "h-7 rounded-[6px] px-2.5 text-[11.5px]")}
                >
                  {t("Cancel")}
                </button>
                <button
                  type="button"
                  disabled={confirming}
                  onClick={() => void handleConfirm()}
                  className="motion-hover inline-flex h-7 items-center justify-center rounded-[6px] border border-transparent bg-[var(--console-error)] px-2.5 text-[11.5px] font-medium text-white hover:opacity-90 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
                >
                  {confirmLabel}
                </button>
              </div>
            </div>,
            portalContainer,
          )
        : null}
    </>
  );
}
