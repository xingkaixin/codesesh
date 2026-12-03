import type { ReactNode } from "react";
import { cn } from "../../lib/utils";
import { LoaderCircle } from "./icons";

/**
 * Stacks two label variants in the same grid cell so toggling between them
 * keeps a constant width across locales without pushing neighboring controls.
 */
export function StableSwapLabel({
  active,
  activeLabel,
  inactiveLabel,
  className,
}: {
  active: boolean;
  activeLabel: string;
  inactiveLabel: string;
  className?: string;
}) {
  return (
    <span className={cn("inline-grid place-items-center", className)}>
      <span
        aria-hidden={!active || undefined}
        className={cn(
          "col-start-1 row-start-1 whitespace-nowrap",
          !active && "pointer-events-none invisible select-none",
        )}
      >
        {activeLabel}
      </span>
      <span
        aria-hidden={active || undefined}
        className={cn(
          "col-start-1 row-start-1 whitespace-nowrap",
          active && "pointer-events-none invisible select-none",
        )}
      >
        {inactiveLabel}
      </span>
    </span>
  );
}

/**
 * Preserves the button's idle label width while busy by hiding the label in
 * place and overlaying a centered spinner, preventing adjacent controls from
 * shifting during async actions.
 */
export function BusyButtonLabel({
  busy,
  busyLabel,
  children,
  className,
}: {
  busy: boolean;
  busyLabel: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <span className={cn("relative inline-flex items-center justify-center", className)}>
      <span
        aria-hidden={busy || undefined}
        className={cn(
          "inline-flex items-center gap-1.5 whitespace-nowrap",
          busy && "invisible select-none",
        )}
      >
        {children}
      </span>
      {busy ? (
        <span className="absolute inset-0 flex items-center justify-center">
          <LoaderCircle className="size-3.5 animate-spin" aria-hidden="true" />
          <span className="sr-only">{busyLabel}</span>
        </span>
      ) : null}
    </span>
  );
}
