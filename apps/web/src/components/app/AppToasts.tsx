import { For, Show, children, createEffect, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { CheckCircle2 } from "../ui/icons";

export interface AppToastItem {
  id: string;
  message: string;
  action?: {
    label: string;
    onClick: () => void;
  };
  durationMs?: number;
}

/**
 * Separates transient user-triggered Toasts (bottom-center dock with optional
 * Undo + countdown bar) from persistent system Notifications (bottom-right stack
 * that measures its height onto `<main>` so floating notices never push content).
 */
export function AppToasts(props: {
  messages?: (string | null)[];
  toasts?: readonly AppToastItem[];
  notices?: JSX.Element;
}): JSX.Element {
  let noticesEl: HTMLDivElement | undefined;
  const resolvedNotices = children(() => props.notices);
  const hasNotices = createMemo(() =>
    resolvedNotices.toArray().some((item) => item != null && typeof item !== "boolean"),
  );
  const combinedToasts = createMemo<AppToastItem[]>(() => {
    const visibleMessages = (props.messages ?? []).filter((message): message is string =>
      Boolean(message),
    );
    return [
      ...visibleMessages.map((message) => ({ id: `msg:${message}`, message })),
      ...(props.toasts ?? []),
    ];
  });

  createEffect(
    () => hasNotices(),
    () => {
      const el = noticesEl;
      const main = el?.closest("main");
      if (!el || !main) return;

      const syncHeight = () => {
        const height = el.getBoundingClientRect().height;
        main.style.setProperty(
          "--floating-notices-height",
          height > 0 ? `${Math.ceil(height) + 16}px` : "0px",
        );
      };

      syncHeight();
      if (typeof ResizeObserver === "undefined") {
        return () => {
          main.style.removeProperty("--floating-notices-height");
        };
      }

      const observer = new ResizeObserver(syncHeight);
      observer.observe(el);
      return () => {
        observer.disconnect();
        main.style.removeProperty("--floating-notices-height");
      };
    },
  );

  return (
    <>
      <div
        ref={(el) => {
          noticesEl = el;
        }}
        aria-label={t("System notifications")}
        class={`pointer-events-none fixed right-4 bottom-[calc(82px+env(safe-area-inset-bottom,0px))] z-40 flex w-[min(420px,calc(100vw-32px))] flex-col items-end gap-2 min-[1025px]:bottom-4 ${hasNotices() ? "" : "invisible"}`}
      >
        <div class="flex w-full flex-col items-end gap-2 empty:hidden [&>*]:pointer-events-auto">
          {resolvedNotices()}
        </div>
      </div>

      <Show when={combinedToasts().length > 0}>
        <div
          aria-live="polite"
          class="pointer-events-none fixed bottom-[calc(82px+var(--floating-notices-height,0px)+env(safe-area-inset-bottom,0px))] left-1/2 z-50 flex w-[min(420px,calc(100vw-32px))] -translate-x-1/2 flex-col items-center gap-2 min-[1025px]:bottom-[calc(16px+var(--floating-notices-height,0px))] min-[1360px]:bottom-4"
        >
          <For each={combinedToasts()} keyed={(toast) => toast.id}>
            {(toast) => (
              <div
                role="status"
                class="motion-menu pointer-events-auto relative flex w-fit max-w-full items-center gap-2.5 overflow-hidden rounded-[10px] border border-[var(--console-border)] bg-[var(--console-accent)] px-3.5 py-2.5 text-[var(--console-accent-fg)] shadow-[var(--shadow-overlay)]"
              >
                <CheckCircle2 aria-hidden="true" class="size-4 shrink-0 text-[var(--positive)]" />
                <span class="min-w-0 flex-1 text-[12.5px] font-medium">{toast().message}</span>
                <Show when={toast().action}>
                  {(action) => (
                    <button
                      type="button"
                      onClick={() => action().onClick()}
                      class="ml-1 shrink-0 rounded-[6px] bg-[var(--console-accent-fg)]/15 px-2.5 py-1 text-xs font-semibold text-[var(--console-accent-fg)] motion-hover hover:bg-[var(--console-accent-fg)]/25 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                    >
                      {action().label}
                    </button>
                  )}
                </Show>
                <Show when={toast().durationMs}>
                  {(duration) => (
                    <span
                      aria-hidden="true"
                      class="toast-countdown-bar absolute right-0 bottom-0 left-0 h-[2.5px] origin-left bg-[var(--brand)]"
                      style={{ "animation-duration": `${duration()}ms` }}
                    />
                  )}
                </Show>
              </div>
            )}
          </For>
        </div>
      </Show>
    </>
  );
}
