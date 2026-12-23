import { type DiffTone, diffToneClass } from "./diff-tone";
import { ProgressiveText } from "../ProgressiveContent";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { renderHighlightedText } from "../HighlightedText";
import { ScrollArea } from "../ui/scroll-area";

interface UnifiedDiffOutputProps {
  text: string;
  highlightQuery?: string;
}

function getLineKey(line: string, occurrence: number) {
  return `${line}:${occurrence}`;
}

function getUnifiedDiffLineTone(line: string): DiffTone {
  if (/^(Index:|diff\s|===)/.test(line)) return "header";
  if (line.startsWith("@@")) return "hunk";
  if (line.startsWith("+++ ") || line.startsWith("--- ")) return "meta";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "remove";
  return "context";
}

export function UnifiedDiffOutput({ text, highlightQuery }: UnifiedDiffOutputProps) {
  return (
    <ProgressiveText text={text} initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.diff}>
      {(visibleText) => {
        const lines = visibleText.split("\n");
        const lineOccurrences = new Map<string, number>();
        return (
          <ScrollArea
            as="pre"
            capThumb
            horizontal
            className="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)]"
            viewportClassName="console-mono max-h-[420px] overflow-auto whitespace-pre p-3 text-xs leading-relaxed"
          >
            {lines.map((line) => {
              const occurrence = lineOccurrences.get(line) ?? 0;
              lineOccurrences.set(line, occurrence + 1);
              return (
                <span
                  key={getLineKey(line, occurrence)}
                  className={`block rounded-[2px] px-1 ${diffToneClass(getUnifiedDiffLineTone(line))}`}
                >
                  {line ? renderHighlightedText(line, highlightQuery) : " "}
                </span>
              );
            })}
          </ScrollArea>
        );
      }}
    </ProgressiveText>
  );
}
