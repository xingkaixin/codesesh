import { useMemo, useState, type ReactNode } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { renderHighlightedText } from "../HighlightedText";
import { buildHighlightPattern, valueMatchesHighlight } from "../../lib/search-highlight";
import { ProgressiveText } from "../ProgressiveContent";
import { toDisplayText } from "../session-detail/tool-normalize";
import { ScrollArea } from "../ui/scroll-area";
import type { PropertyItem } from "./types";

function displayScalar(value: unknown) {
  if (value == null || value === "") return "—";
  if (typeof value === "boolean") return value ? t("Yes") : t("No");
  if (typeof value === "string" || typeof value === "number" || typeof value === "bigint") {
    return String(value);
  }
  return null;
}

function NestedJson({
  value,
  highlightQuery,
  children,
}: {
  value: unknown;
  highlightQuery?: string;
  children: ReactNode;
}) {
  const matches = useMemo(
    () => valueMatchesHighlight(value, buildHighlightPattern(highlightQuery)),
    [value, highlightQuery],
  );
  const [toggle, setToggle] = useState<{ query?: string; open: boolean } | null>(null);
  const open = toggle && toggle.query === highlightQuery ? toggle.open : matches;
  return (
    <details
      open={open}
      onToggle={(event) => {
        if (event.currentTarget.open !== open)
          setToggle({ query: highlightQuery, open: event.currentTarget.open });
      }}
      className="min-w-0"
    >
      <summary className="cursor-pointer rounded-sm text-[var(--console-muted)] hover:text-[var(--console-text)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]">
        {children}
      </summary>
      {open ? (
        <ProgressiveText
          text={toDisplayText(value)}
          highlightQuery={highlightQuery}
          initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}
        >
          {(text) => (
            <ScrollArea
              as="pre"
              capThumb
              className="mt-1"
              viewportClassName="console-mono max-h-[420px] overflow-auto whitespace-pre-wrap break-words"
            >
              {renderHighlightedText(text, highlightQuery)}
            </ScrollArea>
          )}
        </ProgressiveText>
      ) : null}
    </details>
  );
}

function PropertyValue({
  value,
  depth = 0,
  highlightQuery,
}: {
  value: unknown;
  depth?: number;
  highlightQuery?: string;
}) {
  useLocale();

  const scalar = displayScalar(value);
  if (scalar != null) {
    return (
      <span className="whitespace-pre-wrap break-words">
        {renderHighlightedText(scalar, highlightQuery)}
      </span>
    );
  }

  if (Array.isArray(value)) {
    if (depth >= 2)
      return (
        <NestedJson value={value} highlightQuery={highlightQuery}>
          {value.length} {t("items")}
        </NestedJson>
      );
    return (
      <div className="flex flex-wrap gap-1.5">
        {value.map((item, index) => (
          <span
            key={index}
            className="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-1.5 py-0.5"
          >
            <PropertyValue value={item} depth={depth + 1} highlightQuery={highlightQuery} />
          </span>
        ))}
      </div>
    );
  }

  if (typeof value === "object") {
    if (depth >= 2)
      return (
        <NestedJson value={value} highlightQuery={highlightQuery}>
          {Object.keys(value as object).length} {t("fields")}
        </NestedJson>
      );
    return (
      <dl className="space-y-1.5">
        {Object.entries(value as Record<string, unknown>).map(([key, nested]) => (
          <div key={key} className="grid grid-cols-[minmax(80px,auto)_1fr] gap-2">
            <dt className="text-[var(--console-muted)]">
              {renderHighlightedText(key, highlightQuery)}
            </dt>
            <dd className="min-w-0">
              <PropertyValue value={nested} depth={depth + 1} highlightQuery={highlightQuery} />
            </dd>
          </div>
        ))}
      </dl>
    );
  }

  return <span>{renderHighlightedText(String(value), highlightQuery)}</span>;
}

const COMPACT_SCALAR_MAX_LENGTH = 24;
const COMPACT_LABEL_MAX_LENGTH = 20;

function isCompactScalarItem(item: PropertyItem): boolean {
  if (item.label.length > COMPACT_LABEL_MAX_LENGTH) return false;
  const scalar = displayScalar(item.value);
  return scalar !== null && scalar.length <= COMPACT_SCALAR_MAX_LENGTH && !scalar.includes("\n");
}

type PropertySegment =
  | { kind: "compact"; items: PropertyItem[] }
  | { kind: "row"; item: PropertyItem };

function partitionPropertyItems(items: PropertyItem[]): PropertySegment[] {
  const segments: PropertySegment[] = [];
  let compactRun: PropertyItem[] = [];

  const flushCompact = () => {
    if (compactRun.length >= 2) {
      segments.push({ kind: "compact", items: compactRun });
    } else if (compactRun.length === 1) {
      segments.push({ kind: "row", item: compactRun[0]! });
    }
    compactRun = [];
  };

  for (const item of items) {
    if (isCompactScalarItem(item)) {
      compactRun.push(item);
    } else {
      flushCompact();
      segments.push({ kind: "row", item });
    }
  }
  flushCompact();
  return segments;
}

export function PropertyListOutput({
  items,
  highlightQuery,
}: {
  items: PropertyItem[];
  highlightQuery?: string;
}) {
  useLocale();

  const segments = partitionPropertyItems(items);

  return (
    <div className="@container/props overflow-hidden rounded-md border border-[var(--console-border)] bg-[var(--console-surface)]">
      {segments.map((segment, index) =>
        segment.kind === "compact" ? (
          <dl
            key={`compact:${segment.items.map((item) => item.label).join("|")}:${index}`}
            data-property-layout="compact-grid"
            className="grid grid-cols-1 gap-x-4 gap-y-2.5 border-b border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3.5 py-3 last:border-b-0 @[260px]/props:grid-cols-2 @[420px]/props:grid-cols-3"
          >
            {segment.items.map((item) => (
              <div key={item.label} className="min-w-0">
                <dt className="console-mono text-[10px] font-semibold tracking-wide text-[var(--console-muted)] uppercase">
                  {renderHighlightedText(item.label, highlightQuery)}
                </dt>
                <dd className="console-mono mt-0.5 min-w-0 text-xs leading-snug font-medium text-[var(--console-text)]">
                  <PropertyValue value={item.value} highlightQuery={highlightQuery} />
                </dd>
              </div>
            ))}
          </dl>
        ) : (
          <dl
            key={`${segment.item.label}:${index}`}
            data-property-layout="full-row"
            className="border-b border-[var(--console-border)] px-3.5 py-2.5 last:border-b-0"
          >
            <dt className="console-mono text-[10px] font-semibold tracking-wide text-[var(--console-muted)] uppercase">
              {renderHighlightedText(segment.item.label, highlightQuery)}
            </dt>
            <dd className="console-mono mt-1 min-w-0 text-xs leading-relaxed text-[var(--console-text)]">
              <PropertyValue value={segment.item.value} highlightQuery={highlightQuery} />
            </dd>
          </dl>
        ),
      )}
    </div>
  );
}
