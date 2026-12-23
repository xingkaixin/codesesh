import { useEffect, useRef, useState } from "react";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import { Star } from "./ui/icons";

interface BookmarkButtonProps {
  active: boolean;
  onToggle: () => void;
  className?: string;
}

export function BookmarkButton({ active, onToggle, className = "" }: BookmarkButtonProps) {
  useLocale();

  const prevActiveRef = useRef(active);
  const [popSeq, setPopSeq] = useState(0);

  useEffect(() => {
    const wasActive = prevActiveRef.current;
    prevActiveRef.current = active;
    if (!wasActive && active) {
      setPopSeq((seq) => seq + 1);
    }
  }, [active]);

  useEffect(() => {
    if (popSeq === 0) return;
    const timer = window.setTimeout(() => setPopSeq(0), 600);
    return () => window.clearTimeout(timer);
  }, [popSeq]);

  return (
    <button
      type="button"
      onClick={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onToggle();
      }}
      aria-label={active ? t("Remove bookmark") : t("Add bookmark")}
      title={active ? t("Remove bookmark") : t("Add bookmark")}
      className={`motion-hover motion-press relative inline-flex size-6 shrink-0 items-center justify-center rounded-sm border focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none ${className} ${
        active
          ? "border-[var(--brand-line)] bg-[var(--brand-soft)] text-[var(--brand)]"
          : "border-transparent text-[var(--console-muted)] opacity-70 hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] hover:opacity-100"
      }`}
    >
      {popSeq > 0 ? (
        <Star
          key={`ring-${popSeq}`}
          aria-hidden="true"
          className="nt-pop-ring pointer-events-none absolute size-3 text-[var(--brand)]"
          strokeWidth={1.8}
          fill="none"
        />
      ) : null}
      <Star
        key={popSeq > 0 ? `star-${popSeq}` : "star"}
        className={`size-3 ${popSeq > 0 ? "nt-pop-star" : ""}`}
        strokeWidth={1.8}
        fill={active ? "currentColor" : "none"}
      />
    </button>
  );
}
