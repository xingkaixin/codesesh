const HIGHLIGHT_SOURCE_CACHE_LIMIT = 64;
const highlightSourceCache = new Map<string, string | null>();
const highlightPatternCache = new Map<string, RegExp | null>();

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function getHighlightSource(query?: string): string | null {
  const normalized = query?.trim();
  if (!normalized) return null;

  const cached = highlightSourceCache.get(normalized);
  if (cached !== undefined) return cached;

  const terms = Array.from(
    new Set(
      (normalized.match(/"[^"]+"|\S+/g) ?? [])
        .map((term) => term.replace(/^"|"$/g, "").trim())
        .filter(Boolean)
        .filter((term) => !/^OR$/i.test(term)),
    ),
  );

  const source = terms.length === 0 ? null : `(${terms.map(escapeRegExp).join("|")})`;
  if (highlightSourceCache.size >= HIGHLIGHT_SOURCE_CACHE_LIMIT) {
    const oldest = highlightSourceCache.keys().next().value;
    if (oldest !== undefined) highlightSourceCache.delete(oldest);
  }
  highlightSourceCache.set(normalized, source);
  return source;
}

export function buildHighlightPattern(query?: string): RegExp | null {
  const source = getHighlightSource(query);
  if (!source) return null;
  return new RegExp(source, "gi");
}

export function getCachedHighlightPattern(query?: string): RegExp | null {
  const normalized = query?.trim();
  if (!normalized) return null;

  const cached = highlightPatternCache.get(normalized);
  if (cached !== undefined) return cached;

  const source = getHighlightSource(normalized);
  const pattern = source ? new RegExp(source, "gi") : null;
  if (highlightPatternCache.size >= HIGHLIGHT_SOURCE_CACHE_LIMIT) {
    const oldest = highlightPatternCache.keys().next().value;
    if (oldest !== undefined) highlightPatternCache.delete(oldest);
  }
  highlightPatternCache.set(normalized, pattern);
  return pattern;
}

export function matchesHighlightPattern(text: string, pattern: RegExp | null): boolean {
  if (!pattern || !text) return false;
  pattern.lastIndex = 0;
  return pattern.test(text);
}

export function isTextContentBlock(value: unknown): value is { type: "text"; text: string } {
  return (
    typeof value === "object" &&
    value !== null &&
    "type" in value &&
    value.type === "text" &&
    "text" in value &&
    typeof value.text === "string"
  );
}

export function valueMatchesHighlight(value: unknown, pattern: RegExp | null, depth = 0): boolean {
  if (!pattern || value == null || depth > 8) return false;
  if (typeof value === "string") return matchesHighlightPattern(value, pattern);
  if (typeof value === "number" || typeof value === "boolean") {
    return matchesHighlightPattern(String(value), pattern);
  }
  if (Array.isArray(value)) {
    return value.some((item) => valueMatchesHighlight(item, pattern, depth + 1));
  }
  if (typeof value === "object") {
    if (isTextContentBlock(value)) return matchesHighlightPattern(value.text, pattern);
    for (const [key, nested] of Object.entries(value)) {
      if (matchesHighlightPattern(key, pattern)) return true;
      if (valueMatchesHighlight(nested, pattern, depth + 1)) return true;
    }
  }
  return false;
}
