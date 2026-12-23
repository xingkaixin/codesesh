import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type FocusEvent as ReactFocusEvent,
  type HTMLAttributes,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
  type Ref,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { cn } from "../../lib/utils";
import { useScrollbarDisplayMode } from "./scroll-area";

type OpenFocusTarget = "menu" | "first" | "last";

type TransitionPhase = "closed" | "starting" | "open" | "ending";

const EXIT_FALLBACK_MS = 140;

function hasAnimatedExit(element: HTMLElement | null): boolean {
  if (!element || typeof window === "undefined") return false;
  if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return false;
  const durations = window.getComputedStyle(element).transitionDuration.split(",");
  return durations.some((value) => Number.parseFloat(value) > 0);
}

interface PopupMenuContextValue {
  open: boolean;
  mounted: boolean;
  phase: TransitionPhase;
  finishExit: () => void;
  setOpen: (next: boolean, focusTarget?: OpenFocusTarget) => void;
  openFocusTargetRef: RefObject<OpenFocusTarget>;
  triggerEl: HTMLElement | null;
  setTriggerEl: (el: HTMLElement | null) => void;
  popupEl: HTMLDivElement | null;
  setPopupEl: (el: HTMLDivElement | null) => void;
  finalFocusRef: RefObject<RefObject<HTMLElement | null> | undefined>;
  closeAndRestoreFocus: () => void;
}

const PopupMenuContext = createContext<PopupMenuContextValue | null>(null);

function usePopupMenuContext(): PopupMenuContextValue {
  const ctx = useContext(PopupMenuContext);
  if (!ctx) throw new Error("PopupMenu components must be rendered inside PopupMenu.Root");
  return ctx;
}

function assignRef<T>(ref: Ref<T> | undefined, value: T | null) {
  if (!ref) return;
  if (typeof ref === "function") ref(value);
  else (ref as { current: T | null }).current = value;
}

function getFocusableMenuItems(container: HTMLElement | null): HTMLElement[] {
  if (!container) return [];
  return Array.from(
    container.querySelectorAll<HTMLElement>('[role="menuitem"], [role="menuitemradio"]'),
  ).filter((el) => !el.hasAttribute("disabled"));
}

function Root({
  open: controlledOpen,
  onOpenChange,
  children,
}: {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  modal?: boolean;
  children: ReactNode;
}) {
  const [uncontrolledOpen, setUncontrolledOpen] = useState(false);
  const [triggerEl, setTriggerEl] = useState<HTMLElement | null>(null);
  const [popupEl, setPopupEl] = useState<HTMLDivElement | null>(null);
  const openFocusTargetRef = useRef<OpenFocusTarget>("menu");
  const finalFocusRef = useRef<RefObject<HTMLElement | null> | undefined>(undefined);
  const open = controlledOpen ?? uncontrolledOpen;
  const [wasOpen, setWasOpen] = useState(open);
  const [phase, setPhase] = useState<TransitionPhase>(open ? "starting" : "closed");

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setPhase("starting");
    } else if (hasAnimatedExit(popupEl)) {
      setPhase("ending");
    } else {
      setPhase("closed");
    }
  }

  const finishExit = useCallback(() => {
    setPhase((current) => (current === "ending" ? "closed" : current));
  }, []);

  useEffect(() => {
    if (phase === "starting") {
      const frame = requestAnimationFrame(() => {
        setPhase((current) => (current === "starting" ? "open" : current));
      });
      return () => cancelAnimationFrame(frame);
    }
    if (phase === "ending") {
      const timer = window.setTimeout(finishExit, EXIT_FALLBACK_MS);
      return () => window.clearTimeout(timer);
    }
    return undefined;
  }, [finishExit, phase]);

  const mounted = open || phase !== "closed";

  const setOpen = useCallback(
    (next: boolean, focusTarget: OpenFocusTarget = "menu") => {
      if (next) openFocusTargetRef.current = focusTarget;
      if (controlledOpen === undefined) setUncontrolledOpen(next);
      onOpenChange?.(next);
    },
    [controlledOpen, onOpenChange],
  );

  const closeAndRestoreFocus = useCallback(() => {
    const target = finalFocusRef.current?.current ?? triggerEl;
    setOpen(false);
    if (target) {
      queueMicrotask(() => target.focus());
    }
  }, [setOpen, triggerEl]);

  return (
    <PopupMenuContext.Provider
      value={{
        open,
        mounted,
        phase,
        finishExit,
        setOpen,
        openFocusTargetRef,
        triggerEl,
        setTriggerEl,
        popupEl,
        setPopupEl,
        finalFocusRef,
        closeAndRestoreFocus,
      }}
    >
      {children}
    </PopupMenuContext.Provider>
  );
}

