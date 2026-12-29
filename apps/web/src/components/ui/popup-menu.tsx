import {
  Show,
  createContext,
  createEffect,
  createSignal,
  omit,
  onCleanup,
  untrack,
  useContext,
  type Accessor,
} from "solid-js";
import { Portal, type JSX } from "@solidjs/web";
import { cn } from "../../lib/utils";
import { useScrollbarDisplayMode } from "./scroll-area";

type OpenFocusTarget = "menu" | "first" | "last";

type TransitionPhase = "closed" | "starting" | "open" | "ending";

const EXIT_FALLBACK_MS = 140;

export type ElementRefLike<T extends HTMLElement = HTMLElement> =
  | { current: T | null }
  | (() => T | null | undefined)
  | T
  | null;

export type ForwardedRef<T> = JSX.Ref<T> | { current: T | null };

function assignRef<T extends Element>(ref: ForwardedRef<T> | undefined, value: T | null): void {
  if (!ref) return;
  if (typeof ref === "function") {
    if (value !== null) ref(value);
    return;
  }
  if (Array.isArray(ref)) {
    for (const item of ref) assignRef(item, value);
    return;
  }
  if (typeof ref === "object" && "current" in ref) {
    ref.current = value;
  }
}

function resolveElementRef<T extends HTMLElement>(ref: ElementRefLike<T> | undefined): T | null {
  if (!ref) return null;
  if (typeof ref === "function") return ref() ?? null;
  if ("current" in ref) return ref.current;
  return ref;
}

function callEventHandler<T, E extends Event>(
  handler: JSX.EventHandlerUnion<T, E> | undefined,
  event: E & { currentTarget: T; target: Element },
): void {
  if (typeof handler === "function") {
    handler(event);
  } else if (Array.isArray(handler)) {
    handler[0](handler[1], event);
  }
}

function hasAnimatedExit(element: HTMLElement | null): boolean {
  if (!element || typeof window === "undefined") return false;
  if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return false;
  const durations = window.getComputedStyle(element).transitionDuration.split(",");
  return durations.some((value) => Number.parseFloat(value) > 0);
}

interface PopupMenuContextValue {
  open: Accessor<boolean>;
  mounted: Accessor<boolean>;
  phase: Accessor<TransitionPhase>;
  finishExit: () => void;
  setOpen: (next: boolean, focusTarget?: OpenFocusTarget) => void;
  getOpenFocusTarget: () => OpenFocusTarget;
  triggerEl: Accessor<HTMLElement | null>;
  setTriggerEl: (el: HTMLElement | null) => void;
  popupEl: Accessor<HTMLDivElement | null>;
  setPopupEl: (el: HTMLDivElement | null) => void;
  setFinalFocus: (target: ElementRefLike<HTMLElement> | undefined) => void;
  closeAndRestoreFocus: () => void;
}

const PopupMenuContext = createContext<PopupMenuContextValue | null>(null);

function usePopupMenuContext(): PopupMenuContextValue {
  const ctx = useContext(PopupMenuContext);
  if (!ctx) throw new Error("PopupMenu components must be rendered inside PopupMenu.Root");
  return ctx;
}

function getFocusableMenuItems(container: HTMLElement | null): HTMLElement[] {
  if (!container) return [];
  return Array.from(
    container.querySelectorAll<HTMLElement>('[role="menuitem"], [role="menuitemradio"]'),
  ).filter((el) => !el.hasAttribute("disabled"));
}

export interface MenuRootProps {
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  modal?: boolean;
  children: JSX.Element;
}

