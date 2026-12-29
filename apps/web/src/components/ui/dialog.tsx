import {
  Show,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  omit,
  onCleanup,
  untrack,
  useContext,
  type Accessor,
} from "solid-js";
import { Portal, type JSX } from "@solidjs/web";

export type DialogOpenChangeReason = "escape-key" | "outside-press" | "close-press" | "none";

export interface DialogOpenChangeEventDetails {
  reason: DialogOpenChangeReason;
}

export interface DialogRootProps {
  open: boolean;
  onOpenChange?: (open: boolean, eventDetails: DialogOpenChangeEventDetails) => void;
  onOpenChangeComplete?: (open: boolean) => void;
  modal?: boolean | "trap-focus";
  disablePointerDismissal?: boolean;
  children: JSX.Element;
}

interface DialogContextValue {
  open: Accessor<boolean>;
  mounted: Accessor<boolean>;
  phase: Accessor<"starting" | "open" | "ending">;
  modal: Accessor<boolean | "trap-focus">;
  disablePointerDismissal: Accessor<boolean>;
  titleId: string;
  descriptionId: string;
  hasTitle: Accessor<boolean>;
  hasDescription: Accessor<boolean>;
  registerTitle: () => () => void;
  registerDescription: () => () => void;
  requestClose: (reason: DialogOpenChangeReason) => void;
  registerPopup: (el: HTMLDivElement | undefined) => void;
  setFinalFocus: (fn: DialogPopupProps["finalFocus"]) => void;
}

const DialogContext = createContext<DialogContextValue>();

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "button:not([disabled])",
  "input:not([disabled]):not([type='hidden'])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "[tabindex]:not([tabindex='-1'])",
].join(", ");

const openDialogStack: symbol[] = [];
let scrollLockCount = 0;
let savedBodyOverflow: string | null = null;

function lockBodyScroll(): () => void {
  if (typeof document === "undefined") return () => {};
  if (scrollLockCount === 0) {
    savedBodyOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
  }
  scrollLockCount += 1;
  let released = false;
  return () => {
    if (released) return;
    released = true;
    scrollLockCount = Math.max(0, scrollLockCount - 1);
    if (scrollLockCount === 0 && typeof document !== "undefined") {
      document.body.style.overflow = savedBodyOverflow ?? "";
      savedBodyOverflow = null;
    }
  };
}

function getFocusableElements(container: HTMLElement): HTMLElement[] {
  const candidates = Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  return candidates.filter((el) => {
    if (el.hasAttribute("disabled") || el.getAttribute("aria-disabled") === "true") return false;
    if (el.closest("[inert], [hidden]")) return false;
    return true;
  });
}

function maxTransitionDurationMs(el: HTMLElement | undefined): number {
  if (!el || typeof window === "undefined" || typeof window.getComputedStyle !== "function") {
    return 0;
  }
  const style = window.getComputedStyle(el);
  const durations = (style.transitionDuration || "").split(",");
  const delays = (style.transitionDelay || "").split(",");
  let maxMs = 0;
  for (let i = 0; i < durations.length; i += 1) {
    const rawDur = durations[i]?.trim() ?? "0s";
    const rawDelay = delays[i % Math.max(1, delays.length)]?.trim() ?? "0s";
    const parseTime = (v: string) =>
      v.endsWith("ms") ? Number.parseFloat(v) : v.endsWith("s") ? Number.parseFloat(v) * 1000 : 0;
    const total = parseTime(rawDur) + parseTime(rawDelay);
    if (Number.isFinite(total) && total > maxMs) maxMs = total;
  }
  return maxMs;
}

