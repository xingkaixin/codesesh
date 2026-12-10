import type { SearchResult } from "@codesesh/contract";
import type { ReactNode } from "react";

export const MONO_MATCH_TYPES = new Set<SearchResult["matchType"]>(["tool_output", "file_path"]);

export const SEARCH_MATCH_LABELS: Record<SearchResult["matchType"], string> = {
  recent: "Recent",
  title: "Title",
  user_message: "User message",
  assistant_reply: "Assistant reply",
  tool_output: "Tool output",
  file_path: "File path",
};

export function renderHighlightedSnippet(
  snippet: string,
  highlights: SearchResult["snippetHighlights"],
): ReactNode[] {
  const nodes: ReactNode[] = [];
  let cursor = 0;

  for (const { start, end } of highlights) {
    if (start < cursor || end <= start || end > snippet.length) continue;
    if (start > cursor) nodes.push(snippet.slice(cursor, start));
    nodes.push(<mark key={`${start}-${end}`}>{snippet.slice(start, end)}</mark>);
    cursor = end;
  }

  if (cursor < snippet.length) nodes.push(snippet.slice(cursor));
  return nodes;
}
