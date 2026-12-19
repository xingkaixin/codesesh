import { Tooltip as BaseTooltip } from "@base-ui/react/tooltip";
import { forwardRef, type ComponentPropsWithoutRef } from "react";
import { cn } from "../../lib/utils";

export const TOOLTIP_DEFAULT_DELAY_MS = 280;
export const TOOLTIP_DEFAULT_WARM_TIMEOUT_MS = 400;
export const TOOLTIP_DEFAULT_OFFSET_PX = 6;
export const TOOLTIP_VIEWPORT_PADDING_PX = 8;

function Provider({
  delay = TOOLTIP_DEFAULT_DELAY_MS,
  timeout = TOOLTIP_DEFAULT_WARM_TIMEOUT_MS,
  closeDelay = 0,
  ...props
}: BaseTooltip.Provider.Props) {
  return (
    <BaseTooltip.Provider delay={delay} timeout={timeout} closeDelay={closeDelay} {...props} />
  );
}

function Root<Payload = unknown>({
  disableHoverablePopup = false,
  ...props
}: BaseTooltip.Root.Props<Payload>) {
  return <BaseTooltip.Root disableHoverablePopup={disableHoverablePopup} {...props} />;
}

const Positioner = forwardRef<
  HTMLDivElement,
  ComponentPropsWithoutRef<typeof BaseTooltip.Positioner>
>(function TooltipPositioner(
  {
    side = "top",
    sideOffset = TOOLTIP_DEFAULT_OFFSET_PX,
    collisionPadding = TOOLTIP_VIEWPORT_PADDING_PX,
    className,
    ...props
  },
  ref,
) {
  return (
    <BaseTooltip.Positioner
      ref={ref}
      side={side}
      sideOffset={sideOffset}
      collisionPadding={collisionPadding}
      className={cn("z-[70]", className)}
      {...props}
    />
  );
});

const Popup = forwardRef<HTMLDivElement, ComponentPropsWithoutRef<typeof BaseTooltip.Popup>>(
  function TooltipPopup({ role = "tooltip", className, ...props }, ref) {
    return (
      <BaseTooltip.Popup
        ref={ref}
        role={role}
        className={cn(
          "max-w-[min(360px,calc(100vw-16px))] rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1.5 text-xs leading-snug break-words text-[var(--console-text)] shadow-[var(--shadow-overlay)] [overflow-wrap:anywhere]",
          className,
        )}
        {...props}
      />
    );
  },
);

export const Tooltip = {
  Provider,
  Root,
  Trigger: BaseTooltip.Trigger,
  Portal: BaseTooltip.Portal,
  Positioner,
  Popup,
  createHandle: BaseTooltip.createHandle,
};

export type TooltipHandle<Payload = unknown> = BaseTooltip.Handle<Payload>;
