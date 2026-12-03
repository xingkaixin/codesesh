import { useLocale } from "../hooks/useLocale";

/**
 * Mirrors SessionDetail's hero, stats, timeline, and right-aligned 300px aside
 * at >=1280px so loading -> ready swaps in place without shifting content.
 */
const SKELETON_MESSAGES = [
  { id: "1", roleWidth: "w-14", timeWidth: "w-20", bodyWidths: ["w-full", "w-10/12", "w-7/12"] },
  { id: "2", roleWidth: "w-16", timeWidth: "w-24", bodyWidths: ["w-9/12", "w-7/12"] },
  {
    id: "3",
    roleWidth: "w-14",
    timeWidth: "w-16",
    bodyWidths: ["w-full", "w-11/12", "w-8/12", "w-5/12"],
  },
  { id: "4", roleWidth: "w-16", timeWidth: "w-20", bodyWidths: ["w-10/12", "w-8/12"] },
  { id: "5", roleWidth: "w-14", timeWidth: "w-24", bodyWidths: ["w-full", "w-10/12", "w-9/12"] },
];

const SKELETON_FILTER_ROWS = ["w-8/12", "w-7/12", "w-9/12", "w-6/12", "w-10/12", "w-7/12"];

function SkeletonBlock({ className }: { className: string }) {
  useLocale();

  return <div className={`skeleton-shimmer rounded-sm ${className}`} />;
}

export function SessionDetailSkeleton() {
  useLocale();

  return (
    <div aria-hidden className="mx-auto w-full max-w-[1440px] space-y-6 px-2 md:px-4">
      <div className="space-y-2 pb-1">
        <SkeletonBlock className="h-3 w-36" />
        <SkeletonBlock className="h-7 w-72 max-w-full" />
        <SkeletonBlock className="h-3.5 w-64 max-w-full" />
      </div>

      <div className="space-y-3">
        <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
          {[0, 1, 2, 3].map((slot) => (
            <div
              key={slot}
              className="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-4 py-3 shadow-[var(--shadow-raised)]"
            >
              <SkeletonBlock className="h-3 w-20" />
              <SkeletonBlock className="mt-2 h-6 w-24" />
              <SkeletonBlock className="mt-2 h-2.5 w-28" />
            </div>
          ))}
        </div>
        <div className="flex justify-end gap-2">
          <SkeletonBlock className="h-7 w-32" />
          <SkeletonBlock className="h-7 w-28" />
        </div>
      </div>

      <div className="grid gap-6 min-[1280px]:grid-cols-[minmax(0,1fr)_300px] min-[1280px]:items-start">
        <div className="flex min-w-0 flex-col gap-6 min-[1280px]:col-start-1 min-[1280px]:row-start-1">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <SkeletonBlock className="h-7 w-20 rounded-full" />
              <SkeletonBlock className="h-7 w-24 rounded-full" />
            </div>
            <div className="flex items-center gap-2">
              <SkeletonBlock className="h-7 w-28" />
              <SkeletonBlock className="h-7 w-24" />
            </div>
          </div>

          <div className="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-3 shadow-[var(--shadow-raised)]">
            <SkeletonBlock className="h-5 w-full" />
          </div>

          <div className="flex min-w-0 flex-col gap-8">
            {SKELETON_MESSAGES.map((item) => (
              <article
                key={item.id}
                className="w-full border-l-2 border-[var(--console-thread)] pl-4 pr-3 md:pr-5"
              >
                <div className="flex gap-4">
                  <div className="shrink-0 pt-1">
                    <div className="flex size-8 items-center justify-center rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)]">
                      <SkeletonBlock className="size-3.5" />
                    </div>
                  </div>
                  <div className="min-w-0 flex-1 space-y-3">
                    <div className="flex items-center gap-3">
                      <SkeletonBlock className={`${item.roleWidth} h-3`} />
                      <SkeletonBlock className={`${item.timeWidth} h-2.5`} />
                    </div>
                    <div className="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-4 shadow-[var(--shadow-raised)]">
                      <div className="space-y-2">
                        {item.bodyWidths.map((w) => (
                          <SkeletonBlock key={`${item.id}-${w}`} className={`${w} h-3`} />
                        ))}
                      </div>
                    </div>
                  </div>
                </div>
              </article>
            ))}
          </div>
        </div>

        <div className="hidden space-y-4 min-[1280px]:col-start-2 min-[1280px]:block">
          <div className="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
            <SkeletonBlock className="h-2.5 w-20" />
            <div className="mt-4 space-y-2.5">
              {SKELETON_FILTER_ROWS.map((width, index) => (
                <div key={`${index}-${width}`} className="flex items-center gap-2.5">
                  <SkeletonBlock className="size-3.5 shrink-0" />
                  <SkeletonBlock className={`h-3 ${width}`} />
                </div>
              ))}
            </div>
          </div>
          <div className="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
            <SkeletonBlock className="h-2.5 w-24" />
            <div className="mt-3 space-y-2">
              <SkeletonBlock className="h-7 w-full" />
              <SkeletonBlock className="h-7 w-11/12" />
              <SkeletonBlock className="h-7 w-10/12" />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