function Trigger({
  ref,
  onClick,
  onKeyDown,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { ref?: Ref<HTMLButtonElement> }) {
  const { open, setOpen, setTriggerEl } = usePopupMenuContext();

  const handleRef = useCallback(
    (node: HTMLButtonElement | null) => {
      setTriggerEl(node);
      assignRef(ref, node);
    },
    [ref, setTriggerEl],
  );

  const handleClick = (event: ReactMouseEvent<HTMLButtonElement>) => {
    onClick?.(event);
    if (!event.defaultPrevented) {
      setOpen(!open, event.detail === 0 ? "first" : "menu");
    }
  };

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLButtonElement>) => {
    onKeyDown?.(event);
    if (event.defaultPrevented) return;
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setOpen(true, "first");
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setOpen(true, "last");
    }
  };

  return (
    <button
      type="button"
      {...rest}
      ref={handleRef}
      aria-haspopup="menu"
      aria-expanded={open}
      data-popup-open={open ? "" : undefined}
      onClick={handleClick}
      onKeyDown={handleKeyDown}
    >
      {children}
    </button>
  );
}

function Portal({ children }: { children: ReactNode }) {
  const { mounted } = usePopupMenuContext();
  if (!mounted || typeof document === "undefined") return null;
  return createPortal(children, document.body);
}

interface PositionerContextValue {
  side: "top" | "bottom";
  align: "start" | "end";
  sideOffset: number;
  anchor?: RefObject<HTMLElement | null>;
  className?: string;
}

const PositionerContext = createContext<PositionerContextValue>({
  side: "bottom",
  align: "start",
  sideOffset: 4,
});

function Positioner({
  side = "bottom",
  align = "start",
  sideOffset = 4,
  anchor,
  className,
  children,
}: {
  side?: "top" | "bottom";
  align?: "start" | "end";
  sideOffset?: number;
  anchor?: RefObject<HTMLElement | null>;
  className?: string;
  children: ReactNode;
}) {
  return (
    <PositionerContext.Provider value={{ side, align, sideOffset, anchor, className }}>
      {children}
    </PositionerContext.Provider>
  );
}

