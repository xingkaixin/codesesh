import { Show, createEffect, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";
import { Star } from "./ui/icons";

interface BookmarkButtonProps {
  active: boolean;
  onToggle: () => void;
  class?: string;
}

export function BookmarkButton(props: BookmarkButtonProps): JSX.Element {
  const [popSeq, setPopSeq] = createSignal(0);

  createEffect(
    () => props.active,
    (active, prevActive) => {
      if (prevActive === false && active) {
        setPopSeq((seq) => seq + 1);
      }
    },
  );

  createEffect(
    () => popSeq(),
    (seq) => {
      if (seq === 0) return;
      const timer = window.setTimeout(() => setPopSeq(0), 600);
      return () => window.clearTimeout(timer);
    },
  );

  return (
    <button
      type="button"
      onClick={(event) => {
        event.preventDefault();
        event.stopPropagation();
        props.onToggle();
      }}
      aria-label={props.active ? t("Remove bookmark") : t("Add bookmark")}
      title={props.active ? t("Remove bookmark") : t("Add bookmark")}
      class={`motion-hover motion-press relative inline-flex size-6 shrink-0 items-center justify-center rounded-sm border focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none ${props.class ?? ""} ${
        props.active
          ? "border-[var(--brand-line)] bg-[var(--brand-soft)] text-[var(--brand)]"
          : "border-transparent text-[var(--console-muted)] opacity-70 hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] hover:opacity-100"
      }`}
    >
      <Show when={popSeq() > 0 ? popSeq() : false} keyed>
        <Star
          aria-hidden="true"
          class="nt-pop-ring pointer-events-none absolute size-3 text-[var(--brand)]"
          strokeWidth={1.8}
          fill="none"
        />
      </Show>
      <Show
        when={popSeq() > 0 ? popSeq() : false}
        keyed
        fallback={
          <Star class="size-3" strokeWidth={1.8} fill={props.active ? "currentColor" : "none"} />
        }
      >
        <Star
          class="nt-pop-star size-3"
          strokeWidth={1.8}
          fill={props.active ? "currentColor" : "none"}
        />
      </Show>
    </button>
  );
}
