import { useState } from "react";
import type { MediaItem } from "./types";
import { renderHighlightedText } from "../HighlightedText";
import { ProgressiveText } from "../ProgressiveContent";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";

function MediaFigure({ item, highlightQuery }: { item: MediaItem; highlightQuery?: string }) {
  const [loaded, setLoaded] = useState(false);
  return (
    <figure className="overflow-hidden rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)]">
      <div className={loaded ? "relative w-full" : "relative min-h-[160px] w-full"}>
        {!loaded ? <div aria-hidden="true" className="skeleton-shimmer absolute inset-0" /> : null}
        <img
          src={item.src}
          alt={item.alt}
          onLoad={() => setLoaded(true)}
          onError={() => setLoaded(true)}
          className={`max-h-[520px] w-full object-contain transition-opacity duration-200 motion-reduce:transition-none ${
            loaded ? "opacity-100" : "opacity-0"
          }`}
          loading="lazy"
        />
      </div>
      {item.caption ? (
        <figcaption className="console-mono border-t border-[var(--console-border)] px-3 py-2 text-[11px] text-[var(--console-muted)]">
          {renderHighlightedText(item.caption, highlightQuery)}
        </figcaption>
      ) : null}
    </figure>
  );
}

export function MediaOutput({
  items,
  text,
  highlightQuery,
}: {
  items: MediaItem[];
  text?: string;
  highlightQuery?: string;
}) {
  return (
    <div className="space-y-3">
      <div className={`grid gap-3 ${items.length > 1 ? "sm:grid-cols-2" : ""}`}>
        {items.map((item, index) => (
          <MediaFigure
            key={`${item.src.slice(0, 80)}:${index}`}
            item={item}
            highlightQuery={highlightQuery}
          />
        ))}
      </div>
      {text ? (
        <ProgressiveText text={text} initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}>
          {(visibleText) => (
            <pre className="console-mono whitespace-pre-wrap break-words rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)] p-3 text-xs leading-relaxed text-[var(--console-text)]">
              {renderHighlightedText(visibleText, highlightQuery)}
            </pre>
          )}
        </ProgressiveText>
      ) : null}
    </div>
  );
}
