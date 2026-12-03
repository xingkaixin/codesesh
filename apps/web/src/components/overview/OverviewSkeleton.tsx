/**
 * Loading placeholder. Mirrors the real grid's box model so that loading → ready
 * swaps content without moving anything.
 */
import { Panel } from "../ui/panel";

function Bar({ className }: { className: string }) {
  return <span className={`skeleton-shimmer block rounded-sm ${className}`} />;
}

function CardSkeleton({ bodyClassName }: { bodyClassName: string }) {
  return (
    <Panel>
      <div className="flex min-h-12 items-center border-b border-[var(--console-border)] px-[18px]">
        <Bar className="h-[14px] w-28" />
      </div>
      <div className="p-[18px]">
        <Bar className={bodyClassName} />
      </div>
    </Panel>
  );
}

export function OverviewProjectKpisSkeleton() {
  return (
    <div
      aria-hidden
      className="grid grid-cols-2 gap-2.5 sm:grid-cols-[repeat(auto-fit,minmax(170px,1fr))] sm:gap-3"
    >
      {[0, 1, 2, 3, 4].map((slot) => (
        <div
          key={slot}
          className={`flex min-w-0 flex-col gap-1.5 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2.5 shadow-[var(--shadow-raised)] sm:px-4 sm:py-3.5 ${
            slot === 4 ? "col-span-2 sm:col-span-1" : ""
          }`}
        >
          <Bar className="h-3 w-16" />
          <Bar className="h-7 w-24" />
          <Bar className="h-3 w-20" />
        </div>
      ))}
    </div>
  );
}

export function OverviewChartsSkeleton() {
  return (
    <>
      <CardSkeleton bodyClassName="h-[300px] w-full" />

      <div className="grid gap-4 lg:grid-cols-2">
        <CardSkeleton bodyClassName="h-[300px] w-full" />
        <CardSkeleton bodyClassName="h-[300px] w-full" />
      </div>

      <CardSkeleton bodyClassName="h-[300px] w-full" />
    </>
  );
}

export function OverviewSkeleton({ embedded = false }: { embedded?: boolean }) {
  return (
    <div
      className={embedded ? "flex flex-col gap-5" : "mx-auto flex w-full max-w-6xl flex-col gap-5"}
      aria-hidden
      data-testid="overview-skeleton"
    >
      {!embedded ? (
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="space-y-1.5">
            <Bar className="h-6 w-36" />
            <Bar className="h-3.5 w-52" />
          </div>
          <div className="flex items-center gap-2">
            <Bar className="h-8 w-32" />
          </div>
        </div>
      ) : null}

      <Panel className="overflow-hidden">
        <div className="grid md:grid-cols-3">
          {[0, 1, 2].map((slot) => (
            <div
              key={slot}
              className={
                slot > 0
                  ? "border-t border-[var(--console-border)] px-6 pt-5 pb-4 md:border-t-0 md:border-l"
                  : "px-6 pt-5 pb-4"
              }
            >
              <Bar className="h-3 w-16" />
              <Bar className="mt-2.5 h-9 w-32" />
              <Bar className="mt-2 h-3 w-24" />
              <Bar className="mt-3 h-[58px] w-full" />
            </div>
          ))}
        </div>
        <div className="border-t border-[var(--console-border)] px-6 py-4">
          <Bar className="h-3.5 w-28" />
          <Bar className="mt-3 h-3.5 w-full" />
          <Bar className="mt-3 h-10 w-full" />
        </div>
      </Panel>

      <OverviewChartsSkeleton />
    </div>
  );
}
