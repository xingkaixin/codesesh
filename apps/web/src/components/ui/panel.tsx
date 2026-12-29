/**
 * The redesign card shell. Every overview / timeline / reader card is a `Panel`
 * so the surface, hairline and elevation are declared exactly once.
 */
import { Show, omit } from "solid-js";
import type { JSX } from "@solidjs/web";

import { cn } from "../../lib/utils";

export function Panel(props: JSX.HTMLAttributes<HTMLElement>): JSX.Element {
  const rest = omit(props, "class", "children");

  return (
    <section
      class={cn(
        "console-superellipse rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]",
        props.class,
      )}
      {...rest}
    >
      {props.children}
    </section>
  );
}

export function PanelHeader(props: {
  title: JSX.Element;
  meta?: JSX.Element;
  action?: JSX.Element;
}): JSX.Element {
  return (
    <div class="flex items-center gap-3">
      <h3 class="console-display min-w-0 truncate text-[15px] font-semibold text-[var(--console-text)]">
        {props.title}
      </h3>
      <div class="ml-auto flex shrink-0 items-center gap-3">
        <Show when={props.meta !== undefined}>
          <span class="console-mono text-[10.5px] text-[var(--console-muted)]">{props.meta}</span>
        </Show>
        {props.action}
      </div>
    </div>
  );
}
