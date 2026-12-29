import { onCleanup } from "solid-js";
import { attachFluidHover } from "../lib/fluid-hover";

export function useFluidHover<T extends HTMLElement>(): (element: T | null | undefined) => void {
  let detach: (() => void) | undefined;
  let currentElement: T | null = null;

  onCleanup(() => {
    detach?.();
    detach = undefined;
    currentElement = null;
  });

  return (element: T | null | undefined) => {
    const next = element ?? null;
    if (next === currentElement) return;
    detach?.();
    detach = undefined;
    currentElement = next;
    if (next) {
      detach = attachFluidHover(next);
    }
  };
}
