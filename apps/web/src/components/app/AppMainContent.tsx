import type { ReactNode } from "react";
import { cn } from "../../lib/utils";
import { ErrorBoundary } from "../ErrorBoundary";
import { RenderProfiler } from "../RenderProfiler";

export function AppMainContent({
  locationPath,
  mode,
  searchActive,
  sessionCount,
  hasFloatingNotices = false,
  intro,
  children,
}: {
  locationPath: string;
  mode: string;
  searchActive: boolean;
  sessionCount: number;
  hasFloatingNotices?: boolean;
  intro?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section
      className={cn(
        "console-scrollbar flex-1 pt-4 pr-[max(0.875rem,env(safe-area-inset-right,0px))] pl-[max(0.875rem,env(safe-area-inset-left,0px))] min-[1025px]:min-h-0 min-[1025px]:overflow-y-auto min-[1025px]:px-6 min-[1025px]:pt-5",
        hasFloatingNotices
          ? "pb-[calc(11.5rem+env(safe-area-inset-bottom,0px))] min-[1025px]:pb-24"
          : "pb-[calc(6.5rem+env(safe-area-inset-bottom,0px))] min-[1025px]:pb-7",
      )}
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
    </section>
  );
}