function Root(props: MenuRootProps): JSX.Element {
  const [uncontrolledOpen, setUncontrolledOpen] = createSignal(false);
  const [triggerEl, setTriggerEl] = createSignal<HTMLElement | null>(null, { ownedWrite: true });
  const [popupEl, setPopupElSignal] = createSignal<HTMLDivElement | null>(null, {
    ownedWrite: true,
  });
  let currentPopupEl: HTMLDivElement | null = null;
  const setPopupEl = (el: HTMLDivElement | null) => {
    currentPopupEl = el;
    setPopupElSignal(el);
  };
  let openFocusTarget: OpenFocusTarget = "menu";
  let finalFocusTarget: ElementRefLike<HTMLElement> | undefined;

  const open = () => props.open ?? uncontrolledOpen();
  const initialOpen = untrack(() => props.open ?? false);
  const [phase, setPhase] = createSignal<TransitionPhase>(initialOpen ? "starting" : "closed");
  let wasOpen = initialOpen;

  const finishExit = () => {
    setPhase((current) => (current === "ending" ? "closed" : current));
  };

  createEffect(
    () => open(),
    (isOpen) => {
      if (isOpen === wasOpen) return;
      wasOpen = isOpen;
      if (isOpen) {
        setPhase("starting");
      } else if (hasAnimatedExit(currentPopupEl)) {
        setPhase("ending");
      } else {
        setPhase("closed");
      }
    },
  );

  createEffect(
    () => phase(),
    (currentPhase) => {
      if (currentPhase === "starting") {
        const frame = requestAnimationFrame(() => {
          setPhase((current) => (current === "starting" ? "open" : current));
        });
        return () => cancelAnimationFrame(frame);
      }
      if (currentPhase === "ending") {
        const timer = window.setTimeout(finishExit, EXIT_FALLBACK_MS);
        return () => window.clearTimeout(timer);
      }
    },
  );

  const mounted = () => open() || phase() !== "closed";

  const setOpen = (next: boolean, focusTarget: OpenFocusTarget = "menu") => {
    if (next) openFocusTarget = focusTarget;
    if (props.open === undefined) setUncontrolledOpen(next);
    props.onOpenChange?.(next);
  };

  const closeAndRestoreFocus = () => {
    const target = resolveElementRef(finalFocusTarget) ?? triggerEl();
    setOpen(false);
    if (target) {
      queueMicrotask(() => target.focus());
    }
  };

  const contextValue: PopupMenuContextValue = {
    open,
    mounted,
    phase,
    finishExit,
    setOpen,
    getOpenFocusTarget: () => openFocusTarget,
    triggerEl,
    setTriggerEl,
    popupEl,
    setPopupEl,
    setFinalFocus: (target) => {
      finalFocusTarget = target;
    },
    closeAndRestoreFocus,
  };

  return <PopupMenuContext value={contextValue}>{props.children}</PopupMenuContext>;
}

export interface MenuTriggerProps extends Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, "ref"> {
  ref?: ForwardedRef<HTMLButtonElement>;
}

function Trigger(props: MenuTriggerProps): JSX.Element {
  const ctx = usePopupMenuContext();
  const rest = omit(props, "ref", "onClick", "onKeyDown", "children", "type");
  let localEl: HTMLButtonElement | null = null;

  onCleanup(() => {
    if (ctx.triggerEl() === localEl) ctx.setTriggerEl(null);
    assignRef(props.ref, null);
  });

  return (
    <button
      type={props.type ?? "button"}
      {...rest}
      ref={(node) => {
        localEl = node;
        ctx.setTriggerEl(node);
        assignRef(props.ref, node);
      }}
      aria-haspopup="menu"
      aria-expanded={ctx.open() ? "true" : "false"}
      data-popup-open={ctx.open() ? "" : undefined}
      onClick={(event) => {
        callEventHandler(props.onClick, event);
        if (!event.defaultPrevented) {
          ctx.setOpen(!ctx.open(), event.detail === 0 ? "first" : "menu");
        }
      }}
      onKeyDown={(event) => {
        callEventHandler(props.onKeyDown, event);
        if (event.defaultPrevented) return;
        if (event.key === "ArrowDown") {
          event.preventDefault();
          ctx.setOpen(true, "first");
        } else if (event.key === "ArrowUp") {
          event.preventDefault();
          ctx.setOpen(true, "last");
        }
      }}
    >
      {props.children}
    </button>
  );
}

