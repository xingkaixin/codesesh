import { Show, onSettled } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { SlideNumber } from "../ui/animated-number";
import { ChevronDown, ChevronUp, LoaderCircle, Search, X } from "../ui/icons";

const NAV_BUTTON_CLASS =
  "motion-hover focus-ring inline-flex size-6 items-center justify-center rounded text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] disabled:pointer-events-none disabled:opacity-40";

type InputRef = JSX.Ref<HTMLInputElement> | { current: HTMLInputElement | null };

interface SessionFindBarProps {
  query: string;
  inputRef: InputRef;
  activeIndex: number;
  matchCount: number;
  searching: boolean;
  failed: boolean;
  onRetry: () => void;
  onChangeQuery: (query: string) => void;
  onPrev: () => void;
  onNext: () => void;
  onClose: () => void;
}

function assignInputRef(ref: InputRef | undefined, el: HTMLInputElement | null): void {
  if (!ref) return;
  if (typeof ref === "function") {
    if (el !== null) ref(el);
    return;
  }
  if (Array.isArray(ref)) {
    for (const item of ref) assignInputRef(item, el);
    return;
  }
  if (typeof ref === "object" && "current" in ref) {
    ref.current = el;
  }
}

export function SessionFindBar(props: SessionFindBarProps): JSX.Element {
  let inputEl: HTMLInputElement | undefined;

  onSettled(() => {
    return () => {
      const ref = props.inputRef;
      if (ref && typeof ref === "object" && !Array.isArray(ref) && "current" in ref) {
        if (ref.current === inputEl) ref.current = null;
      }
      inputEl = undefined;
    };
  });

  const hasQuery = () => props.query.trim().length > 0;
  const counterText = () =>
    props.matchCount > 0 ? `${props.activeIndex + 1} / ${props.matchCount}` : "0 / 0";

  return (
    <div
      role="search"
      aria-label={t("Find in session")}
      class="focus-ring-within flex min-w-0 flex-wrap items-center gap-1.5 rounded-lg border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-2.5 py-1.5 shadow-[var(--shadow-raised)]"
    >
      <Search aria-hidden="true" class="size-3.5 shrink-0 text-[var(--console-muted)]" />
      <input
        ref={(el) => {
          inputEl = el;
          assignInputRef(props.inputRef, el);
        }}
        type="search"
        enterkeyhint="search"
        value={props.query}
        onInput={(event) => props.onChangeQuery(event.currentTarget.value)}
        onKeyDown={(event) => {
          if (event.isComposing) return;
          if (event.key === "Enter") {
            event.preventDefault();
            if (event.shiftKey) props.onPrev();
            else props.onNext();
          } else if (event.key === "Escape") {
            event.preventDefault();
            props.onClose();
          }
        }}
        placeholder={t("Find in session…")}
        aria-label={t("Find in session")}
        class="focus-ring-input min-w-[140px] flex-1 bg-transparent text-xs text-[var(--console-text)] placeholder:text-[var(--console-muted)]"
      />
      <Show when={hasQuery()}>
        <span class="console-mono inline-flex items-center gap-1.5 px-1 text-[11px] tabular-nums text-[var(--console-muted)]">
          <Show when={props.searching}>
            <LoaderCircle aria-hidden="true" class="size-3 animate-spin" />
          </Show>
          <Show
            when={props.failed}
            fallback={
              <>
                <span aria-live="polite" class="sr-only">
                  {counterText()}
                </span>
                <span aria-hidden="true" class="inline-flex items-center gap-1">
                  <Show when={props.matchCount > 0} fallback={counterText()}>
                    <SlideNumber value={props.activeIndex + 1} class="text-[var(--console-text)]" />
                    <span>/ {props.matchCount}</span>
                  </Show>
                </span>
              </>
            }
          >
            <span aria-live="polite" class="inline-flex items-center gap-1.5">
              <span>{t('Search failed for "{0}"', [props.query])}</span>
              <button type="button" class="underline" onClick={() => props.onRetry()}>
                {t("Retry")}
              </button>
            </span>
          </Show>
        </span>
      </Show>
      <div class="flex items-center gap-0.5 border-l border-[var(--console-border)] pl-1.5">
        <button
          type="button"
          onClick={() => props.onPrev()}
          disabled={props.matchCount === 0}
          aria-label={t("Previous match")}
          title={t("Previous match")}
          class={NAV_BUTTON_CLASS}
        >
          <ChevronUp aria-hidden="true" class="size-3.5" />
        </button>
        <button
          type="button"
          onClick={() => props.onNext()}
          disabled={props.matchCount === 0}
          aria-label={t("Next match")}
          title={t("Next match")}
          class={NAV_BUTTON_CLASS}
        >
          <ChevronDown aria-hidden="true" class="size-3.5" />
        </button>
        <button
          type="button"
          onClick={() => props.onClose()}
          aria-label={t("Close find")}
          title={t("Close find")}
          class={NAV_BUTTON_CLASS}
        >
          <X aria-hidden="true" class="size-3.5" />
        </button>
      </div>
    </div>
  );
}
