import { Show, children, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { ErrorBoundary } from "../ErrorBoundary";
import { RenderProfiler } from "../RenderProfiler";
import { ScrollArea } from "../ui/scroll-area";
import { MainScrollTrackProvider, type MainScrollTrackConfig } from "./MainScrollTrackContext";

export function AppMainContent(props: {
  locationPath: string;
  mode: string;
  searchActive: boolean;
  sessionCount: number;
  intro?: JSX.Element;
  children: JSX.Element;
}): JSX.Element {
  const [trackConfig, setTrackConfig] = createSignal<MainScrollTrackConfig>({});
  const handleTrackConfigChange = (next: MainScrollTrackConfig) => {
    setTrackConfig((prev) =>
      prev.renderTrackOverlay === next.renderTrackOverlay &&
      prev.resolveGroupLabel === next.resolveGroupLabel
        ? prev
        : next,
    );
  };
  const resolvedIntro = children(() => props.intro);
  const hasIntro = () =>
    resolvedIntro.toArray().some((item) => item != null && typeof item !== "boolean");

  return (
    <ScrollArea
      as="section"
      class="flex-1 min-[1025px]:min-h-0"
      viewportClassName="pt-4 pr-[max(0.875rem,env(safe-area-inset-right,0px))] pb-[calc(6.5rem+var(--floating-notices-height,0px)+env(safe-area-inset-bottom,0px))] pl-[max(0.875rem,env(safe-area-inset-left,0px))] min-[1025px]:overflow-y-auto min-[1025px]:px-6 min-[1025px]:pt-5 min-[1025px]:pb-[calc(1.75rem+var(--floating-notices-height,0px))]"
      renderTrackOverlay={trackConfig().renderTrackOverlay}
      resolveGroupLabel={trackConfig().resolveGroupLabel}
    >
      <Show when={hasIntro()}>
        <div class="mb-5 flex flex-col gap-4 empty:hidden">{resolvedIntro()}</div>
      </Show>
      <MainScrollTrackProvider onChange={handleTrackConfigChange}>
        <ErrorBoundary resetKey={props.locationPath}>
          <RenderProfiler
            id="MainContent"
            detail={{ mode: props.mode, search: props.searchActive, sessions: props.sessionCount }}
          >
            {props.children}
          </RenderProfiler>
        </ErrorBoundary>
      </MainScrollTrackProvider>
    </ScrollArea>
  );
}
