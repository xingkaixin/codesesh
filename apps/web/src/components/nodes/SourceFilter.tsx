import { NativeSelect } from "../ui/native-select";
import { useNodes } from "../../hooks/useNodes";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { nodeSessionCount } from "./node-status";

export function SourceFilter({
  value,
  onChange,
}: {
  value?: string;
  onChange: (value?: string) => void;
}) {
  useLocale();
  const nodes = useNodes();
  if (!nodes.data) return null;
  const visibleNodes = nodes.data.nodes.filter(
    (node) => !node.revoked || nodeSessionCount(node) > 0 || node.id === value,
  );
  const sourceCount = (nodes.data.local ? 1 : 0) + visibleNodes.length;
  if (sourceCount <= 1 && !value) return null;
  const hasKnownValue =
    !value ||
    (value === "local" && Boolean(nodes.data.local)) ||
    visibleNodes.some((node) => node.id === value);
  return (
    <NativeSelect
      aria-label={t("Source node")}
      className="h-7 rounded-lg border-[var(--console-border)] bg-[var(--console-bg)] py-0 pl-3 text-xs font-medium shadow-[var(--shadow-raised)]"
      value={value ?? ""}
      onChange={(event) => onChange(event.target.value || undefined)}
    >
      <option value="">{t("All sources")}</option>
      {nodes.data.local && <option value="local">{t("Local source")}</option>}
      {visibleNodes.map((node) => (
        <option key={node.id} value={node.id}>
          {node.name}
        </option>
      ))}
      {!hasKnownValue && value ? <option value={value}>{value}</option> : null}
    </NativeSelect>
  );
}
