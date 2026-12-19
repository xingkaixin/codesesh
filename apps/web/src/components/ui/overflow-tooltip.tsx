import {
  isValidElement,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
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

export function OverflowTooltipGroup({ children }: { children: ReactNode }) {
  return (
    <Tooltip.Provider delay={INITIAL_DELAY_MS} timeout={WARM_WINDOW_MS}>
      {children}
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
  const id = useId();
  const anchorRef = useRef<HTMLElement | null>(null);
  const [open, setOpen] = useState(false);

  if (!text && open) {
    setOpen(false);
  }

  const canShow = useCallback(() => {
    if (!text) return false;
    const anchor = anchorRef.current;
    if (!anchor) return false;
    return always || isElementOverflowing(anchor);
  }, [always, text]);

  const handleOpenChange = useCallback(
    (nextOpen: boolean, eventDetails: { reason: string; cancel: () => void }) => {
      if (nextOpen) {
        if (eventDetails.reason === "trigger-hover" && !supportsHover()) {
          eventDetails.cancel();
          return;
        }
        if (!canShow()) {
          eventDetails.cancel();
          return;
        }
      }
      setOpen(nextOpen);
    },
    [canShow],
  );

  const handlePressToggle = useCallback(() => {
    if (!openOnPress || !canShow()) return;
    setOpen((wasOpen) => !wasOpen);
  }, [canShow, openOnPress]);

  // Bridge focus when the focus owner is distinct from the trigger element
  // (e.g. an outer wrapper button or an inner button inside a span trigger).
  useEffect(() => {
    if (!bindFocusOwner) return;
    const anchor = anchorRef.current;
    if (!anchor) return;
    const owner = findFocusOwner(anchor);
    if (!owner || owner === anchor) return;

    const handleOwnerFocus = () => {
      if (matchesFocusVisible(owner) && canShow()) {
        setOpen(true);
      }
    };
    const handleOwnerBlur = () => setOpen(false);

    owner.addEventListener("focus", handleOwnerFocus);
    owner.addEventListener("blur", handleOwnerBlur);
    return () => {
      owner.removeEventListener("focus", handleOwnerFocus);
      owner.removeEventListener("blur", handleOwnerBlur);
    };
  }, [bindFocusOwner, canShow]);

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
        onClick={handlePressToggle}
      />
    ) : (
      <span
        ref={anchorRef as React.RefObject<HTMLSpanElement | null>}
        className={cn("inline-flex max-w-full min-w-0 items-center", className)}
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
            <Tooltip.Popup id={id}>{text}</Tooltip.Popup>
          </Tooltip.Positioner>
        </Tooltip.Portal>
      ) : null}
    </Tooltip.Root>
  );
}
