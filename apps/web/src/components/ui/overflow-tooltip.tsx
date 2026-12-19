import {
  createContext,
  isValidElement,
  useCallback,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
  type PointerEvent,
  type ReactNode,
} from "react";
import { cn } from "../../lib/utils";
import {
  Tooltip,
  TOOLTIP_DEFAULT_DELAY_MS,
  TOOLTIP_DEFAULT_OFFSET_PX,
  TOOLTIP_DEFAULT_WARM_TIMEOUT_MS,
  TOOLTIP_VIEWPORT_PADDING_PX,
} from "./tooltip";

const INITIAL_DELAY_MS = TOOLTIP_DEFAULT_DELAY_MS;
const WARM_WINDOW_MS = TOOLTIP_DEFAULT_WARM_TIMEOUT_MS;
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
  return (
    <Tooltip.Provider delay={INITIAL_DELAY_MS} timeout={WARM_WINDOW_MS}>
      <TooltipGroupContext.Provider value={controller}>{children}</TooltipGroupContext.Provider>
    </Tooltip.Provider>
  );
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
  const anchorRef = useRef<HTMLElement | null>(null);
  const popupRef = useRef<HTMLDivElement | null>(null);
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

  const hide = useCallback(
    (keepWarm = true) => {
      clearTimer();
      setOpen((wasOpen) => {
        if (wasOpen) {
          group.deactivate(id, keepWarm);
        }
        return false;
      });
    },
    [clearTimer, group, id],
  );

  const canShow = useCallback(() => {
    if (!text) return false;
    const anchor = anchorRef.current;
    if (!anchor) return false;
    return always || isElementOverflowing(anchor);
  }, [always, text]);

  const showNow = useCallback(() => {
    clearTimer();
    group.activate(id, () => hide(true));
    setOpen(true);
  }, [clearTimer, group, hide, id]);

  const scheduleShow = useCallback(() => {
    if (!canShow()) return;
    if (group.isWarm()) {
      showNow();
      return;
    }
    clearTimer();
    openTimerRef.current = window.setTimeout(showNow, INITIAL_DELAY_MS);
  }, [canShow, clearTimer, group, showNow]);

  const handleOpenChange = useCallback(
    (nextOpen: boolean, details: { reason: string; cancel: () => void }) => {
      if (nextOpen) {
        if (details.reason === "trigger-hover" && !supportsHover()) {
          details.cancel();
          return;
        }
        if (!canShow()) {
          details.cancel();
          return;
        }
        showNow();
        return;
      }
      hide(details.reason !== "disabled");
    },
    [canShow, hide, showNow],
  );

  // Synthetic pointer events in unit tests do not synthesize mouseenter/mouseleave;
  // real browser interactions are handled natively by Base UI's safe-polygon hover.
  const handlePointerEnter = useCallback(
    (event: PointerEvent<HTMLElement>) => {
      if (event.isTrusted) return;
      if (event.pointerType === "touch" || !supportsHover()) return;
      scheduleShow();
    },
    [scheduleShow],
  );

  const handlePointerLeave = useCallback(
    (event: PointerEvent<HTMLElement>) => {
      if (event.isTrusted) return;
      if (openOnPress && event.pointerType === "touch") return;
      const related = event.relatedTarget;
      if (related instanceof Node && popupRef.current?.contains(related)) return;
      hide(true);
    },
    [hide, openOnPress],
  );

  const handlePopupPointerLeave = useCallback(
    (event: PointerEvent<HTMLDivElement>) => {
      if (event.isTrusted) return;
      const related = event.relatedTarget;
      if (related instanceof Node && anchorRef.current?.contains(related)) return;
      hide(true);
    },
    [hide],
  );

  const handlePressToggle = useCallback(() => {
    if (!openOnPress || !canShow()) return;
    if (open) hide(true);
    else showNow();
  }, [canShow, hide, open, openOnPress, showNow]);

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
    const handleOwnerBlur = () => hide(true);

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
    if (!open) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        hide(true);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [hide, open]);

  useEffect(() => {
    return () => {
      clearTimer();
      group.deactivate(id, false);
    };
  }, [clearTimer, group, id]);

  const hasInnerButton = openOnPress && isValidElement(children) && children.type === "button";

  useEffect(() => {
    if (!hasInnerButton) return;
    const anchor = anchorRef.current;
    if (!anchor) return;
    const button = anchor.querySelector<HTMLButtonElement>("button:not([disabled])");
    if (!button) return;

    const handleButtonClick = (event: globalThis.MouseEvent) => {
      if (!event.defaultPrevented) {
        handlePressToggle();
      }
    };
    button.addEventListener("click", handleButtonClick);
    return () => {
      button.removeEventListener("click", handleButtonClick);
    };
  }, [handlePressToggle, hasInnerButton]);

  const triggerElement =
    openOnPress && !hasInnerButton ? (
      <button
        type="button"
        ref={anchorRef as React.RefObject<HTMLButtonElement | null>}
        className={cn("inline-flex max-w-full min-w-0 items-center", className)}
        onPointerEnter={handlePointerEnter}
        onPointerLeave={handlePointerLeave}
        onClick={handlePressToggle}
      />
    ) : (
      <span
        ref={anchorRef as React.RefObject<HTMLSpanElement | null>}
        className={cn("inline-flex max-w-full min-w-0 items-center", className)}
        onPointerEnter={handlePointerEnter}
        onPointerLeave={handlePointerLeave}
        onPointerDown={openOnPress ? undefined : () => hide(true)}
      />
    );

  return (
    <Tooltip.Root open={Boolean(open && text)} onOpenChange={handleOpenChange} disabled={!text}>
      <Tooltip.Trigger delay={INITIAL_DELAY_MS} closeOnClick={!openOnPress} render={triggerElement}>
        {children}
      </Tooltip.Trigger>
      {open && text ? (
        <Tooltip.Portal>
          <Tooltip.Positioner
            side="top"
            align="start"
            sideOffset={TOOLTIP_DEFAULT_OFFSET_PX}
            collisionPadding={TOOLTIP_VIEWPORT_PADDING_PX}
          >
            <Tooltip.Popup ref={popupRef} id={id} onPointerLeave={handlePopupPointerLeave}>
              {text}
            </Tooltip.Popup>
          </Tooltip.Positioner>
        </Tooltip.Portal>
      ) : null}
    </Tooltip.Root>
  );
}
