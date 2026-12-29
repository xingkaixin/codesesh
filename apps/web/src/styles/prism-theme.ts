import type { JSX } from "@solidjs/web";

type CSSProperties = JSX.CSSProperties;

/**
 * The CodeSesh syntax theme for Prism / refractor token rendering.
 *
 * Every colour is a `var(--code-*)` reference, so a single object serves both
 * light and dark: the tokens flip with `.dark` on `<html>` and the highlighter
 * never has to know which mode is resolved.
 */

const CODE_BASE: CSSProperties = {
  background: "var(--code-bg)",
  color: "var(--code-fg)",
  "font-family": "var(--font-mono)",
  direction: "ltr",
  "text-align": "left",
  "white-space": "pre",
  "word-spacing": "normal",
  "word-break": "normal",
  "tab-size": 2,
  hyphens: "none",
};

function paint(color: string, ...tokens: string[]): Record<string, CSSProperties> {
  return Object.fromEntries(tokens.map((token) => [token, { color }]));
}

export const codeseshPrismTheme: Record<string, CSSProperties> = {
  'code[class*="language-"]': CODE_BASE,
  'pre[class*="language-"]': { ...CODE_BASE, margin: 0, overflow: "auto", padding: "1em" },
  comment: { color: "var(--code-comment)", "font-style": "italic" },
  ...paint("var(--code-comment)", "prolog", "cdata", "doctype"),
  ...paint("var(--code-punctuation)", "punctuation", "operator", "entity"),
  ...paint("var(--code-keyword)", "keyword", "atrule", "rule", "important", "selector"),
  ...paint("var(--code-string)", "string", "char", "attr-value", "regex", "url", "builtin"),
  ...paint("var(--code-number)", "number", "boolean", "constant", "symbol"),
  ...paint("var(--code-function)", "function", "class-name", "attr-name", "tag", "namespace"),
  ...paint("var(--code-variable)", "variable", "property", "parameter"),
  ...paint("var(--code-deleted)", "deleted"),
  ...paint("var(--code-inserted)", "inserted"),
  bold: { "font-weight": "bold" },
  italic: { "font-style": "italic" },
};
