import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { NativeSelect } from "../ui/native-select";
import { useNodes } from "../../hooks/useNodes";
import { t } from "../../i18n/translate";
import { nodeSessionCount } from "./node-status";

export function SourceFilter(props: {
  value?: string;
  onChange: (value?: string) => void;
}): JSX.Element {
  const nodes = useNodes();
  const visibleNodes = createMemo(() => {
    const data = nodes.data;
    if (!data) return [];
    return data.nodes.filter(
      (node) => !node.revoked || nodeSessionCount(node) > 0 || node.id === props.value,
    );
  });
  const showFilter = createMemo(() => {
    const data = nodes.data;
    if (!data) return false;
    const sourceCount = (data.local ? 1 : 0) + visibleNodes().length;
    return sourceCount > 1 || Boolean(props.value);
  });
  const hasKnownValue = createMemo(() => {
    const data = nodes.data;
    if (!props.value) return true;
    if (props.value === "local" && Boolean(data?.local)) return true;
    return visibleNodes().some((node) => node.id === props.value);
  });

  return (
    <Show when={showFilter()}>
      <NativeSelect
        aria-label={t("Source node")}
        class="h-7 rounded-lg border-[var(--console-border)] bg-[var(--console-bg)] py-0 pl-3 text-xs font-medium shadow-[var(--shadow-raised)]"
        value={props.value ?? ""}
        onChange={(event) => props.onChange(event.currentTarget.value || undefined)}
      >
        <option value="" selected={(props.value ?? "") === ""}>
          {t("All sources")}
        </option>
        <Show when={nodes.data?.local}>
          <option value="local" selected={props.value === "local"}>
            {t("Local source")}
          </option>
        </Show>
        <For each={visibleNodes()} keyed={(node) => node.id}>
          {(node) => (
            <option value={node().id} selected={props.value === node().id}>
              {node().name}
            </option>
          )}
        </For>
        <Show when={!hasKnownValue() && props.value ? props.value : undefined}>
          {(unknownValue) => (
            <option value={unknownValue()} selected>
              {unknownValue()}
            </option>
          )}
        </Show>
      </NativeSelect>
    </Show>
  );
}
