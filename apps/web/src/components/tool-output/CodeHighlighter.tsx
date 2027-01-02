import { Loading, Show, createMemo, lazy } from "solid-js";
import type { JSX } from "@solidjs/web";
import { ErrorBoundary } from "../ErrorBoundary";
import { CODE_METRICS } from "./code-metrics";
import { ProgressiveText } from "../ProgressiveContent";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { buildHighlightPattern, matchesHighlightPattern } from "../../lib/search-highlight";
import { renderHighlightedText } from "../HighlightedText";

export interface CodeHighlighterProps {
  language: string;
  text: string;
  highlightQuery?: string;
}

// Prism and its language grammars are the largest thing a session detail pulls
// in, and plenty of sessions never show a code block — so it loads on the first
// one, behind a fallback that already shows the code.
const PrismHighlighter = lazy(() =>
  import("./PrismHighlighter").then((m) => ({ default: m.PrismHighlighter })),
);

function PlainCode(props: { text: string; highlightQuery?: string }): JSX.Element {
  return (
    <pre
      class="console-mono m-0 overflow-x-auto whitespace-pre-wrap break-words p-3 text-[var(--code-fg)]"
      style={{ background: "transparent", ...CODE_METRICS }}
    >
      <code class="console-mono">{renderHighlightedText(props.text, props.highlightQuery)}</code>
    </pre>
  );
}

export function CodeHighlighter(props: CodeHighlighterProps): JSX.Element {
  const highlightPattern = createMemo(() => buildHighlightPattern(props.highlightQuery));

  return (
    <ProgressiveText
      text={props.text}
      initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.code}
      highlightQuery={props.highlightQuery}
    >
      {(visibleText) => {
        const hasMatch = createMemo(() => matchesHighlightPattern(visibleText, highlightPattern()));

        return (
          <Show
            when={hasMatch()}
            fallback={
              <ErrorBoundary fallback={<PlainCode text={visibleText} />}>
                <Loading fallback={<PlainCode text={visibleText} />}>
                  <PrismHighlighter language={props.language} text={visibleText} />
                </Loading>
              </ErrorBoundary>
            }
          >
            {/* Use plain highlighted text when matches exist so multi-token queries
                are not broken across Prism span boundaries. */}
            <PlainCode text={visibleText} highlightQuery={props.highlightQuery} />
          </Show>
        );
      }}
    </ProgressiveText>
  );
}
