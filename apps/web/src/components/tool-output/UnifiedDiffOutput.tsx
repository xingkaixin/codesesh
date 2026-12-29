import { For } from "solid-js";
import type { JSX } from "@solidjs/web";
import { type DiffTone, diffToneClass } from "./diff-tone";
import { ProgressiveText } from "../ProgressiveContent";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { renderHighlightedText } from "../HighlightedText";
import { ScrollArea } from "../ui/scroll-area";

interface UnifiedDiffOutputProps {
  text: string;
  highlightQuery?: string;
}

function getUnifiedDiffLineTone(line: string): DiffTone {
  if (/^(Index:|diff\s|===)/.test(line)) return "header";
  if (line.startsWith("@@")) return "hunk";
  if (line.startsWith("+++ ") || line.startsWith("--- ")) return "meta";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "remove";
  return "context";
}

export function UnifiedDiffOutput(props: UnifiedDiffOutputProps): JSX.Element {
  return (
    <ProgressiveText text={props.text} initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.diff}>
      {(visibleText) => (
        <ScrollArea
          as="pre"
          capThumb
          horizontal
          class="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)]"
          viewportClassName="console-mono max-h-[420px] overflow-auto whitespace-pre p-3 text-xs leading-relaxed"
        >
          <For each={visibleText.split("\n")} keyed={false}>
            {(line) => (
              <span
                class={`block rounded-[2px] px-1 ${diffToneClass(getUnifiedDiffLineTone(line()))}`}
              >
                {line() ? renderHighlightedText(line(), props.highlightQuery) : " "}
              </span>
            )}
          </For>
        </ScrollArea>
      )}
    </ProgressiveText>
  );
}
