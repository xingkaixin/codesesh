import { createContext, createEffect, createSignal, useContext, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";

type AnchorListener = (
  anchorId: string,
  element: HTMLElement | null,
  previous: HTMLElement | undefined,
) => void;

export interface TimelineAnchorRegistry {
  get: (anchorId: string) => HTMLElement | undefined;
  entries: () => IterableIterator<[string, HTMLElement]>;
  register: (anchorId: string, element: HTMLElement | null) => void;
  subscribe: (listener: AnchorListener) => () => void;
}

export function createTimelineAnchorRegistry(): TimelineAnchorRegistry {
  const anchors = new Map<string, HTMLElement>();
  const listeners = new Set<AnchorListener>();

  return {
    get: (anchorId) => anchors.get(anchorId),
    entries: () => anchors.entries(),
    register: (anchorId, element) => {
      const previous = anchors.get(anchorId);
      if (previous === element || (!previous && !element)) return;
      if (element) anchors.set(anchorId, element);
      else anchors.delete(anchorId);
      listeners.forEach((listener) => listener(anchorId, element, previous));
    },
    subscribe: (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

const TimelineAnchorRegistryContext = createContext<Accessor<TimelineAnchorRegistry> | null>(null);

export function TimelineAnchorRegistryProvider(props: {
  registry: TimelineAnchorRegistry;
  children: JSX.Element;
}): JSX.Element {
  return (
    <TimelineAnchorRegistryContext value={() => props.registry}>
      {props.children}
    </TimelineAnchorRegistryContext>
  );
}

export function useTimelineAnchorRef(
  anchorId?: Accessor<string | undefined> | string,
): (element: HTMLElement) => void {
  const registryAccessor = useContext(TimelineAnchorRegistryContext);
  const readAnchorId = () => (typeof anchorId === "function" ? anchorId() : anchorId);
  const [elementSignal, setElementSignal] = createSignal<HTMLElement | null>(null, {
    ownedWrite: true,
  });

  createEffect(
    () => ({
      registry: registryAccessor?.() ?? null,
      id: readAnchorId(),
      element: elementSignal(),
    }),
    ({ registry, id, element }) => {
      if (!registry || !id || !element) return;
      registry.register(id, element);
      return () => {
        if (registry.get(id) === element) {
          registry.register(id, null);
        }
      };
    },
  );

  return (element: HTMLElement) => {
    setElementSignal(element);
  };
}
