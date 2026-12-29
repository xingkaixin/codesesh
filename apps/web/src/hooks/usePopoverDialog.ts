import { createEffect, createMemo, untrack, type Accessor } from "solid-js";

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
  open: Accessor<boolean>,
  getTrigger: Accessor<HTMLElement | null | undefined>,
  getPopup: Accessor<HTMLElement | null | undefined>,
  onClose: (restoreFocus: boolean) => void,
): void {
  const isOpen = createMemo(() => open());

  createEffect(
    () => {
      if (!isOpen()) return false;
      // Track reactive ref signals when provided; plain `() => el` getters are
      // also re-read post-render inside the apply phase below.
      getTrigger();
      getPopup();
      return true;
    },
    (active) => {
      if (!active) return;

      const readPopup = () => untrack(getPopup) ?? null;
      const readTrigger = () => untrack(getTrigger) ?? null;

      readPopup()?.focus();

      const isInside = (node: Node | null): boolean =>
        Boolean(node && (readPopup()?.contains(node) || readTrigger()?.contains(node)));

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
        const popup = readPopup();
        if (event.key !== "Tab" || !popup) return;
        const activeElement = document.activeElement;
        if (!popup.contains(activeElement)) return;
        const focusable = getFocusableElements(popup);
        if (focusable.length === 0) {
          event.preventDefault();
          popup.focus();
          return;
        }
        const first = focusable[0]!;
        const last = focusable[focusable.length - 1]!;
        if (event.shiftKey) {
          if (activeElement === first || activeElement === popup) {
            event.preventDefault();
            last.focus();
          }
        } else if (activeElement === last || activeElement === popup) {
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
    },
  );
}
