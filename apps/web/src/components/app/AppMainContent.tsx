import type { ReactNode } from "react";
import { ErrorBoundary } from "../ErrorBoundary";
import { RenderProfiler } from "../RenderProfiler";
import { ScrollArea } from "../ui/scroll-area";

export function AppMainContent({
  locationPath,
  mode,
  searchActive,
  sessionCount,
  intro,
  children,
}: {
  locationPath: string;
  mode: string;
  searchActive: boolean;
  sessionCount: number;
  intro?: ReactNode;
  children: ReactNode;
}) {
  return (
    <ScrollArea
      as="section"
      className="flex-1 min-[1025px]:min-h-0"
      viewportClassName="pt-4 pr-[max(0.875rem,env(safe-area-inset-right,0px))] pb-[calc(6.5rem+var(--floating-notices-height,0px)+env(safe-area-inset-bottom,0px))] pl-[max(0.875rem,env(safe-area-inset-left,0px))] min-[1025px]:overflow-y-auto min-[1025px]:px-6 min-[1025px]:pt-5 min-[1025px]:pb-[calc(1.75rem+var(--floating-notices-height,0px))]"
    >
      {intro ? <div className="mb-5 flex flex-col gap-4 empty:hidden">{intro}</div> : null}
      <ErrorBoundary key={locationPath}>
        <RenderProfiler
          id="MainContent"
          detail={{ mode, search: searchActive, sessions: sessionCount }}
        >
          {children}
        </RenderProfiler>
      </ErrorBoundary>
    </ScrollArea>
  );
}
