import { Errored, createEffect, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";

interface ErrorBoundaryProps {
  children: JSX.Element;
  fallback?: JSX.Element;
  resetKey?: unknown;
}

export function ErrorBoundary(props: ErrorBoundaryProps): JSX.Element {
  return (
    <Errored
      fallback={(errorAccessor: Accessor<unknown>, reset: () => void) => {
        createEffect(
          () => props.resetKey,
          (_next, prev) => {
            if (prev !== undefined) reset();
          },
        );
        const raw = errorAccessor();
        const err = raw instanceof Error ? raw : undefined;
        console.error("ErrorBoundary caught error:", raw);
        if (props.fallback !== undefined) {
          return props.fallback;
        }
        return <ErrorFallback error={err} />;
      }}
    >
      {props.children}
    </Errored>
  );
}

function ErrorFallback(props: { error?: Error }): JSX.Element {
  return (
    <div
      role="alert"
      class="rounded-md border border-[var(--console-error-border)] bg-[var(--console-error-bg)] p-6"
    >
      <h3 class="console-mono mb-2 text-sm font-semibold text-[var(--console-error)]">
        {t("Something went wrong")}
      </h3>
      <p class="console-mono mb-3 text-xs text-[var(--console-text-secondary)]">
        {props.error?.message || t("Unknown error")}
      </p>
      {/* A full reload rather than a state reset: it also recovers stale
          lazy chunks after a redeploy, and cannot loop on a
          deterministic render error. */}
      <button
        type="button"
        onClick={() => window.location.reload()}
        class="console-mono rounded border border-[var(--console-border)] bg-[var(--console-surface)] px-2 py-1 text-xs text-[var(--console-text)]"
      >
        {t("Reload page")}
      </button>
    </div>
  );
}
