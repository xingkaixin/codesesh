import { useEffect, type RefObject } from "react";

const FOCUSABLE_SELECTOR =
  'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

function getFocusableElements(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
    (element) =>
      !element.hasAttribute("hidden") &&
      element.getAttribute("aria-hidden") !== "true" &&
      !element.closest("[hidden]"),
  );
}

/**
 * Shared dismiss + focus management for lightweight non-modal portal popovers:
 * moves focus into the dialog on open, keeps Tab cycling while focus is inside,
 * closes on outside pointerdown, outside focusin, or Escape, and returns focus
 * to the trigger on Escape.
 */
export function usePopoverDialog(
  open: boolean,
  triggerRef: RefObject<HTMLButtonElement | null>,
  popupRef: RefObject<HTMLDivElement | null>,
  onClose: (restoreFocus: boolean) => void,
) {
  useEffect(() => {
    if (!open) return;
    popupRef.current?.focus();

    const isInside = (node: Node | null): boolean =>
      Boolean(node && (popupRef.current?.contains(node) || triggerRef.current?.contains(node)));

    const onPointerDown = (event: PointerEvent) => {
      if (isInside(event.target as Node | null)) return;
      onClose(false);
    };
    const onFocusIn = (event: FocusEvent) => {
      if (isInside(event.target as Node | null)) return;
      onClose(false);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose(true);
        return;
      }
      if (event.key !== "Tab" || !popupRef.current) return;
      const active = document.activeElement;
      if (!popupRef.current.contains(active)) return;
      const focusable = getFocusableElements(popupRef.current);
      if (focusable.length === 0) {
        event.preventDefault();
        popupRef.current.focus();
        return;
      }
      const first = focusable[0]!;
      const last = focusable[focusable.length - 1]!;
      if (event.shiftKey) {
        if (active === first || active === popupRef.current) {
          event.preventDefault();
          last.focus();
        }
      } else if (active === last || active === popupRef.current) {
        event.preventDefault();
        first.focus();
      }
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("focusin", onFocusIn);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("focusin", onFocusIn);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [onClose, open, popupRef, triggerRef]);
}
