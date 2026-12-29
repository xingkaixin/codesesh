import {
  Show,
  createContext,
  createEffect,
  createSignal,
  createUniqueId,
  onCleanup,
  useContext,
} from "solid-js";
import { Portal, type JSX } from "@solidjs/web";
import { cn } from "../../lib/utils";

const INITIAL_DELAY_MS = 280;
const WARM_WINDOW_MS = 400;
const VIEWPORT_PADDING = 8;
const OFFSET_PX = 6;
const FOCUSABLE_OWNER_SELECTOR =
  "a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]";

interface TooltipGroupController {
  isWarm: () => boolean;
  activate: (id: string, close: () => void) => void;
  deactivate: (id: string, keepWarm: boolean) => void;
}

function createTooltipGroupController(): TooltipGroupController {
  let activeId: string | null = null;
  let warmUntil = 0;
  let closeActive: (() => void) | null = null;

  return {
    isWarm: () => activeId !== null || Date.now() <= warmUntil,
    activate: (id, close) => {
      if (activeId && activeId !== id) {
        closeActive?.();
      }
      activeId = id;
      closeActive = close;
    },
    deactivate: (id, keepWarm) => {
      if (activeId !== id) return;
      activeId = null;
      closeActive = null;
      if (keepWarm) {
        warmUntil = Date.now() + WARM_WINDOW_MS;
      }
    },
  };
}

const TooltipGroupContext = createContext<TooltipGroupController | null>(null);
const fallbackGroup = createTooltipGroupController();

export function OverflowTooltipGroup(props: { children: JSX.Element }): JSX.Element {
  const controller = createTooltipGroupController();
  return <TooltipGroupContext value={controller}>{props.children}</TooltipGroupContext>;
}

function isElementOverflowing(container: HTMLElement): boolean {
  const check = (el: HTMLElement) =>
    el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1;

  if (check(container)) return true;
  const descendants = container.querySelectorAll<HTMLElement>("*");
  for (const el of descendants) {
    if (el.classList.contains("sr-only")) continue;
    if (check(el)) return true;
  }
  return false;
}

function findFocusOwner(anchor: HTMLElement): HTMLElement | null {
  return (
    anchor.querySelector<HTMLElement>(FOCUSABLE_OWNER_SELECTOR) ??
    anchor.closest<HTMLElement>(FOCUSABLE_OWNER_SELECTOR)
  );
}

function supportsHover(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return true;
  return window.matchMedia("(hover: hover)").matches;
}

function matchesFocusVisible(el: HTMLElement): boolean {
  try {
    return el.matches(":focus-visible");
  } catch {
    return document.activeElement === el;
  }
}

