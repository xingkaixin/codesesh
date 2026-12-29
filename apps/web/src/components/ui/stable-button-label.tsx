import { Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import { cn } from "../../lib/utils";
import { LoaderCircle } from "./icons";

/**
 * Stacks two label variants in the same grid cell so toggling between them
 * keeps a constant width across locales without pushing neighboring controls.
 */
export function StableSwapLabel(props: {
  active: boolean;
  activeLabel: string;
  inactiveLabel: string;
  class?: string;
}): JSX.Element {
  return (
    <span class={cn("inline-grid place-items-center", props.class)}>
      <span
        aria-hidden={!props.active ? "true" : undefined}
        class={cn(
          "col-start-1 row-start-1 whitespace-nowrap",
          !props.active && "pointer-events-none invisible select-none",
        )}
      >
        {props.activeLabel}
      </span>
      <span
        aria-hidden={props.active ? "true" : undefined}
        class={cn(
          "col-start-1 row-start-1 whitespace-nowrap",
          props.active && "pointer-events-none invisible select-none",
        )}
      >
        {props.inactiveLabel}
      </span>
    </span>
  );
}

/**
 * Preserves the button's idle label width while busy by hiding the label in
 * place and overlaying a centered spinner, preventing adjacent controls from
 * shifting during async actions.
 */
export function BusyButtonLabel(props: {
  busy: boolean;
  busyLabel: string;
  children: JSX.Element;
  class?: string;
}): JSX.Element {
  return (
    <span class={cn("relative inline-flex items-center justify-center", props.class)}>
      <span
        aria-hidden={props.busy ? "true" : undefined}
        class={cn(
          "inline-flex items-center gap-1.5 whitespace-nowrap",
          props.busy && "invisible select-none",
        )}
      >
        {props.children}
      </span>
      <Show when={props.busy}>
        <span class="absolute inset-0 flex items-center justify-center">
          <LoaderCircle class="size-3.5 animate-spin" aria-hidden="true" />
          <span class="sr-only">{props.busyLabel}</span>
        </span>
      </Show>
    </span>
  );
}
