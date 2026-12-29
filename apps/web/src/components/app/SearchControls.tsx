import { createEffect, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { RenderProfiler } from "../RenderProfiler";
import { Search } from "../ui/icons";

export interface SearchControlsHandle {
  clear(): void;
  focusAndSelect(): void;
  getValue(): string;
}

export type SearchControlsHandleRef =
  | { current: SearchControlsHandle | null }
  | ((handle: SearchControlsHandle | null) => void);

export function SearchControls(props: {
  onSubmit: (query: string) => void;
  initialQuery?: string;
  autoFocus?: boolean;
  handleRef?: SearchControlsHandleRef;
  ref?: SearchControlsHandleRef;
}): JSX.Element {
  const [query, setQuery] = createSignal(() => props.initialQuery ?? "");
  let inputEl: HTMLInputElement | undefined;

  const handle: SearchControlsHandle = {
    clear() {
      setQuery("");
      if (inputEl) inputEl.value = "";
    },
    focusAndSelect() {
      inputEl?.focus();
      inputEl?.select();
    },
    getValue() {
      return inputEl?.value ?? "";
    },
  };

  createEffect(
    () => props.handleRef ?? props.ref,
    (handleRef) => {
      if (!handleRef) return;
      if (typeof handleRef === "function") handleRef(handle);
      else handleRef.current = handle;
      return () => {
        if (typeof handleRef === "function") handleRef(null);
        else if (handleRef.current === handle) handleRef.current = null;
      };
    },
  );

  createEffect(
    () => props.autoFocus,
    (shouldFocus) => {
      if (shouldFocus) inputEl?.focus();
    },
  );

  const submit: JSX.EventHandler<HTMLFormElement, SubmitEvent> = (event) => {
    event.preventDefault();
    props.onSubmit(inputEl?.value ?? query());
  };

  return (
    <RenderProfiler id="SearchControls">
      <form role="search" class="min-w-0 flex-[1_1_360px]" onSubmit={submit}>
        <label class="flex h-11 min-w-0 items-center gap-2.5 rounded-full border border-[var(--console-border)] bg-[var(--console-surface)] pr-2 pl-3.5 shadow-[var(--shadow-raised)] motion-hover focus-within:border-[var(--brand)] focus-within:ring-3 focus-within:ring-[var(--brand)]/15">
          <Search aria-hidden="true" class="size-4 shrink-0 text-[var(--console-muted)]" />
          <span class="sr-only">{t("Search Sessions")}</span>
          <input
            ref={(el) => {
              inputEl = el;
            }}
            type="search"
            enterkeyhint="search"
            name="session-search"
            autocomplete="off"
            autofocus={props.autoFocus}
            value={query()}
            onInput={(event) => setQuery(event.currentTarget.value)}
            onChange={(event) => setQuery(event.currentTarget.value)}
            placeholder={t("Search titles, messages, tool output, and file paths")}
            class="w-full min-w-0 bg-transparent text-sm text-[var(--console-text)] outline-none placeholder:text-[var(--console-muted)]"
          />
          <button
            type="submit"
            class="pointer-fine-only h-[22px] shrink-0 items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-1.5 text-[10px] font-semibold text-[var(--console-muted)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <span aria-hidden="true">Enter</span>
            <span class="sr-only">{t("Search")}</span>
          </button>
        </label>
      </form>
    </RenderProfiler>
  );
}
