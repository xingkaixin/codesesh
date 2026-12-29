import { Show, createEffect, createSignal, createUniqueId } from "solid-js";
import { Portal, type JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { BUTTON_OUTLINE_CLASS } from "./dialog-styles";

const OFFSET_PX = 8;
const EDGE_PADDING = 12;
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

export interface PopconfirmProps {
  title: string;
  description?: string;
  confirmLabel: string;
  disabled?: boolean;
  onConfirm: () => void | Promise<void>;
  triggerClassName?: string;
  triggerAriaLabel?: string;
  triggerTitle?: string;
  children: JSX.Element;
}

export function Popconfirm(props: PopconfirmProps): JSX.Element {
  const [open, setOpen] = createSignal(false);
  const [starting, setStarting] = createSignal(false);
  const [confirming, setConfirming] = createSignal(false);
  const [portalContainer, setPortalContainer] = createSignal<HTMLElement | null>(null);
  let triggerEl: HTMLButtonElement | undefined;
  let popupEl: HTMLDivElement | undefined;
  const id = createUniqueId();
  const popupId = `${id}-popup`;
  const titleId = `${id}-title`;
  const descriptionId = `${id}-desc`;

  const close = (restoreFocus = false) => {
    setOpen(false);
    setStarting(false);
    if (restoreFocus) {
      queueMicrotask(() => triggerEl?.focus());
    }
  };

  createEffect(
    () => open(),
    (isOpen) => {
      if (!isOpen) return;
      popupEl?.focus();

      const isInside = (node: EventTarget | null): boolean =>
        node instanceof Node && Boolean(popupEl?.contains(node) || triggerEl?.contains(node));

      const onPointerDown = (event: PointerEvent) => {
        if (isInside(event.target)) return;
        close(false);
      };
      const onFocusIn = (event: FocusEvent) => {
        if (isInside(event.target)) return;
        close(false);
      };
      // Intercept Escape in capture phase before an enclosing Dialog can handle it and close the drawer.
      const onCaptureKeyDown = (event: KeyboardEvent) => {
        if (event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        event.stopImmediatePropagation();
        close(true);
      };
      const onKeyDown = (event: KeyboardEvent) => {
        if (event.key !== "Tab" || !popupEl) return;
        const active = document.activeElement;
        if (!popupEl.contains(active)) return;
        const focusable = getFocusableElements(popupEl);
        if (focusable.length === 0) {
          event.preventDefault();
          popupEl.focus();
          return;
        }
        const first = focusable[0]!;
        const last = focusable[focusable.length - 1]!;
        if (event.shiftKey) {
          if (active === first || active === popupEl) {
            event.preventDefault();
            last.focus();
          }
        } else if (active === last || active === popupEl) {
          event.preventDefault();
          first.focus();
        }
      };

      document.addEventListener("pointerdown", onPointerDown);
      document.addEventListener("focusin", onFocusIn);
      document.addEventListener("keydown", onCaptureKeyDown, true);
      document.addEventListener("keydown", onKeyDown);
      return () => {
        document.removeEventListener("pointerdown", onPointerDown);
        document.removeEventListener("focusin", onFocusIn);
        document.removeEventListener("keydown", onCaptureKeyDown, true);
        document.removeEventListener("keydown", onKeyDown);
      };
    },
  );

  createEffect(
    () => open() && starting(),
    (isStarting) => {
      if (!isStarting) return;
      const frame = requestAnimationFrame(() => setStarting(false));
      return () => cancelAnimationFrame(frame);
    },
  );

  createEffect(
    () => ({ isOpen: open(), container: portalContainer() }),
    ({ isOpen, container }) => {
      if (!isOpen || !container) return;
      const trigger = triggerEl;
      const popup = popupEl;
      if (!trigger || !popup) return;

      const inSubContainer = container !== document.body;

      const updatePosition = () => {
        const rect = trigger.getBoundingClientRect();
        const measuredRect = popup.getBoundingClientRect();
        // Use offsetWidth/offsetHeight so starting scaleY(0.94) does not under-measure height.
        const popupWidth = popup.offsetWidth || measuredRect.width;
        const popupHeight = popup.offsetHeight || measuredRect.height;
        const bounds = inSubContainer
          ? container.getBoundingClientRect()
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
        popup.style.setProperty(
          "--transform-origin",
          side === "top" ? "bottom right" : "top right",
        );
        popup.style.top = `${top}px`;
        popup.style.left = `${left}px`;
      };

      const handleScroll = (event: Event) => {
        const target = event.target;
        if (target instanceof Node && popup.contains(target)) return;
        close(false);
      };

      updatePosition();
      window.addEventListener("resize", updatePosition);
      window.addEventListener("scroll", handleScroll, true);
      return () => {
        window.removeEventListener("resize", updatePosition);
        window.removeEventListener("scroll", handleScroll, true);
      };
    },
  );

  const handleToggle = () => {
    if (props.disabled || confirming()) return;
    setOpen((current) => {
      if (!current && typeof document !== "undefined") {
        // Stay inside an enclosing DrawerDialog so focus traps and outside-click handling treat the popover as internal.
        const enclosingDialog = triggerEl?.closest<HTMLElement>("[data-drawer-side]");
        setPortalContainer(enclosingDialog ?? document.body);
        setStarting(true);
      } else {
        setStarting(false);
      }
      return !current;
    });
  };

  const handleConfirm = async () => {
    if (confirming()) return;
    setConfirming(true);
    try {
      await props.onConfirm();
      setOpen(false);
      setStarting(false);
    } finally {
      setConfirming(false);
    }
  };

  return (
    <>
      <button
        ref={(el) => {
          triggerEl = el;
        }}
        type="button"
        disabled={Boolean(props.disabled) || confirming()}
        aria-label={props.triggerAriaLabel}
        title={props.triggerTitle}
        aria-haspopup="dialog"
        aria-expanded={open() ? "true" : "false"}
        aria-controls={open() ? popupId : undefined}
        onClick={handleToggle}
        class={props.triggerClassName}
      >
        {props.children}
      </button>
      <Show when={open() ? portalContainer() : null}>
        {(container) => (
          <Portal mount={container()}>
            <div
              ref={(el) => {
                popupEl = el;
              }}
              id={popupId}
              role="dialog"
              aria-labelledby={titleId}
              aria-describedby={props.description ? descriptionId : undefined}
              data-starting-style={starting() ? "" : undefined}
              tabindex={-1}
              style={{
                position: container() !== document.body ? "absolute" : "fixed",
                top: "0px",
                left: "0px",
              }}
              class="motion-menu z-[70] w-[min(272px,calc(100vw-24px))] rounded-lg border border-[var(--console-border-strong)] bg-[var(--console-surface)] p-3 text-left text-[var(--console-text)] shadow-[var(--shadow-overlay)] outline-none"
            >
              <p id={titleId} class="text-xs leading-snug font-semibold text-[var(--console-text)]">
                {props.title}
              </p>
              <Show when={props.description}>
                {(desc) => (
                  <p
                    id={descriptionId}
                    class="mt-1 text-[11.5px] leading-relaxed text-[var(--console-text-secondary)]"
                  >
                    {desc()}
                  </p>
                )}
              </Show>
              <div class="mt-3 flex items-center justify-end gap-1.5">
                <button
                  type="button"
                  disabled={confirming()}
                  onClick={() => close(true)}
                  class={cn(BUTTON_OUTLINE_CLASS, "h-7 rounded-[6px] px-2.5 text-[11.5px]")}
                >
                  {t("Cancel")}
                </button>
                <button
                  type="button"
                  disabled={confirming()}
                  onClick={() => void handleConfirm()}
                  class="motion-hover inline-flex h-7 items-center justify-center rounded-[6px] border border-transparent bg-[var(--console-error)] px-2.5 text-[11.5px] font-medium text-white hover:opacity-90 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
                >
                  {props.confirmLabel}
                </button>
              </div>
            </div>
          </Portal>
        )}
      </Show>
    </>
  );
}
