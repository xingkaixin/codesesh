import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type PointerEvent,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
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

export function OverflowTooltipGroup({ children }: { children: ReactNode }) {
  const [controller] = useState(createTooltipGroupController);
  return <TooltipGroupContext.Provider value={controller}>{children}</TooltipGroupContext.Provider>;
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

export function OverflowTooltip({
  text,
  always = false,
  bindFocusOwner = true,
  openOnPress = false,
  className,
  children,
}: {
  text?: string | null;
  always?: boolean;
  bindFocusOwner?: boolean;
  openOnPress?: boolean;
  className?: string;
  children: ReactNode;
}) {
  const group = useContext(TooltipGroupContext) ?? fallbackGroup;
  const id = useId();
  const anchorRef = useRef<HTMLSpanElement | null>(null);
  const tooltipRef = useRef<HTMLDivElement | null>(null);
  const openTimerRef = useRef<number | null>(null);
  const [open, setOpen] = useState(false);

  if (!text && open) {
    setOpen(false);
  }

  const clearTimer = useCallback(() => {
    if (openTimerRef.current !== null) {
      window.clearTimeout(openTimerRef.current);
      openTimerRef.current = null;
    }
  }, []);

  const hide = useCallback(() => {
    clearTimer();
    setOpen((wasOpen) => {
      if (wasOpen) {
        group.deactivate(id, true);
      }
      return false;
    });
  }, [clearTimer, group, id]);

  const showNow = useCallback(() => {
    clearTimer();
    group.activate(id, hide);
    setOpen(true);
  }, [clearTimer, group, hide, id]);

  const scheduleShow = useCallback(() => {
    if (!text) return;
    const anchor = anchorRef.current;
    if (!anchor) return;
    if (!always && !isElementOverflowing(anchor)) return;

    if (group.isWarm()) {
      showNow();
      return;
    }
    clearTimer();
    openTimerRef.current = window.setTimeout(showNow, INITIAL_DELAY_MS);
  }, [always, clearTimer, group, showNow, text]);

  const handlePointerEnter = useCallback(
    (event: PointerEvent<HTMLSpanElement>) => {
      if (event.pointerType === "touch" || !supportsHover()) return;
      scheduleShow();
    },
    [scheduleShow],
  );

  const handlePointerLeave = useCallback(
    (event: PointerEvent<HTMLSpanElement>) => {
      if (openOnPress && event.pointerType === "touch") return;
      hide();
    },
    [hide, openOnPress],
  );

  const handleClick = useCallback(() => {
    if (!openOnPress || !text) return;
    const anchor = anchorRef.current;
    if (!anchor) return;
    if (!always && !isElementOverflowing(anchor)) return;
    if (open) hide();
    else showNow();
  }, [always, hide, open, openOnPress, showNow, text]);

  useEffect(() => {
    if (!bindFocusOwner) return;
    const anchor = anchorRef.current;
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
  }, [bindFocusOwner, hide, scheduleShow]);

  useEffect(() => {
    if (text) return;
    clearTimer();
    group.deactivate(id, false);
  }, [clearTimer, group, id, text]);

  useEffect(() => {
    if (!open || !text) return;
    const anchor = anchorRef.current;
    if (!anchor) return;
    const target = (bindFocusOwner ? findFocusOwner(anchor) : null) ?? anchor;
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
  }, [bindFocusOwner, id, open, text]);

  useEffect(() => {
    return () => {
      clearTimer();
      group.deactivate(id, false);
    };
  }, [clearTimer, group, id]);

  useLayoutEffect(() => {
    if (!open) return;
    const anchor = anchorRef.current;
    const tip = tooltipRef.current;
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
    const handleOutsidePointerDown = (event: globalThis.PointerEvent) => {
      if (!openOnPress) return;
      const target = event.target as Node | null;
      if (target && anchor.contains(target)) return;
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
  }, [hide, open, openOnPress, text]);

  return (
    <>
      <span
        ref={anchorRef}
        className={cn("inline-flex max-w-full min-w-0 items-center", className)}
        onPointerEnter={handlePointerEnter}
        onPointerLeave={handlePointerLeave}
        onPointerDown={openOnPress ? undefined : hide}
        onClick={openOnPress ? handleClick : undefined}
      >
        {children}
      </span>
      {open && text && typeof document !== "undefined"
        ? createPortal(
            <div
              ref={tooltipRef}
              id={id}
              role="tooltip"
              style={{ position: "fixed", top: 0, left: 0 }}
              className="pointer-events-none z-[70] max-w-[min(360px,calc(100vw-16px))] rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1.5 text-xs leading-snug break-words text-[var(--console-text)] shadow-[var(--shadow-overlay)] [overflow-wrap:anywhere]"
            >
              {text}
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
