/**
 * Tri-state checkbox for the reader's two-level tool filter. A real
 * `<input type="checkbox">` carries the semantics (including `.indeterminate`
 * so assistive tech reports `mixed`); the visible box is an inert sibling.
 */
import { Match, Switch, createEffect } from "solid-js";
import type { JSX } from "@solidjs/web";

import { Check, Minus } from "./icons";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";

export type CheckState = "checked" | "unchecked" | "indeterminate";

export function TriStateCheckbox(props: {
  state: CheckState;
  onToggle: () => void;
  size?: 14 | 15;
  label: string;
}): JSX.Element {
  let inputEl: HTMLInputElement | undefined;
  const size = () => props.size ?? 14;
  const indeterminate = () => props.state === "indeterminate";

  createEffect(
    () => props.state,
    (state) => {
      if (!inputEl) return;
      inputEl.checked = state === "checked";
      inputEl.indeterminate = state === "indeterminate";
    },
  );

  return (
    <span
      class="relative inline-flex shrink-0"
      style={{ width: `${size()}px`, height: `${size()}px` }}
    >
      <input
        ref={(el) => {
          inputEl = el;
        }}
        type="checkbox"
        checked={props.state === "checked"}
        aria-checked={indeterminate() ? "mixed" : props.state === "checked" ? "true" : "false"}
        aria-label={props.label}
        onChange={(event) => {
          playSound(props.state === "unchecked" ? "toggle.on" : "toggle.off");
          props.onToggle();
          // Keep native checkbox DOM state aligned with controlled props when checked boolean does not flip.
          event.currentTarget.checked = props.state === "checked";
          event.currentTarget.indeterminate = props.state === "indeterminate";
        }}
        class="peer absolute inset-0 z-10 size-full cursor-pointer opacity-0"
      />
      <span
        aria-hidden="true"
        class={cn(
          "flex size-full items-center justify-center rounded-[4px] border peer-focus-visible:shadow-[0_0_0_2px_var(--console-surface)] peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-[var(--focus-ring)]",
          props.state === "unchecked"
            ? "border-[var(--console-border-strong)] bg-transparent text-transparent"
            : "border-[var(--brand)] bg-[var(--brand)] text-[var(--brand-fg)]",
        )}
      >
        <Switch>
          <Match when={indeterminate()}>
            <Minus class="size-2.5 stroke-[3]" />
          </Match>
          <Match when={props.state === "checked"}>
            <Check class="size-2.5 stroke-[3]" />
          </Match>
        </Switch>
      </span>
    </span>
  );
}
