import { createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useLocale } from "../../hooks/useLocale";
import { useScanStatus } from "../../hooks/useScanStatus";
import { t } from "../../i18n/translate";
import { formatScanStatusLabel, hasScanStatusIssue } from "../../lib/scan-format";

type AnnouncementState =
  | { kind: "none" }
  | { kind: "issue"; text: string | null }
  | { kind: "milestone"; milestone: string; text: string | null };

export function ScanStatusAnnouncement(props: {
  visible: boolean;
  issuesOnly: boolean;
}): JSX.Element {
  const locale = useLocale();
  const status = useScanStatus();

  const announcement = createMemo<AnnouncementState>(
    () => {
      const currentStatus = status();
      if (!props.visible || !currentStatus) return { kind: "none" };
      const label = formatScanStatusLabel(currentStatus, props.issuesOnly);
      const issueLabel = hasScanStatusIssue(currentStatus)
        ? (formatScanStatusLabel(currentStatus, true) ?? t("Some sources need attention"))
        : null;
      if (props.issuesOnly || (issueLabel !== null && (label === null || label === issueLabel))) {
        return { kind: "issue", text: issueLabel };
      }
      const milestone = [
        locale(),
        currentStatus.phase,
        currentStatus.scanningAgents[0],
        currentStatus.completedAgents.length,
        currentStatus.totalAgents,
        currentStatus.backfill.active,
        currentStatus.backfill.currentAgent,
        currentStatus.backfill.pendingAgents.length,
        currentStatus.backfill.failedAgents.length,
      ].join("|");
      return { kind: "milestone", milestone, text: label };
    },
    {
      // Keep the first label captured for each milestone so rapid backfill ticks do not spam aria-live.
      equals: (prev, next) => {
        if (prev.kind !== next.kind) return false;
        if (prev.kind === "none") return true;
        if (prev.kind === "issue" && next.kind === "issue") return prev.text === next.text;
        if (prev.kind === "milestone" && next.kind === "milestone") {
          return prev.milestone === next.milestone;
        }
        return false;
      },
    },
  );

  const text = () => {
    const current = announcement();
    return current.kind === "none" ? null : current.text;
  };

  return (
    <div class="sr-only" aria-live="polite" aria-atomic="true">
      {text()}
    </div>
  );
}