function DialogRoot(props: DialogRootProps): JSX.Element {
  const id = createUniqueId();
  const titleId = `${id}-title`;
  const descriptionId = `${id}-desc`;
  const stackToken = Symbol("dialog");

  const isOpenMemo = createMemo(() => props.open);
  let currentOpen = untrack(isOpenMemo);
  const [mounted, setMounted] = createSignal(currentOpen);
  const [phase, setPhase] = createSignal<"starting" | "open" | "ending">(
    currentOpen ? "starting" : "ending",
  );
  const [titleCount, setTitleCount] = createSignal(0, { ownedWrite: true });
  const [descriptionCount, setDescriptionCount] = createSignal(0, { ownedWrite: true });

  let popupEl: HTMLDivElement | undefined;
  let previouslyFocused: HTMLElement | null = null;
  let finalFocusResolver: DialogPopupProps["finalFocus"];
  let wasOpen = false;

  const modal = () => props.modal ?? true;
  const disablePointerDismissal = () => props.disablePointerDismissal ?? false;

  const restoreFocus = () => {
    const previous = previouslyFocused;
    previouslyFocused = null;
    if (typeof document === "undefined") return;
    if (finalFocusResolver) {
      const target =
        typeof finalFocusResolver === "function" ? finalFocusResolver() : finalFocusResolver;
      if (target === false) return;
      if (target instanceof HTMLElement) {
        if (target.isConnected) target.focus();
        return;
      }
    }
    if (previous && previous.isConnected) {
      previous.focus();
    }
  };

  const requestClose = (reason: DialogOpenChangeReason) => {
    props.onOpenChange?.(false, { reason });
  };

  createEffect(isOpenMemo, (isOpen) => {
    currentOpen = isOpen;
    if (isOpen) {
      if (!wasOpen && typeof document !== "undefined") {
        previouslyFocused =
          document.activeElement instanceof HTMLElement ? document.activeElement : null;
      }
      wasOpen = true;
      setMounted(true);
      setPhase("starting");

      const idx = openDialogStack.indexOf(stackToken);
      if (idx >= 0) openDialogStack.splice(idx, 1);
      openDialogStack.push(stackToken);

      const raf1 =
        typeof window !== "undefined" && typeof window.requestAnimationFrame === "function"
          ? window.requestAnimationFrame(() => {
              setPhase("open");
              props.onOpenChangeComplete?.(true);
            })
          : null;
      if (raf1 === null) {
        setPhase("open");
        props.onOpenChangeComplete?.(true);
      }

      const releaseScrollLock = modal() === true ? lockBodyScroll() : () => {};

      const onKeyDown = (event: KeyboardEvent) => {
        if (openDialogStack.at(-1) !== stackToken) return;
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          requestClose("escape-key");
          return;
        }
        if (event.key === "Tab" && modal() !== false && popupEl) {
          const focusables = getFocusableElements(popupEl);
          if (focusables.length === 0) {
            event.preventDefault();
            popupEl.focus();
            return;
          }
          const first = focusables[0]!;
          const last = focusables[focusables.length - 1]!;
          const active = document.activeElement;
          if (event.shiftKey) {
            if (active === first || !popupEl.contains(active)) {
              event.preventDefault();
              last.focus();
            }
          } else if (active === last || !popupEl.contains(active)) {
            event.preventDefault();
            first.focus();
          }
        }
      };

      if (typeof document !== "undefined") {
        document.addEventListener("keydown", onKeyDown, true);
      }

      return () => {
        if (raf1 !== null && typeof window !== "undefined") {
          window.cancelAnimationFrame(raf1);
        }
        releaseScrollLock();
        if (typeof document !== "undefined") {
          document.removeEventListener("keydown", onKeyDown, true);
        }
        const currentIndex = openDialogStack.indexOf(stackToken);
        if (currentIndex >= 0) openDialogStack.splice(currentIndex, 1);
      };
    }

    if (!wasOpen) {
      setMounted(false);
      return;
    }
    wasOpen = false;
    setPhase("ending");

    const finishClose = () => {
      setMounted(false);
      restoreFocus();
      props.onOpenChangeComplete?.(false);
    };

    const durationMs = maxTransitionDurationMs(popupEl);
    if (durationMs <= 0) {
      finishClose();
      return;
    }

    let finished = false;
    const done = () => {
      if (finished) return;
      finished = true;
      finishClose();
    };
    const el = popupEl;
    const onEnd = (event: TransitionEvent) => {
      if (event.target === el) done();
    };
    el?.addEventListener("transitionend", onEnd);
    const timer = window.setTimeout(done, durationMs + 50);
    return () => {
      el?.removeEventListener("transitionend", onEnd);
      window.clearTimeout(timer);
    };
  });

  const ctx: DialogContextValue = {
    open: isOpenMemo,
    mounted,
    phase,
    modal,
    disablePointerDismissal,
    titleId,
    descriptionId,
    hasTitle: () => titleCount() > 0,
    hasDescription: () => descriptionCount() > 0,
    registerTitle: () => {
      setTitleCount((c) => c + 1);
      return () => setTitleCount((c) => Math.max(0, c - 1));
    },
    registerDescription: () => {
      setDescriptionCount((c) => c + 1);
      return () => setDescriptionCount((c) => Math.max(0, c - 1));
    },
    requestClose,
    registerPopup: (el) => {
      popupEl = el;
      if (!el || !currentOpen || typeof document === "undefined") return;
      queueMicrotask(() => {
        if (!el.isConnected || !currentOpen) return;
        if (el.contains(document.activeElement)) return;
        const autoFocused = el.querySelector<HTMLElement>("[autofocus]");
        if (autoFocused) {
          autoFocused.focus();
          return;
        }
        const focusables = getFocusableElements(el);
        (focusables[0] ?? el).focus();
      });
    },
    setFinalFocus: (fn) => {
      finalFocusResolver = fn;
    },
  };

  return <DialogContext value={ctx}>{props.children}</DialogContext>;
}

