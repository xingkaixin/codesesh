/**
 * Visibility switch for sub-sessions on the project timeline. It only chooses
 * how children are shown — it never changes the parent's aggregates.
 */
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import type { SubSessionMode } from "../../lib/session-timeline";
import { SegmentedControl } from "../ui/segmented-control";

const MODE_OPTIONS = [
  { value: "collapsed", label: "Collapsed" },
  { value: "expanded", label: "Expand all" },
  { value: "hidden", label: "Hidden" },
] as const satisfies readonly { value: SubSessionMode; label: string }[];

export function SubSessionModeSwitch(props: {
  mode: SubSessionMode;
  onChange: (mode: SubSessionMode) => void;
}): JSX.Element {
  return (
    <div class="flex items-center gap-2">
      <span class="console-eyebrow">{t("Sub-sessions")}</span>
      <SegmentedControl
        options={MODE_OPTIONS.map((option) => ({ ...option, label: t(option.label) }))}
        value={props.mode}
        onChange={(next) => props.onChange(next)}
        size="sm"
        ariaLabel={t("Sub-session display")}
      />
    </div>
  );
}