function Popup({
  finalFocus,
  className,
  onFocus,
  children,
  ...rest
}: HTMLAttributes<HTMLDivElement> & {
  finalFocus?: RefObject<HTMLElement | null>;
}) {
  const {
    open,
    phase,
    finishExit,
    setOpen,
    openFocusTargetRef,
    triggerEl,
    setPopupEl,
    finalFocusRef,
    closeAndRestoreFocus,
  } = usePopupMenuContext();
  const {
    side,
    align,
    sideOffset,
    anchor,
    className: positionerClass,
  } = useContext(PositionerContext);
  const wrapperRef = useRef<HTMLDivElement | null>(null);
  const localRef = useRef<HTMLDivElement | null>(null);
  const vZoneRef = useRef<HTMLDivElement | null>(null);
  const vTrackRef = useRef<HTMLDivElement | null>(null);
  const vThumbRef = useRef<HTMLDivElement | null>(null);
  const scrollDragRef = useRef({
    dragging: false,
    startY: 0,
    startScroll: 0,
    thumbLen: 32,
    idleTimer: 0,
  });
  const setOpenRef = useRef(setOpen);
  const displayMode = useScrollbarDisplayMode();

  const revealMenuBar = useCallback(() => {
    if (displayMode !== "when-scrolling") return;
    vZoneRef.current?.classList.add("is-active");
    window.clearTimeout(scrollDragRef.current.idleTimer);
    scrollDragRef.current.idleTimer = window.setTimeout(() => {
      if (!scrollDragRef.current.dragging) vZoneRef.current?.classList.remove("is-active");
    }, 800);
  }, [displayMode]);

  const syncMenuScrollbar = useCallback(() => {
    const popup = localRef.current;
    const vZone = vZoneRef.current;
    const vTrack = vTrackRef.current;
    const vThumb = vThumbRef.current;
    if (!popup || !vZone || !vTrack || !vThumb) return;
    const maxScroll = Math.max(0, popup.scrollHeight - popup.clientHeight);
    if (maxScroll <= 1 || popup.clientHeight <= 0) {
      vZone.dataset.overflow = "false";
      return;
    }
    vZone.dataset.overflow = "true";
    const trackH = vTrack.clientHeight;
    if (trackH <= 0) return;
    const ratio = Math.min(popup.clientHeight / popup.scrollHeight, 0.4);
    const thumbLen = Math.max(32, Math.min(trackH, trackH * ratio));
    const travel = Math.max(1, trackH - thumbLen);
    const progress = Math.min(1, Math.max(0, popup.scrollTop / maxScroll));
    scrollDragRef.current.thumbLen = thumbLen;
    vThumb.style.height = `${thumbLen.toFixed(1)}px`;
    vThumb.style.transform = `translate3d(0, ${(progress * travel + 3).toFixed(1)}px, 0)`;
  }, []);

  useEffect(() => {
    const drag = scrollDragRef.current;
    return () => window.clearTimeout(drag.idleTimer);
  }, []);

  useLayoutEffect(() => {
    finalFocusRef.current = finalFocus;
    setOpenRef.current = setOpen;
  }, [finalFocus, finalFocusRef, setOpen]);

  const handleRef = useCallback(
    (node: HTMLDivElement | null) => {
      localRef.current = node;
      setPopupEl(node);
    },
    [setPopupEl],
  );

  useLayoutEffect(() => {
    if (!open) return;
    const anchorEl = anchor?.current ?? triggerEl;
    const wrapper = wrapperRef.current;
    const popup = localRef.current;
    if (anchorEl && wrapper && popup) {
      const updateScrollFade = () => {
        const overflow = popup.scrollHeight > popup.clientHeight + 2;
        if (!overflow) {
          popup.style.removeProperty("mask-image");
          popup.style.removeProperty("-webkit-mask-image");
          return;
        }
        const atTop = popup.scrollTop <= 2;
        const atBottom = popup.scrollTop + popup.clientHeight >= popup.scrollHeight - 2;
        const mask =
          atTop && atBottom
            ? ""
            : atTop
              ? "linear-gradient(to bottom, #000 calc(100% - 20px), transparent)"
              : atBottom
                ? "linear-gradient(to bottom, transparent, #000 20px)"
                : "linear-gradient(to bottom, transparent, #000 18px, #000 calc(100% - 18px), transparent)";
        if (mask) {
          popup.style.maskImage = mask;
          popup.style.webkitMaskImage = mask;
        } else {
          popup.style.removeProperty("mask-image");
          popup.style.removeProperty("-webkit-mask-image");
        }
      };

      const updatePosition = () => {
        const rect = anchorEl.getBoundingClientRect();
        const previousScrollTop = popup.scrollTop;
        popup.style.removeProperty("max-height");
        popup.style.removeProperty("padding-right");
        const measuredRect = popup.getBoundingClientRect();
        // Use offsetWidth/offsetHeight so starting scaleY(0.94) does not under-measure height.
        const popupWidth = popup.offsetWidth || measuredRect.width;
        const popupHeight = popup.offsetHeight || measuredRect.height;
        const vw = window.innerWidth;
        const vh = window.innerHeight;
        const padding = Math.min(16, Math.max(8, Math.floor(Math.min(vw, vh) * 0.04)));

        const spaceBelow = Math.max(0, vh - rect.bottom - sideOffset - padding);
        const spaceAbove = Math.max(0, rect.top - sideOffset - padding);

        let resolvedSide: "top" | "bottom" = side;
        if (side === "top" && popupHeight > spaceAbove && spaceBelow > spaceAbove) {
          resolvedSide = "bottom";
        } else if (side === "bottom" && popupHeight > spaceBelow && spaceAbove > spaceBelow) {
          resolvedSide = "top";
        }

        const availableHeight = Math.max(96, resolvedSide === "top" ? spaceAbove : spaceBelow);
        const constrainedHeight = Math.min(popupHeight, availableHeight);
        if (popupHeight > availableHeight + 1) {
          popup.style.maxHeight = `${Math.floor(availableHeight)}px`;
          popup.style.overflowY = "auto";
          popup.style.paddingRight = "10px";
          popup.classList.add("cs-scroll-viewport");
          if (previousScrollTop > 0) popup.scrollTop = previousScrollTop;
        } else {
          popup.style.removeProperty("overflow-y");
          popup.style.removeProperty("padding-right");
          popup.classList.remove("cs-scroll-viewport");
        }

        let top =
          resolvedSide === "top"
            ? rect.top - constrainedHeight - sideOffset
            : rect.bottom + sideOffset;
        top = Math.max(padding, Math.min(top, Math.max(padding, vh - constrainedHeight - padding)));

        let left = align === "end" ? rect.right - popupWidth : rect.left;
        left = Math.max(padding, Math.min(left, Math.max(padding, vw - popupWidth - padding)));

        const originY = resolvedSide === "top" ? "bottom" : "top";
        const originX = align === "end" ? "right" : "left";
        popup.dataset.side = resolvedSide;
        popup.style.setProperty("--transform-origin", `${originY} ${originX}`);

        wrapper.style.top = `${top}px`;
        wrapper.style.left = `${left}px`;
        updateScrollFade();
        syncMenuScrollbar();
      };

      const handleOutsideScroll = (event: Event) => {
        const target = event.target as Node | null;
        if (target && popup.contains(target)) {
          updateScrollFade();
          revealMenuBar();
          syncMenuScrollbar();
          return;
        }
        setOpenRef.current(false);
      };

      updatePosition();
      window.addEventListener("resize", updatePosition);
      window.addEventListener("scroll", handleOutsideScroll, true);

      return () => {
        window.removeEventListener("resize", updatePosition);
        window.removeEventListener("scroll", handleOutsideScroll, true);
      };
    }
    return undefined;
  }, [open, anchor, triggerEl, side, align, sideOffset, revealMenuBar, syncMenuScrollbar]);

  useLayoutEffect(() => {
    if (!open) return;
    const popup = localRef.current;
    if (!popup) return;
    const items = getFocusableMenuItems(popup);
    const mode = openFocusTargetRef.current;
    if (mode === "first" && items.length > 0) {
      const first = items[0]!;
      first.focus({ preventScroll: true });
      first.scrollIntoView?.({ block: "nearest" });
    } else if (mode === "last" && items.length > 0) {
      const last = items[items.length - 1]!;
      last.focus({ preventScroll: true });
      last.scrollIntoView?.({ block: "nearest" });
    } else {
      popup.focus({ preventScroll: true });
    }
  }, [open, openFocusTargetRef]);

  useEffect(() => {
    if (!open) return;

    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (wrapperRef.current?.contains(target)) return;
      const anchorEl = anchor?.current ?? triggerEl;
      if (anchorEl?.contains(target)) return;
      setOpen(false);
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closeAndRestoreFocus();
      }
    };

    document.addEventListener("pointerdown", handlePointerDown, true);
    document.addEventListener("keydown", handleKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown, true);
      document.removeEventListener("keydown", handleKeyDown, true);
    };
  }, [open, anchor, triggerEl, setOpen, closeAndRestoreFocus]);

  const handleKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const items = getFocusableMenuItems(localRef.current);
    if (items.length === 0) return;
    const currentIndex = items.indexOf(document.activeElement as HTMLElement);
    if (event.key === "ArrowDown") {
      event.preventDefault();
      items[currentIndex < 0 ? 0 : (currentIndex + 1) % items.length]?.focus();
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      items[
        currentIndex < 0 ? items.length - 1 : (currentIndex - 1 + items.length) % items.length
      ]?.focus();
    } else if (event.key === "Home") {
      event.preventDefault();
      items[0]?.focus();
    } else if (event.key === "End") {
      event.preventDefault();
      items[items.length - 1]?.focus();
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  };

  const handleFocus = (event: ReactFocusEvent<HTMLDivElement>) => {
    onFocus?.(event);
  };

  const handleMenuThumbPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const popup = localRef.current;
    if (!popup) return;
    event.preventDefault();
    event.stopPropagation();
    scrollDragRef.current.dragging = true;
    scrollDragRef.current.startY = event.clientY;
    scrollDragRef.current.startScroll = popup.scrollTop;
    vZoneRef.current?.classList.add("is-dragging");
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handleMenuThumbPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const popup = localRef.current;
    const vTrack = vTrackRef.current;
    if (!scrollDragRef.current.dragging || !popup || !vTrack) return;
    const travel = Math.max(1, vTrack.clientHeight - scrollDragRef.current.thumbLen);
    const maxScroll = Math.max(1, popup.scrollHeight - popup.clientHeight);
    const delta = event.clientY - scrollDragRef.current.startY;
    popup.scrollTop = Math.max(
      0,
      Math.min(maxScroll, scrollDragRef.current.startScroll + (delta / travel) * maxScroll),
    );
    syncMenuScrollbar();
  };

  const endMenuThumbDrag = () => {
    if (!scrollDragRef.current.dragging) return;
    scrollDragRef.current.dragging = false;
    vZoneRef.current?.classList.remove("is-dragging");
    revealMenuBar();
  };

  return (
    <div
      ref={wrapperRef}
      inert={phase === "ending"}
      className={positionerClass}
      style={{
        position: "fixed",
        top: 0,
        left: 0,
        pointerEvents: phase === "ending" ? "none" : undefined,
      }}
    >
      <div
        {...rest}
        ref={handleRef}
        role="menu"
        tabIndex={-1}
        data-starting-style={phase === "starting" ? "" : undefined}
        data-ending-style={phase === "ending" ? "" : undefined}
        className={className}
        onFocus={handleFocus}
        onKeyDown={handleKeyDown}
        onTransitionEnd={(event) => {
          if (event.target === event.currentTarget && phase === "ending") {
            finishExit();
          }
        }}
      >
        {children}
      </div>
      <div
        ref={vZoneRef}
        aria-hidden="true"
        data-mode={displayMode}
        data-overflow="false"
        className={cn("cs-sb-vzone is-menu-lane", phase !== "open" && "opacity-0")}
        onPointerEnter={revealMenuBar}
        onPointerLeave={revealMenuBar}
      >
        <div ref={vTrackRef} className="cs-sb-vtrack" />
        <div
          ref={vThumbRef}
          className="cs-sb-vthumb"
          onPointerDown={handleMenuThumbPointerDown}
          onPointerMove={handleMenuThumbPointerMove}
          onPointerUp={endMenuThumbDrag}
          onPointerCancel={endMenuThumbDrag}
        />
      </div>
    </div>
  );
}

