/**
 * Type metrics shared by `CodeHighlighter`'s plain-text fallback and the lazy
 * `PrismHighlighter`, so the lazy-load swap does not visibly reflow the block.
 *
 * It lives apart from `styles/prism-theme.ts` on purpose: the eager fallback
 * must not pull the theme into the session-detail chunk.
 */
export const CODE_METRICS = { "font-size": "0.75rem", "line-height": 1.55 } as const;