function MenuPortal(props: { children: JSX.Element }): JSX.Element {
  const ctx = usePopupMenuContext();
  return (
    <Show when={ctx.mounted()}>
      <Portal mount={document.body}>{props.children}</Portal>
    </Show>
  );
}

interface PositionerContextValue {
  side: Accessor<"top" | "bottom">;
  align: Accessor<"start" | "end">;
  sideOffset: Accessor<number>;
  anchor: Accessor<ElementRefLike<HTMLElement> | undefined>;
  class: Accessor<string | undefined>;
}

const PositionerContext = createContext<PositionerContextValue>({
  side: () => "bottom",
  align: () => "start",
  sideOffset: () => 4,
  anchor: () => undefined,
  class: () => undefined,
});

export interface MenuPositionerProps {
  side?: "top" | "bottom";
  align?: "start" | "end";
  sideOffset?: number;
  anchor?: ElementRefLike<HTMLElement>;
  class?: string;
  children: JSX.Element;
}

function Positioner(props: MenuPositionerProps): JSX.Element {
  const value: PositionerContextValue = {
    side: () => props.side ?? "bottom",
    align: () => props.align ?? "start",
    sideOffset: () => props.sideOffset ?? 4,
    anchor: () => props.anchor,
    class: () => props.class,
  };

  return <PositionerContext value={value}>{props.children}</PositionerContext>;
}

export interface MenuPopupProps extends Omit<JSX.HTMLAttributes<HTMLDivElement>, "ref"> {
  ref?: ForwardedRef<HTMLDivElement>;
  finalFocus?: ElementRefLike<HTMLElement>;
}

