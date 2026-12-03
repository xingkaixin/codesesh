import type { ReactNode } from "react";
import { CheckCircle2 } from "../ui/icons";

/**
 * Floating bottom-right overlay for transient confirmations and non-blocking
 * workspace notices so async status arrivals never push page content.
 */
export function AppToasts({
  messages,
  notices,
}: {
  messages: (string | null)[];
  notices?: ReactNode;
}) {
  const visible = messages.filter((message): message is string => Boolean(message));
  const hasContent = visible.length > 0 || Boolean(notices);
  return (
    <div
      className={`pointer-events-none fixed right-4 bottom-[calc(82px+env(safe-area-inset-bottom,0px))] z-40 flex w-[min(420px,calc(100vw-32px))] flex-col items-end gap-2 min-[1025px]:bottom-4 ${hasContent ? "" : "invisible"}`}
    >
      {notices ? (
        <div className="flex w-full flex-col items-end gap-2 [&>*]:pointer-events-auto">
          {notices}
        </div>
      ) : null}
      <div aria-live="polite" className="flex w-full flex-col gap-2.5 empty:hidden">
        {visible.map((message) => (
          <div
            key={message}
            role="status"
            className="motion-menu pointer-events-auto flex items-center gap-3 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3.5 py-3 shadow-[var(--shadow-overlay)]"
          >
            <span className="inline-flex size-7 shrink-0 items-center justify-center rounded-full bg-[var(--console-success-bg)] text-[var(--console-success)]">
              <CheckCircle2 aria-hidden="true" className="size-4" />
            </span>
            <span className="min-w-0 flex-1 text-[13px] font-semibold text-[var(--console-text)]">
              {message}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
