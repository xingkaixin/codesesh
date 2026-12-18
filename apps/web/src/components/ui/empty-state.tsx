import type { ComponentProps, ReactNode } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";

function WireframePreview() {
  return (
    <div
      aria-hidden="true"
      className="mb-1 flex w-60 max-w-full flex-col gap-1.5 rounded-[10px] border border-[var(--console-border)] bg-[var(--console-bg)] px-3 py-2.5 shadow-[var(--shadow-raised)]"
    >
      <div className="grid grid-cols-[14px_1fr_36px_30px] items-center gap-2">
        <span className="size-3.5 rounded-[4px] border border-[var(--brand-line)] bg-[var(--brand-soft)]" />
        <span className="h-1.5 w-3/4 rounded-full bg-[var(--brand-line)]" />
        <span className="h-1.5 rounded-full bg-[var(--console-border)]" />
        <span className="h-1.5 rounded-full bg-[var(--console-border)]" />
      </div>
      <div className="grid grid-cols-[14px_1fr_36px_30px] items-center gap-2">
        <span className="size-3.5 rounded-[4px] bg-[var(--console-border)]" />
        <span className="h-1.5 w-3/5 rounded-full bg-[var(--console-border)]" />
        <span className="h-1.5 rounded-full bg-[var(--console-border)]" />
        <span className="h-1.5 rounded-full bg-[var(--console-border)]" />
      </div>
      <div className="grid grid-cols-[14px_1fr_36px_30px] items-center gap-2">
        <span className="size-3.5 rounded-[4px] bg-[var(--console-border)]" />
        <span className="h-1.5 w-5/6 rounded-full bg-[var(--console-border)]" />
        <span className="h-1.5 rounded-full bg-[var(--console-border)]" />
        <span className="h-1.5 rounded-full bg-[var(--console-border)]" />
      </div>
    </div>
  );
}

export function EmptyState({
  icon,
  illustration,
  title,
  tone = "neutral",
  variant = "icon",
  technicalDetail,
  className,
  children,
  ...rest
}: Omit<ComponentProps<"div">, "title"> & {
  icon?: ReactNode;
  illustration?: ReactNode;
  title: ReactNode;
  tone?: "neutral" | "error";
  variant?: "icon" | "wireframe" | "mini";
  technicalDetail?: string | null;
}) {
  useLocale();

  if (variant === "mini") {
    return (
      <div
        className={cn(
          "flex items-center gap-2 rounded-[8px] border border-dashed px-2.5 py-2 text-xs text-[var(--console-muted)]",
          tone === "error"
            ? "border-[var(--console-error-border)] bg-[var(--console-error-bg)]/40 text-[var(--console-error)]"
            : "border-[var(--console-border-strong)] bg-[var(--console-surface)]/70",
          className,
        )}
        {...rest}
      >
        {icon ? (
          <span
            aria-hidden="true"
            className={cn(
              "inline-flex size-5 shrink-0 items-center justify-center rounded-[5px]",
              tone === "error"
                ? "bg-[var(--console-error-bg)] text-[var(--console-error)]"
                : "bg-[var(--console-surface-muted)] text-[var(--console-muted)]",
            )}
          >
            {icon}
          </span>
        ) : null}
        <span className="min-w-0 flex-1 truncate">{title}</span>
        {children}
      </div>
    );
  }

  return (
    <div
      className={cn(
        "flex flex-col items-center justify-center gap-2 rounded-lg border-[1.5px] border-dashed px-4 py-8 text-center text-xs text-[var(--console-muted)]",
        tone === "error"
          ? "border-[var(--console-error-border)]"
          : "border-[var(--console-border-strong)]",
        className,
      )}
      {...rest}
    >
      {variant === "wireframe" ? (
        <WireframePreview />
      ) : illustration ? (
        <div className="mb-1 flex items-center justify-center">{illustration}</div>
      ) : icon ? (
        <span
          aria-hidden="true"
          className={cn(
            "inline-flex size-10 items-center justify-center rounded-[10px]",
            tone === "error"
              ? "bg-[var(--console-error-bg)] text-[var(--console-error)] shadow-[0_0_0_1px_var(--console-error-border)]"
              : "bg-[var(--console-surface)] shadow-[0_0_0_1px_var(--console-border)]",
          )}
        >
          {icon}
        </span>
      ) : null}
      <h2 className="text-[13.5px] font-semibold text-[var(--console-text)]">{title}</h2>
      {children}
      {technicalDetail ? (
        <details className="mt-1 w-full max-w-md text-left">
          <summary className="cursor-pointer text-center text-[11px] font-medium text-[var(--console-muted)] hover:text-[var(--console-text)]">
            {t("Technical details")}
          </summary>
          <p className="console-mono mt-1.5 rounded-[6px] border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-2.5 py-1.5 text-[11px] break-words text-[var(--console-text-secondary)]">
            {technicalDetail}
          </p>
        </details>
      ) : null}
    </div>
  );
}
