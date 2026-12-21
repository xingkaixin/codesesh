import { t } from "../i18n/translate";
import { useLocale } from "../hooks/useLocale";
import type { SmartTag } from "@codesesh/contract";
import { cn } from "../lib/utils";

const CHIP_CLASS =
  "inline-flex h-5 items-center gap-[5px] rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[11px] font-medium whitespace-nowrap text-[var(--console-text-secondary)] shadow-[inset_0_0_0_1px_var(--console-border)]";

const CUSTOM_CHIP_CLASS =
  "inline-flex h-5 items-center gap-[3px] rounded-md bg-[var(--console-surface)] px-[7px] text-[11px] font-medium whitespace-nowrap text-[var(--console-text)] shadow-[inset_0_0_0_1px_var(--console-border-strong,var(--console-border))]";

type TagChipItem = { kind: "smart"; tag: SmartTag } | { kind: "custom"; tag: string };

export function SmartTagChips({
  tags,
  customTags,
  limit = 4,
  className = "",
}: {
  tags?: SmartTag[];
  customTags?: string[];
  limit?: number;
  className?: string;
}) {
  useLocale();

  const items: TagChipItem[] = [
    ...(tags ?? []).map((tag): TagChipItem => ({ kind: "smart", tag })),
    ...(customTags ?? []).map((tag): TagChipItem => ({ kind: "custom", tag })),
  ];

  if (items.length === 0) return null;

  const visible = items.slice(0, limit);
  const hidden = items.slice(limit);
  const remaining = hidden.length;
  const hiddenLabel = hidden
    .map((item) => (item.kind === "smart" ? t(item.tag) : `#${item.tag}`))
    .join(", ");

  return (
    <div className={`flex flex-wrap gap-1 ${className}`}>
      {visible.map((item) =>
        item.kind === "smart" ? (
          <span key={`smart:${item.tag}`} className={CHIP_CLASS}>
            {/* SmartTag values double as the --tag-{tag}-bar color names in index.css. */}
            <span
              aria-hidden
              className="size-1.5 shrink-0 rounded-[2px]"
              style={{ background: `var(--tag-${item.tag}-bar)` }}
            />
            {t(item.tag)}
          </span>
        ) : (
          <span key={`custom:${item.tag}`} className={CUSTOM_CHIP_CLASS}>
            <span aria-hidden className="text-[var(--console-muted)]">
              #
            </span>
            {item.tag}
          </span>
        ),
      )}
      {remaining > 0 ? (
        <span
          title={hiddenLabel}
          aria-label={hiddenLabel}
          className={cn(CHIP_CLASS, "console-mono text-[var(--console-muted)]")}
        >
          +{remaining}
        </span>
      ) : null}
    </div>
  );
}
