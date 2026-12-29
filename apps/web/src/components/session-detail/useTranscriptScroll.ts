import { createEffect, createSignal, type Accessor } from "solid-js";
import {
  findScrollParent,
  getScrollHeight,
  getScrollTop,
  getViewportHeight,
  scrollParentTo,
} from "./scroll-behavior";

export function useTranscriptScroll(
  content: Accessor<unknown>,
  followTail: Accessor<boolean> = () => true,
  layoutVersion: Accessor<number> = () => 0,
): {
  containerRef: (el: HTMLDivElement) => void;
  captureAnchor: () => number | undefined;
} {
  const [containerEl, setContainerEl] = createSignal<HTMLDivElement | null>(null, {
    ownedWrite: true,
  });
  let restoreFn: () => void = () => {};
  let captureFn: () => number | undefined = () => undefined;
  let followTailCurrent = true;

  const containerRef = (el: HTMLDivElement) => {
    setContainerEl(el);
  };

  const captureAnchor = () => captureFn();

  createEffect(containerEl, (node) => {
    if (!node) return;
    let parent = findScrollParent(node);
    let atBottom = false;
    let scrollHeight = getScrollHeight(parent);
    // Track both viewport-relative and content-relative positions so browser scroll-clamping
    // is not double-subtracted while active user scrolling is never undone.
    let anchor:
      | { id: string; element: HTMLElement; viewportTop: number; contentTop: number }
      | undefined;
    let captureFrame = 0;
    let programmaticScrollTop: number | null = null;

    const getParentTop = () =>
      parent === window ? 0 : (parent as HTMLElement).getBoundingClientRect().top;

    const syncParent = (force = false) => {
      if (!force && (parent === window || (parent as HTMLElement).isConnected)) return false;
      const next = findScrollParent(node);
      if (next === parent) return false;
      parent.removeEventListener("scroll", handleScroll);
      parent = next;
      programmaticScrollTop = null;
      parent.addEventListener("scroll", handleScroll, { passive: true });
      return true;
    };

    const capture = () => {
      syncParent();
      scrollHeight = getScrollHeight(parent);
      const currentScrollTop = getScrollTop(parent);
      atBottom =
        followTailCurrent && scrollHeight - currentScrollTop - getViewportHeight(parent) <= 48;
      const parentTop = getParentTop();
      const rows = node.querySelectorAll<HTMLElement>("[data-message-id]");
      anchor = undefined;
      if (rows.length > 20) {
        let lo = 0;
        let hi = rows.length - 1;
        let found: { row: HTMLElement; top: number } | null = null;
        while (lo <= hi) {
          const mid = (lo + hi) >> 1;
          const row = rows[mid]!;
          const rect = row.getBoundingClientRect();
          if (rect.bottom > parentTop) {
            found = { row, top: rect.top };
            hi = mid - 1;
          } else {
            lo = mid + 1;
          }
        }
        if (found) {
          const rowViewportTop = found.top - parentTop;
          anchor = {
            id: found.row.dataset.messageId!,
            element: found.row,
            viewportTop: rowViewportTop,
            contentTop: rowViewportTop + currentScrollTop,
          };
          return Number(found.row.parentElement?.dataset.listIndex);
        }
        return undefined;
      }
      for (const row of rows) {
        const rect = row.getBoundingClientRect();
        if (rect.bottom > parentTop) {
          const rowViewportTop = rect.top - parentTop;
          anchor = {
            id: row.dataset.messageId!,
            element: row,
            viewportTop: rowViewportTop,
            contentTop: rowViewportTop + currentScrollTop,
          };
          return Number(row.parentElement?.dataset.listIndex);
        }
      }
    };

    const flushCapture = () => {
      if (captureFrame) {
        cancelAnimationFrame(captureFrame);
        captureFrame = 0;
      }
      return capture();
    };

    const scheduleCapture = () => {
      if (captureFrame) return;
      captureFrame = requestAnimationFrame(() => {
        captureFrame = 0;
        capture();
      });
    };

    const scrollTo = (top: number) => {
      const clamped = Math.max(
        0,
        Math.min(top, Math.max(0, scrollHeight - getViewportHeight(parent))),
      );
      if (Math.abs(getScrollTop(parent) - clamped) <= 1) return false;
      programmaticScrollTop = clamped;
      scrollParentTo(parent, clamped);
      return true;
    };

    const findAnchorElement = (id: string, cached: HTMLElement): HTMLElement | null => {
      if (cached.isConnected && cached.dataset.messageId === id) return cached;
      const rows = node.querySelectorAll<HTMLElement>("[data-message-id]");
      for (const row of rows) {
        if (row.dataset.messageId === id) return row;
      }
      return null;
    };

    const restore = () => {
      if (syncParent()) {
        capture();
        return;
      }
      const previousScrollHeight = scrollHeight;
      const currentScrollTop = getScrollTop(parent);
      const viewportHeight = getViewportHeight(parent);
      const hadPendingScroll = captureFrame !== 0;
      if (hadPendingScroll) {
        cancelAnimationFrame(captureFrame);
        captureFrame = 0;
        atBottom =
          followTailCurrent && previousScrollHeight - currentScrollTop - viewportHeight <= 48;
      }
      scrollHeight = getScrollHeight(parent);
      let didScroll = false;
      let anchorValid = false;
      if (atBottom && followTailCurrent) {
        const bottom = Math.max(0, scrollHeight - viewportHeight);
        if (Math.abs(currentScrollTop - bottom) > 1) didScroll = scrollTo(bottom);
      } else if (anchor) {
        const anchorRow = findAnchorElement(anchor.id, anchor.element);
        if (anchorRow) {
          anchorValid = true;
          anchor.element = anchorRow;
          const parentTop = getParentTop();
          const rowViewportTop = anchorRow.getBoundingClientRect().top - parentTop;
          const delta = hadPendingScroll
            ? rowViewportTop + currentScrollTop - anchor.contentTop
            : rowViewportTop - anchor.viewportTop;
          if (Math.abs(delta) > 1) {
            didScroll = scrollTo(currentScrollTop + delta);
          }
          if (!didScroll && !hadPendingScroll) {
            anchor.viewportTop = rowViewportTop;
            anchor.contentTop = rowViewportTop + currentScrollTop;
          }
        }
      }
      if (didScroll || !anchorValid || (atBottom && followTailCurrent)) {
        capture();
      } else if (hadPendingScroll) {
        scheduleCapture();
      }
    };

    const handleScroll = () => {
      if (programmaticScrollTop !== null) {
        const isProgrammatic = Math.abs(getScrollTop(parent) - programmaticScrollTop) <= 1;
        programmaticScrollTop = null;
        if (isProgrammatic) return;
      }
      scheduleCapture();
    };

    const handleResize = () => {
      if (syncParent(true)) capture();
    };

    restoreFn = restore;
    captureFn = flushCapture;
    parent.addEventListener("scroll", handleScroll, { passive: true });
    window.addEventListener("resize", handleResize);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(restore);
    observer?.observe(node);
    return () => {
      if (captureFrame) cancelAnimationFrame(captureFrame);
      parent.removeEventListener("scroll", handleScroll);
      window.removeEventListener("resize", handleResize);
      observer?.disconnect();
      restoreFn = () => {};
      captureFn = () => undefined;
    };
  });

  createEffect(
    () => ({
      node: containerEl(),
      content: content(),
      followTail: followTail(),
      layoutVersion: layoutVersion(),
    }),
    (next, prev) => {
      if (!next.node) return;
      if (prev?.node !== next.node) {
        followTailCurrent = next.followTail;
        captureFn();
        return;
      }
      restoreFn();
      followTailCurrent = next.followTail;
    },
  );

  return { containerRef, captureAnchor };
}