export function OverflowTooltip(props: {
  text?: string | null;
  always?: boolean;
  bindFocusOwner?: boolean;
  openOnPress?: boolean;
  class?: string;
  children: JSX.Element;
}): JSX.Element {
  const group = useContext(TooltipGroupContext) ?? fallbackGroup;
  const id = createUniqueId();
  let anchorEl: HTMLSpanElement | undefined;
  let tooltipEl: HTMLDivElement | undefined;
  let openTimer: number | null = null;
  const [open, setOpen] = createSignal(false);

  const always = () => props.always ?? false;
  const bindFocusOwner = () => props.bindFocusOwner ?? true;
  const openOnPress = () => props.openOnPress ?? false;

  const clearTimer = () => {
    if (openTimer !== null) {
      window.clearTimeout(openTimer);
      openTimer = null;
    }
  };

  const hide = () => {
    clearTimer();
    setOpen((wasOpen) => {
      if (wasOpen) {
        group.deactivate(id, true);
      }
      return false;
    });
  };

  const showNow = () => {
    clearTimer();
    group.activate(id, hide);
    setOpen(true);
  };

  const scheduleShow = () => {
    if (!props.text) return;
    const anchor = anchorEl;
    if (!anchor) return;
    if (!always() && !isElementOverflowing(anchor)) return;

    if (group.isWarm()) {
      showNow();
      return;
    }
    clearTimer();
    openTimer = window.setTimeout(showNow, INITIAL_DELAY_MS);
  };

  const handlePointerEnter = (event: PointerEvent) => {
    if (event.pointerType === "touch" || !supportsHover()) return;
    scheduleShow();
  };

  const handlePointerLeave = (event: PointerEvent) => {
    if (openOnPress() && event.pointerType === "touch") return;
    hide();
  };

  const handleClick = () => {
    if (!openOnPress() || !props.text) return;
    const anchor = anchorEl;
    if (!anchor) return;
    if (!always() && !isElementOverflowing(anchor)) return;
    if (open()) hide();
    else showNow();
  };

  createEffect(
    () => Boolean(props.text),
    (hasText) => {
      if (hasText) return;
      clearTimer();
      setOpen(false);
      group.deactivate(id, false);
    },
  );

  createEffect(
    () => bindFocusOwner(),
    (shouldBind) => {
      if (!shouldBind) return;
      const anchor = anchorEl;
      if (!anchor) return;
      const owner = findFocusOwner(anchor);
      if (!owner) return;

      const handleOwnerFocus = () => {
        if (matchesFocusVisible(owner)) {
          scheduleShow();
        }
      };
      const handleOwnerBlur = () => hide();

      owner.addEventListener("focus", handleOwnerFocus);
      owner.addEventListener("blur", handleOwnerBlur);
      return () => {
        owner.removeEventListener("focus", handleOwnerFocus);
        owner.removeEventListener("blur", handleOwnerBlur);
      };
    },
  );

  createEffect(
    () => ({ isOpen: open(), hasText: Boolean(props.text), bind: bindFocusOwner() }),
    ({ isOpen, hasText, bind }) => {
      if (!isOpen || !hasText) return;
      const anchor = anchorEl;
      if (!anchor) return;
      const target = (bind ? findFocusOwner(anchor) : null) ?? anchor;
      const previous = target.getAttribute("aria-describedby");
      const tokens = previous ? previous.split(/\s+/).filter(Boolean) : [];
      if (!tokens.includes(id)) {
        target.setAttribute("aria-describedby", [...tokens, id].join(" "));
      }
      return () => {
        const current = target.getAttribute("aria-describedby");
        if (!current) return;
        const remaining = current.split(/\s+/).filter((token) => token.length > 0 && token !== id);
        if (remaining.length > 0) {
          target.setAttribute("aria-describedby", remaining.join(" "));
        } else {
          target.removeAttribute("aria-describedby");
        }
      };
    },
  );

  createEffect(
    () => ({ isOpen: open(), text: props.text ?? null, press: openOnPress() }),
    ({ isOpen, text, press }) => {
      if (!isOpen || !text) return;
      const anchor = anchorEl;
      const tip = tooltipEl;
      if (!anchor || !tip) return;

      const position = () => {
        const rect = anchor.getBoundingClientRect();
        const tipRect = tip.getBoundingClientRect();
        const vw = window.innerWidth;
        const vh = window.innerHeight;

        let top = rect.top - tipRect.height - OFFSET_PX;
        if (
          top < VIEWPORT_PADDING &&
          rect.bottom + OFFSET_PX + tipRect.height <= vh - VIEWPORT_PADDING
        ) {
          top = rect.bottom + OFFSET_PX;
        }
        top = Math.max(VIEWPORT_PADDING, Math.min(top, vh - tipRect.height - VIEWPORT_PADDING));

        const left = Math.max(
          VIEWPORT_PADDING,
          Math.min(rect.left, vw - tipRect.width - VIEWPORT_PADDING),
        );
        tip.style.top = `${top}px`;
        tip.style.left = `${left}px`;
      };

      const handleKeyDown = (event: KeyboardEvent) => {
        if (event.key === "Escape") {
          hide();
        }
      };
      const handleOutsidePointerDown = (event: PointerEvent) => {
        if (!press) return;
        const target = event.target;
        if (target instanceof Node && anchor.contains(target)) return;
        hide();
      };

      position();
      window.addEventListener("scroll", hide, true);
      window.addEventListener("resize", position);
      window.addEventListener("keydown", handleKeyDown);
      window.addEventListener("pointerdown", handleOutsidePointerDown, true);
      return () => {
        window.removeEventListener("scroll", hide, true);
        window.removeEventListener("resize", position);
        window.removeEventListener("keydown", handleKeyDown);
        window.removeEventListener("pointerdown", handleOutsidePointerDown, true);
      };
    },
  );

  onCleanup(() => {
    clearTimer();
    group.deactivate(id, false);
  });

  return (
    <>
      <span
        ref={(el) => {
          anchorEl = el;
        }}
        class={cn("inline-flex max-w-full min-w-0 items-center", props.class)}
        onPointerEnter={handlePointerEnter}
        onPointerLeave={handlePointerLeave}
        onPointerDown={() => {
          if (!openOnPress()) hide();
        }}
        onClick={() => {
          if (openOnPress()) handleClick();
        }}
      >
        {props.children}
      </span>
      <Show when={open() ? props.text || null : null}>
        {(tooltipText) => (
          <Portal mount={document.body}>
            <div
              ref={(el) => {
                tooltipEl = el;
              }}
              id={id}
              role="tooltip"
              style={{ position: "fixed", top: "0px", left: "0px" }}
              class="pointer-events-none z-[70] max-w-[min(360px,calc(100vw-16px))] rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1.5 text-xs leading-snug break-words text-[var(--console-text)] shadow-[var(--shadow-overlay)] [overflow-wrap:anywhere]"
            >
              {tooltipText()}
            </div>
          </Portal>
        )}
      </Show>
    </>
  );
}