function Popup(props: MenuPopupProps): JSX.Element {
  const ctx = usePopupMenuContext();
  const positioner = useContext(PositionerContext);
  const rest = omit(
    props,
    "ref",
    "finalFocus",
    "class",
    "onFocus",
    "onKeyDown",
    "onTransitionEnd",
    "children",
  );
  let wrapperEl: HTMLDivElement | undefined;
  let localEl: HTMLDivElement | null = null;
  let vZoneEl: HTMLDivElement | undefined;
  let vTrackEl: HTMLDivElement | undefined;
  let vThumbEl: HTMLDivElement | undefined;
  const scrollDrag = {
    dragging: false,
    startY: 0,
    startScroll: 0,
    thumbLen: 32,
    idleTimer: 0,
  };
  const displayMode = useScrollbarDisplayMode();

  const revealMenuBar = () => {
    if (displayMode() !== "when-scrolling") return;
    vZoneEl?.classList.add("is-active");
    window.clearTimeout(scrollDrag.idleTimer);
    scrollDrag.idleTimer = window.setTimeout(() => {
      if (!scrollDrag.dragging) vZoneEl?.classList.remove("is-active");
    }, 800);
  };

  const syncMenuScrollbar = () => {
    const popup = localEl;
    const vZone = vZoneEl;
    const vTrack = vTrackEl;
    const vThumb = vThumbEl;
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
    scrollDrag.thumbLen = thumbLen;
    vThumb.style.height = `${thumbLen.toFixed(1)}px`;
    vThumb.style.transform = `translate3d(0, ${(progress * travel + 3).toFixed(1)}px, 0)`;
  };

  onCleanup(() => {
    window.clearTimeout(scrollDrag.idleTimer);
    if (ctx.popupEl() === localEl) ctx.setPopupEl(null);
    assignRef(props.ref, null);
  });

  createEffect(
    () => props.finalFocus,
    (target) => {
      ctx.setFinalFocus(target);
    },
  );

  createEffect(
    () => ({
      isOpen: ctx.open(),
      anchor: positioner.anchor(),
      trigger: ctx.triggerEl(),
      side: positioner.side(),
      align: positioner.align(),
      sideOffset: positioner.sideOffset(),
    }),
    ({ isOpen, anchor, trigger, side, align, sideOffset }) => {
      if (!isOpen) return;
      const anchorEl = resolveElementRef(anchor) ?? trigger;
      const wrapper = wrapperEl;
      const popup = localEl;
      if (!anchorEl || !wrapper || !popup) return;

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
        const target = event.target;
        if (target instanceof Node && popup.contains(target)) {
          updateScrollFade();
          revealMenuBar();
          syncMenuScrollbar();
          return;
        }
        ctx.setOpen(false);
      };

      updatePosition();
      window.addEventListener("resize", updatePosition);
      window.addEventListener("scroll", handleOutsideScroll, true);

      return () => {
        window.removeEventListener("resize", updatePosition);
        window.removeEventListener("scroll", handleOutsideScroll, true);
      };
    },
  );

  createEffect(
    () => ctx.open(),
    (isOpen) => {
      if (!isOpen) return;
      const popup = localEl;
      if (!popup) return;
      const items = getFocusableMenuItems(popup);
      const mode = ctx.getOpenFocusTarget();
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
    },
  );

  createEffect(
    () => ({
      isOpen: ctx.open(),
      anchor: positioner.anchor(),
      trigger: ctx.triggerEl(),
    }),
    ({ isOpen, anchor, trigger }) => {
      if (!isOpen) return;

      const handlePointerDown = (event: PointerEvent) => {
        const target = event.target;
        if (!(target instanceof Node)) return;
        if (wrapperEl?.contains(target)) return;
        const anchorEl = resolveElementRef(anchor) ?? trigger;
        if (anchorEl?.contains(target)) return;
        ctx.setOpen(false);
      };

      const handleKeyDown = (event: KeyboardEvent) => {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          ctx.closeAndRestoreFocus();
        }
      };

      document.addEventListener("pointerdown", handlePointerDown, true);
      document.addEventListener("keydown", handleKeyDown, true);
      return () => {
        document.removeEventListener("pointerdown", handlePointerDown, true);
        document.removeEventListener("keydown", handleKeyDown, true);
      };
    },
  );

  const handleMenuKeyDown: JSX.EventHandler<HTMLDivElement, KeyboardEvent> = (event) => {
    callEventHandler(props.onKeyDown, event);
    if (event.defaultPrevented) return;
    const items = getFocusableMenuItems(localEl);
    if (items.length === 0) return;
    const currentIndex =
      document.activeElement instanceof HTMLElement ? items.indexOf(document.activeElement) : -1;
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
      ctx.setOpen(false);
    }
  };

  const handleMenuThumbPointerDown: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const popup = localEl;
    if (!popup) return;
    event.preventDefault();
    event.stopPropagation();
    scrollDrag.dragging = true;
    scrollDrag.startY = event.clientY;
    scrollDrag.startScroll = popup.scrollTop;
    vZoneEl?.classList.add("is-dragging");
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handleMenuThumbPointerMove: JSX.EventHandler<HTMLDivElement, PointerEvent> = (event) => {
    const popup = localEl;
    const vTrack = vTrackEl;
    if (!scrollDrag.dragging || !popup || !vTrack) return;
    const travel = Math.max(1, vTrack.clientHeight - scrollDrag.thumbLen);
    const maxScroll = Math.max(1, popup.scrollHeight - popup.clientHeight);
    const delta = event.clientY - scrollDrag.startY;
    popup.scrollTop = Math.max(
      0,
      Math.min(maxScroll, scrollDrag.startScroll + (delta / travel) * maxScroll),
    );
    syncMenuScrollbar();
  };

  const endMenuThumbDrag = () => {
    if (!scrollDrag.dragging) return;
    scrollDrag.dragging = false;
    vZoneEl?.classList.remove("is-dragging");
    revealMenuBar();
  };

  return (
    <div
      ref={(el) => {
        wrapperEl = el;
      }}
      inert={ctx.phase() === "ending"}
      class={positioner.class()}
      style={{
        position: "fixed",
        top: "0px",
        left: "0px",
        "pointer-events": ctx.phase() === "ending" ? "none" : undefined,
      }}
    >
      <div
        {...rest}
        ref={(node) => {
          localEl = node;
          ctx.setPopupEl(node);
          assignRef(props.ref, node);
        }}
        role="menu"
        tabindex={-1}
        data-starting-style={ctx.phase() === "starting" ? "" : undefined}
        data-ending-style={ctx.phase() === "ending" ? "" : undefined}
        class={props.class}
        onFocus={(event) => callEventHandler(props.onFocus, event)}
        onKeyDown={handleMenuKeyDown}
        onTransitionEnd={(event) => {
          callEventHandler(props.onTransitionEnd, event);
          if (event.target === event.currentTarget && ctx.phase() === "ending") {
            ctx.finishExit();
          }
        }}
      >
        {props.children}
      </div>
      <div
        ref={(el) => {
          vZoneEl = el;
        }}
        aria-hidden="true"
        data-mode={displayMode()}
        data-overflow="false"
        class={cn("cs-sb-vzone is-menu-lane", ctx.phase() !== "open" && "opacity-0")}
        onPointerEnter={revealMenuBar}
        onPointerLeave={revealMenuBar}
      >
        <div
          ref={(el) => {
            vTrackEl = el;
          }}
          class="cs-sb-vtrack"
        />
        <div
          ref={(el) => {
            vThumbEl = el;
          }}
          class="cs-sb-vthumb"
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

export interface MenuItemProps extends JSX.ButtonHTMLAttributes<HTMLButtonElement> {
  closeOnClick?: boolean;
}

function Item(props: MenuItemProps): JSX.Element {
  const ctx = usePopupMenuContext();
  const rest = omit(props, "onClick", "closeOnClick", "class", "children", "type");

  return (
    <button
      type={props.type ?? "button"}
      role="menuitem"
      {...rest}
      class={cn(MENU_ITEM_FOCUS_CLASS, props.class)}
      onClick={(event) => {
        callEventHandler(props.onClick, event);
        if ((props.closeOnClick ?? true) && !event.defaultPrevented) {
          ctx.closeAndRestoreFocus();
        }
      }}
    >
      {props.children}
    </button>
  );
}

interface RadioGroupContextValue {
  value: Accessor<string>;
  onValueChange: (value: string) => void;
}

const RadioGroupContext = createContext<RadioGroupContextValue | null>(null);

function RadioGroup<T extends string>(props: {
  value: T;
  onValueChange: (value: T) => void;
  "aria-label"?: string;
  children: JSX.Element;
}): JSX.Element {
  const contextValue: RadioGroupContextValue = {
    value: () => props.value,
    onValueChange: (next) => (props.onValueChange as (value: string) => void)(next),
  };

  return (
    <RadioGroupContext value={contextValue}>
      <div role="group" aria-label={props["aria-label"]}>
        {props.children}
      </div>
    </RadioGroupContext>
  );
}

function RadioItem<T extends string>(
  props: Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, "value"> & {
    value: T;
    closeOnClick?: boolean;
  },
): JSX.Element {
  const ctx = usePopupMenuContext();
  const group = useContext(RadioGroupContext);
  const rest = omit(props, "value", "closeOnClick", "onClick", "class", "children", "type");
  const checked = () => (group ? group.value() === props.value : false);

  return (
    <button
      type={props.type ?? "button"}
      role="menuitemradio"
      aria-checked={checked() ? "true" : "false"}
      {...rest}
      class={cn(MENU_ITEM_FOCUS_CLASS, props.class)}
      onClick={(event) => {
        callEventHandler(props.onClick, event);
        if (!event.defaultPrevented) {
          group?.onValueChange(props.value);
          if (props.closeOnClick) ctx.closeAndRestoreFocus();
        }
      }}
    >
      {props.children}
    </button>
  );
}

function GroupLabel(props: JSX.HTMLAttributes<HTMLDivElement>): JSX.Element {
  const rest = omit(props, "class", "children");
  return (
    <div {...rest} class={props.class}>
      {props.children}
    </div>
  );
}

export const Menu = {
  Root,
  Trigger,
  Portal: MenuPortal,
  Positioner,
  Popup,
  Item,
  RadioGroup,
  RadioItem,
  GroupLabel,
};