function DialogPortal(props: { children: JSX.Element; container?: Element | ShadowRoot }) {
  const ctx = useContext(DialogContext);
  return (
    <Show when={ctx.mounted()}>
      <Portal mount={props.container ?? document.body}>{props.children}</Portal>
    </Show>
  );
}

export interface DialogBackdropProps extends JSX.HTMLAttributes<HTMLDivElement> {}

function withEndingPointerEvents(
  style: JSX.HTMLAttributes<HTMLDivElement>["style"],
  ending: boolean,
): JSX.HTMLAttributes<HTMLDivElement>["style"] {
  if (!ending) return style;
  if (typeof style === "string") return `${style};pointer-events:none`;
  return { ...style, "pointer-events": "none" };
}

function DialogBackdrop(props: DialogBackdropProps): JSX.Element {
  const ctx = useContext(DialogContext);
  const rest = omit(props, "onClick", "style");
  return (
    <div
      role="presentation"
      data-starting-style={ctx.phase() === "starting" ? "" : undefined}
      data-ending-style={ctx.phase() === "ending" ? "" : undefined}
      style={withEndingPointerEvents(props.style, ctx.phase() === "ending")}
      onClick={(event) => {
        if (typeof props.onClick === "function") props.onClick(event);
        if (!ctx.disablePointerDismissal() && event.target === event.currentTarget) {
          ctx.requestClose("outside-press");
        }
      }}
      {...rest}
    />
  );
}

export interface DialogPopupProps extends JSX.HTMLAttributes<HTMLDivElement> {
  finalFocus?: HTMLElement | boolean | (() => HTMLElement | boolean | null | undefined);
}

function DialogPopup(props: DialogPopupProps): JSX.Element {
  const ctx = useContext(DialogContext);
  const rest = omit(props, "finalFocus", "ref", "style");

  createEffect(
    () => props.finalFocus,
    (fn) => {
      ctx.setFinalFocus(fn);
    },
  );

  onCleanup(() => {
    ctx.registerPopup(undefined);
  });

  return (
    <div
      ref={(el) => {
        ctx.registerPopup(el);
        if (typeof props.ref === "function") props.ref(el);
      }}
      role="dialog"
      tabindex={-1}
      inert={ctx.phase() === "ending"}
      aria-modal={ctx.modal() === true ? "true" : undefined}
      aria-labelledby={ctx.hasTitle() ? ctx.titleId : undefined}
      aria-describedby={ctx.hasDescription() ? ctx.descriptionId : undefined}
      data-starting-style={ctx.phase() === "starting" ? "" : undefined}
      data-ending-style={ctx.phase() === "ending" ? "" : undefined}
      style={withEndingPointerEvents(props.style, ctx.phase() === "ending")}
      {...rest}
    />
  );
}

function DialogTitle(props: JSX.HTMLAttributes<HTMLHeadingElement>): JSX.Element {
  const ctx = useContext(DialogContext);
  onCleanup(ctx.registerTitle());
  return <h2 id={ctx.titleId} {...props} />;
}

function DialogDescription(props: JSX.HTMLAttributes<HTMLParagraphElement>): JSX.Element {
  const ctx = useContext(DialogContext);
  onCleanup(ctx.registerDescription());
  return <p id={ctx.descriptionId} {...props} />;
}

function DialogClose(props: JSX.ButtonHTMLAttributes<HTMLButtonElement>): JSX.Element {
  const ctx = useContext(DialogContext);
  const rest = omit(props, "onClick", "type");
  return (
    <button
      type={props.type ?? "button"}
      onClick={(event) => {
        if (typeof props.onClick === "function") props.onClick(event);
        if (!event.defaultPrevented && !props.disabled) {
          ctx.requestClose("close-press");
        }
      }}
      {...rest}
    />
  );
}

export const Dialog = {
  Root: DialogRoot,
  Portal: DialogPortal,
  Backdrop: DialogBackdrop,
  Popup: DialogPopup,
  Title: DialogTitle,
  Description: DialogDescription,
  Close: DialogClose,
};