const MENU_ITEM_FOCUS_CLASS = "focus-ring-inset";

function Item({
  onClick,
  closeOnClick = true,
  className,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { closeOnClick?: boolean }) {
  const { closeAndRestoreFocus } = usePopupMenuContext();

  const handleClick = (event: ReactMouseEvent<HTMLButtonElement>) => {
    onClick?.(event);
    if (closeOnClick && !event.defaultPrevented) {
      closeAndRestoreFocus();
    }
  };

  return (
    <button
      type="button"
      role="menuitem"
      {...rest}
      className={cn(MENU_ITEM_FOCUS_CLASS, className)}
      onClick={handleClick}
    >
      {children}
    </button>
  );
}

interface RadioGroupContextValue<T extends string = string> {
  value: T;
  onValueChange: (value: T) => void;
}

const RadioGroupContext = createContext<RadioGroupContextValue | null>(null);

function RadioGroup<T extends string>({
  value,
  onValueChange,
  "aria-label": ariaLabel,
  children,
}: {
  value: T;
  onValueChange: (value: T) => void;
  "aria-label"?: string;
  children: ReactNode;
}) {
  return (
    <RadioGroupContext.Provider
      value={{
        value,
        onValueChange: onValueChange as (value: string) => void,
      }}
    >
      <div role="group" aria-label={ariaLabel}>
        {children}
      </div>
    </RadioGroupContext.Provider>
  );
}

function RadioItem<T extends string>({
  value,
  closeOnClick = false,
  onClick,
  className,
  children,
  ...rest
}: Omit<ButtonHTMLAttributes<HTMLButtonElement>, "value"> & {
  value: T;
  closeOnClick?: boolean;
}) {
  const { closeAndRestoreFocus } = usePopupMenuContext();
  const group = useContext(RadioGroupContext);
  const checked = group ? group.value === value : false;

  const handleClick = (event: ReactMouseEvent<HTMLButtonElement>) => {
    onClick?.(event);
    if (!event.defaultPrevented) {
      group?.onValueChange(value);
      if (closeOnClick) closeAndRestoreFocus();
    }
  };

  return (
    <button
      type="button"
      role="menuitemradio"
      aria-checked={checked}
      {...rest}
      className={cn(MENU_ITEM_FOCUS_CLASS, className)}
      onClick={handleClick}
    >
      {children}
    </button>
  );
}

function GroupLabel({ className, children, ...rest }: HTMLAttributes<HTMLDivElement>) {
  return (
    <div {...rest} className={className}>
      {children}
    </div>
  );
}

export const Menu = {
  Root,
  Trigger,
  Portal,
  Positioner,
  Popup,
  Item,
  RadioGroup,
  RadioItem,
  GroupLabel,
};
