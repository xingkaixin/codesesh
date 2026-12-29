import { Match, Show, Switch, omit } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";

function WireframePreview(): JSX.Element {
  return (
    <div
      aria-hidden="true"
      class="mb-1 flex w-60 max-w-full flex-col gap-1.5 rounded-[10px] border border-[var(--console-border)] bg-[var(--console-bg)] px-3 py-2.5 shadow-[var(--shadow-raised)]"
    >
      <div class="grid grid-cols-[14px_1fr_36px_30px] items-center gap-2">
        <span class="size-3.5 rounded-[4px] border border-[var(--brand-line)] bg-[var(--brand-soft)]" />
        <span class="h-1.5 w-3/4 rounded-full bg-[var(--brand-line)]" />
        <span class="h-1.5 rounded-full bg-[var(--console-border)]" />
        <span class="h-1.5 rounded-full bg-[var(--console-border)]" />
      </div>
      <div class="grid grid-cols-[14px_1fr_36px_30px] items-center gap-2">
        <span class="size-3.5 rounded-[4px] bg-[var(--console-border)]" />
        <span class="h-1.5 w-3/5 rounded-full bg-[var(--console-border)]" />
        <span class="h-1.5 rounded-full bg-[var(--console-border)]" />
        <span class="h-1.5 rounded-full bg-[var(--console-border)]" />
      </div>
      <div class="grid grid-cols-[14px_1fr_36px_30px] items-center gap-2">
        <span class="size-3.5 rounded-[4px] bg-[var(--console-border)]" />
        <span class="h-1.5 w-5/6 rounded-full bg-[var(--console-border)]" />
        <span class="h-1.5 rounded-full bg-[var(--console-border)]" />
        <span class="h-1.5 rounded-full bg-[var(--console-border)]" />
      </div>
    </div>
  );
}

export interface EmptyStateProps extends Omit<JSX.HTMLAttributes<HTMLDivElement>, "title"> {
  icon?: JSX.Element;
  illustration?: JSX.Element;
  title: JSX.Element;
  tone?: "neutral" | "error";
  variant?: "icon" | "wireframe" | "mini";
  technicalDetail?: string | null;
}

export function EmptyState(props: EmptyStateProps): JSX.Element {
  const rest = omit(
    props,
    "icon",
    "illustration",
    "title",
    "tone",
    "variant",
    "technicalDetail",
    "class",
    "children",
  );
  const tone = () => props.tone ?? "neutral";
  const variant = () => props.variant ?? "icon";

  return (
    <Show
      when={variant() === "mini"}
      fallback={
        <div
          class={cn(
            "flex flex-col items-center justify-center gap-2 rounded-lg border-[1.5px] border-dashed px-4 py-8 text-center text-xs text-[var(--console-muted)]",
            tone() === "error"
              ? "border-[var(--console-error-border)]"
              : "border-[var(--console-border-strong)]",
            props.class,
          )}
          {...rest}
        >
          <Switch>
            <Match when={variant() === "wireframe"}>
              <WireframePreview />
            </Match>
            <Match when={props.illustration}>
              <div class="mb-1 flex items-center justify-center">{props.illustration}</div>
            </Match>
            <Match when={props.icon}>
              <span
                aria-hidden="true"
                class={cn(
                  "inline-flex size-10 items-center justify-center rounded-[10px]",
                  tone() === "error"
                    ? "bg-[var(--console-error-bg)] text-[var(--console-error)] shadow-[0_0_0_1px_var(--console-error-border)]"
                    : "bg-[var(--console-surface)] shadow-[0_0_0_1px_var(--console-border)]",
                )}
              >
                {props.icon}
              </span>
            </Match>
          </Switch>
          <h2 class="text-[13.5px] font-semibold text-[var(--console-text)]">{props.title}</h2>
          {props.children}
          <Show when={props.technicalDetail}>
            {(detail) => (
              <details class="mt-1 w-full max-w-md text-left">
                <summary class="cursor-pointer text-center text-[11px] font-medium text-[var(--console-muted)] hover:text-[var(--console-text)]">
                  {t("Technical details")}
                </summary>
                <p class="console-mono mt-1.5 rounded-[6px] border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-2.5 py-1.5 text-[11px] break-words text-[var(--console-text-secondary)]">
                  {detail()}
                </p>
              </details>
            )}
          </Show>
        </div>
      }
    >
      <div
        class={cn(
          "flex items-center gap-2 rounded-[8px] border border-dashed px-2.5 py-2 text-xs text-[var(--console-muted)]",
          tone() === "error"
            ? "border-[var(--console-error-border)] bg-[var(--console-error-bg)]/40 text-[var(--console-error)]"
            : "border-[var(--console-border-strong)] bg-[var(--console-surface)]/70",
          props.class,
        )}
        {...rest}
      >
        <Show when={props.icon}>
          <span
            aria-hidden="true"
            class={cn(
              "inline-flex size-5 shrink-0 items-center justify-center rounded-[5px]",
              tone() === "error"
                ? "bg-[var(--console-error-bg)] text-[var(--console-error)]"
                : "bg-[var(--console-surface-muted)] text-[var(--console-muted)]",
            )}
          >
            {props.icon}
          </span>
        </Show>
        <span class="min-w-0 flex-1 truncate">{props.title}</span>
        {props.children}
      </div>
    </Show>
  );
}
