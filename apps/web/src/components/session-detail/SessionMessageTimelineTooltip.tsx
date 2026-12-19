import { Tooltip, type TooltipHandle } from "../ui/tooltip";
import type { SessionTimelineEntry } from "./timeline";

export function getTimelineTooltipId(entryId: string): string {
  return `timeline-tooltip-${entryId}`;
}

export function SessionMessageTimelineTooltip({
  handle,
  openEntryId,
  onOpenEntryIdChange,
}: {
  handle: TooltipHandle<SessionTimelineEntry>;
  openEntryId: string | null;
  onOpenEntryIdChange: (entryId: string | null) => void;
}) {
  return (
    <Tooltip.Root
      handle={handle}
      onOpenChange={(nextOpen, eventDetails) => {
        if (nextOpen) {
          const entryId = eventDetails.trigger?.getAttribute("data-timeline-entry-id") ?? null;
          onOpenEntryIdChange(entryId);
        } else {
          onOpenEntryIdChange(null);
        }
      }}
    >
      {({ payload }) =>
        payload && openEntryId === payload.id ? (
          <Tooltip.Portal>
            <Tooltip.Positioner side="bottom" sideOffset={8} collisionPadding={8} className="z-50">
              <Tooltip.Popup
                id={getTimelineTooltipId(payload.id)}
                className="t-tt session-timeline-floating-tooltip console-mono text-[11px]"
              >
                {payload.tooltip}
              </Tooltip.Popup>
            </Tooltip.Positioner>
          </Tooltip.Portal>
        ) : null
      }
    </Tooltip.Root>
  );
}
