/**
 * Bounds how many full transcripts and how much estimated memory the browser keeps.
 *
 * A session detail carries every message and part; parsed, it costs more heap
 * than the response did bytes. TanStack Query's default keeps an inactive query
 * for five minutes, so browsing large or media-heavy sessions could retain
 * gigabytes of RSS.
 *
 * We enforce both a count cap (2 recent inactive sessions) and an estimated
 * byte budget (48 MiB total for inactive sessions), so back-navigation across
 * typical sessions stays instant while media-heavy sessions evict immediately
 * once unobserved.
 */
import type { QueryClient } from "./solid-query";
import { queryKeys } from "./query-keys";

export const RETAINED_INACTIVE_SESSION_DETAILS = 2;
export const MAX_INACTIVE_SESSION_DETAIL_BYTES = 48 * 1024 * 1024;

const SESSION_DETAIL_PREFIX = queryKeys.sessionDetails[0];
const ESTIMATED_BYTES_CACHE = new WeakMap<object, number>();
const MAX_WALK_DEPTH = 24;

/**
 * Estimates the retained JS heap footprint of a parsed SessionDetail payload.
 * Cached by object identity so repeated prunes do not re-walk unchanged details.
 */
export function estimateSessionDetailBytes(value: unknown): number {
  if (value == null) return 0;
  if (typeof value === "string") return value.length * 2 + 40;
  if (typeof value !== "object") return 8;

  const cached = ESTIMATED_BYTES_CACHE.get(value);
  if (cached !== undefined) return cached;

  let bytes = 0;
  const visited = new Set<object>();
  const stack: Array<{ node: unknown; depth: number }> = [{ node: value, depth: 0 }];

  while (stack.length > 0) {
    const { node, depth } = stack.pop()!;
    if (node == null) continue;
    const kind = typeof node;
    if (kind === "string") {
      bytes += (node as string).length * 2 + 40;
      continue;
    }
    if (kind === "number" || kind === "boolean" || kind === "bigint") {
      bytes += 8;
      continue;
    }
    if (kind !== "object" || depth >= MAX_WALK_DEPTH) continue;

    const obj = node as object;
    if (visited.has(obj)) continue;
    visited.add(obj);

    if (Array.isArray(obj)) {
      bytes += 64 + obj.length * 8;
      for (let i = 0; i < obj.length; i += 1) {
        const item = obj[i];
        if (typeof item === "string") {
          bytes += item.length * 2 + 40;
        } else if (item != null && typeof item === "object") {
          stack.push({ node: item, depth: depth + 1 });
        } else if (item != null) {
          bytes += 8;
        }
      }
      continue;
    }

    if (ArrayBuffer.isView(obj)) {
      bytes += obj.byteLength + 64;
      continue;
    }

    bytes += 64;
    const record = obj as Record<string, unknown>;
    for (const key in record) {
      if (!Object.hasOwn(record, key)) continue;
      bytes += key.length * 2 + 16;
      const field = record[key];
      if (typeof field === "string") {
        bytes += field.length * 2 + 40;
      } else if (field != null && typeof field === "object") {
        stack.push({ node: field, depth: depth + 1 });
      } else if (field != null) {
        bytes += 8;
      }
    }
  }

  ESTIMATED_BYTES_CACHE.set(value, bytes);
  return bytes;
}

/** Drops inactive details beyond the retained count or estimated byte budget. */
export function pruneSessionDetailCache(client: QueryClient): void {
  const cache = client.getQueryCache();
  const inactive = cache
    .getAll()
    .map((query, position) => ({ query, position }))
    .filter(
      ({ query }) =>
        query.queryKey[0] === SESSION_DETAIL_PREFIX &&
        // A failed refetch keeps the previous transcript in data with status "error".
        query.state.data !== undefined &&
        query.getObserversCount() === 0,
    )
    // Newest first. Two details fetched in the same millisecond tie on
    // dataUpdatedAt, so cache insertion order breaks it.
    .sort(
      (left, right) =>
        right.query.state.dataUpdatedAt - left.query.state.dataUpdatedAt ||
        right.position - left.position,
    );

  let retainedCount = 0;
  let retainedBytes = 0;
  for (const { query } of inactive) {
    const estimatedBytes = estimateSessionDetailBytes(query.state.data);
    if (
      retainedCount < RETAINED_INACTIVE_SESSION_DETAILS &&
      retainedBytes + estimatedBytes <= MAX_INACTIVE_SESSION_DETAIL_BYTES
    ) {
      retainedCount += 1;
      retainedBytes += estimatedBytes;
    } else {
      cache.remove(query);
    }
  }
}

/**
 * Applies the bound when a detail stops being observed — the moment a
 * transcript becomes retained rather than displayed. Returns an unsubscribe.
 */
export function installSessionDetailCachePolicy(client: QueryClient): () => void {
  return client.getQueryCache().subscribe((event) => {
    if (event.type !== "observerRemoved") return;
    pruneSessionDetailCache(client);
  });
}
