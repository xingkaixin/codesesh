import type { ReactNode } from "react";
import { getCachedHighlightPattern } from "../lib/search-highlight";

export function renderHighlightedText(text: string, query?: string): ReactNode {
  if (!text || !query) return text;
  const pattern = getCachedHighlightPattern(query);
  if (!pattern) return text;

  pattern.lastIndex = 0;
  let match = pattern.exec(text);
  if (!match) return text;

  const nodes: ReactNode[] = [];
  let lastIndex = 0;

  while (match !== null) {
    const start = match.index;
    const matched = match[0];
    if (!matched) {
      pattern.lastIndex = start + 1;
      match = pattern.exec(text);
      continue;
    }
    if (start > lastIndex) nodes.push(text.slice(lastIndex, start));
    nodes.push(<mark key={`${start}-${matched.length}`}>{matched}</mark>);
    lastIndex = start + matched.length;
    match = pattern.exec(text);
  }

  if (nodes.length === 0) return text;
  if (lastIndex < text.length) nodes.push(text.slice(lastIndex));
  return nodes;
}
