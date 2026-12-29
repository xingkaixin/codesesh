import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { AgentInfo, FileActivityKind } from "@codesesh/contract";
import { SMART_TAGS } from "@codesesh/contract";
import { useNodes } from "../../hooks/useNodes";
import type { SearchStateUpdater } from "../../hooks/useSessionSearch";
import { t } from "../../i18n/translate";
import { getProjectIdentityKey } from "../../lib/projects";
import { COST_RANGE_OPTIONS } from "../../lib/search";
import { AgentIcon } from "../AgentIcon";
import { SourceFilter } from "../nodes/SourceFilter";
import { Panel } from "../ui/panel";
import { ScrollFadeStrip } from "../ui/scroll-fade-strip";
import { FilterChip } from "./FilterChip";
import type { SearchFilterState, SearchProjectOption } from "./types";

export const SEARCH_TOOL_OPTIONS = ["apply_patch", "bash", "read", "edit", "grep"] as const;

export const FILE_ACTIVITY_OPTIONS: Array<{ kind: FileActivityKind; label: string }> = [
  { kind: "read", label: "Read" },
  { kind: "edit", label: "Edit" },
  { kind: "write", label: "Write" },
  { kind: "delete", label: "Delete" },
];

function FilterRow(props: {
  label: string;
  scroll?: boolean;
  activeKey?: string;
  children: JSX.Element;
}): JSX.Element {
  return (
    <div class="grid grid-cols-[64px_minmax(0,1fr)] items-start gap-x-3 gap-y-2">
      <span class="pt-[5px] text-[11px] text-[var(--console-muted)]">{props.label}</span>
      <Show
        when={props.scroll}
        fallback={<div class="flex flex-wrap gap-1.5">{props.children}</div>}
      >
        <ScrollFadeStrip fadeBg="var(--console-surface)" activeKey={props.activeKey}>
          {props.children}
        </ScrollFadeStrip>
      </Show>
    </div>
  );
}

export function SearchFilterBar(props: {
  id?: string;
  agents: AgentInfo[];
  projects: SearchProjectOption[];
  filters: SearchFilterState;
  onChangeFilters: (next: SearchStateUpdater<SearchFilterState>) => void;
}): JSX.Element {
  const nodes = useNodes();

  const activeCount = createMemo(() => Object.values(props.filters).filter(Boolean).length);
  const selectedProjectKey = createMemo(() =>
    props.filters.project ? getProjectIdentityKey(props.filters.project) : undefined,
  );
  const setFilter = <K extends keyof SearchFilterState>(key: K, value: SearchFilterState[K]) => {
    props.onChangeFilters((current) => ({
      ...current,
      [key]: current[key] === value ? undefined : value,
    }));
  };

  return (
    <Panel id={props.id} aria-label={t("Search filters")} class="overflow-hidden">
      <div class="flex flex-col gap-2.5 px-[18px] py-4">
        <Show when={nodes.data}>
          <FilterRow label={t("Source")}>
            <SourceFilter
              value={props.filters.sourceNodeId}
              onChange={(sourceNodeId) =>
                props.onChangeFilters((current) => ({ ...current, sourceNodeId }))
              }
            />
          </FilterRow>
        </Show>
        <FilterRow label={t("Project")} scroll activeKey={selectedProjectKey() ?? "__all__"}>
          <FilterChip
            active={!props.filters.project}
            onClick={() => props.onChangeFilters((current) => ({ ...current, project: undefined }))}
          >
            {t("All")}
          </FilterChip>
          <For each={props.projects}>
            {(project) => (
              <FilterChip
                active={selectedProjectKey() === project.key}
                mono
                onClick={() =>
                  props.onChangeFilters((current) => ({
                    ...current,
                    project:
                      selectedProjectKey() === project.key
                        ? undefined
                        : { kind: project.identityKind, key: project.identityKey },
                  }))
                }
              >
                {project.label}
                <Show when={project.showCount !== false}>
                  <span class="opacity-70">{project.count}</span>
                </Show>
              </FilterChip>
            )}
          </For>
        </FilterRow>
        <FilterRow label={t("Agent")}>
          <FilterChip
            active={!props.filters.agent}
            onClick={() => props.onChangeFilters((current) => ({ ...current, agent: undefined }))}
          >
            {t("All Agents")}
          </FilterChip>
          <For each={props.agents}>
            {(agent) => (
              <FilterChip
                active={props.filters.agent === agent.name}
                onClick={() => setFilter("agent", agent.name)}
              >
                <Show when={agent.icon}>
                  {(icon) => (
                    <AgentIcon
                      icon={icon()}
                      iconColored={agent.iconColored}
                      alt=""
                      class="size-3.5 shrink-0 object-contain"
                    />
                  )}
                </Show>
                {agent.displayName}
              </FilterChip>
            )}
          </For>
        </FilterRow>
        <FilterRow label={t("Tag")}>
          <For each={SMART_TAGS}>
            {(tag) => (
              <FilterChip active={props.filters.tag === tag} onClick={() => setFilter("tag", tag)}>
                {t(tag)}
              </FilterChip>
            )}
          </For>
        </FilterRow>
        <FilterRow label={t("Signal")}>
          <For each={SEARCH_TOOL_OPTIONS}>
            {(tool) => (
              <FilterChip
                active={props.filters.tool === tool}
                mono
                onClick={() => setFilter("tool", tool)}
              >
                tool:{tool}
              </FilterChip>
            )}
          </For>
        </FilterRow>
        <FilterRow label={t("File Activity")}>
          <For each={FILE_ACTIVITY_OPTIONS}>
            {(option) => (
              <FilterChip
                active={props.filters.fileKind === option.kind}
                onClick={() => setFilter("fileKind", option.kind)}
              >
                {t(option.label)}
              </FilterChip>
            )}
          </For>
        </FilterRow>
        <FilterRow label={t("Cost Range")}>
          <FilterChip
            active={!props.filters.costRange}
            onClick={() =>
              props.onChangeFilters((current) => ({ ...current, costRange: undefined }))
            }
          >
            {t("Any Cost")}
          </FilterChip>
          <For each={COST_RANGE_OPTIONS}>
            {(option) => (
              <FilterChip
                active={props.filters.costRange === option.id}
                onClick={() => setFilter("costRange", option.id)}
              >
                {t(option.label)}
              </FilterChip>
            )}
          </For>
        </FilterRow>
      </div>
      <div class="flex min-h-[49px] items-center justify-between gap-2 border-t border-[var(--console-border)] px-[18px] py-3">
        <span class="text-xs text-[var(--console-muted)] tabular-nums">
          {activeCount() > 0 ? t("{0} filters", [activeCount()]) : "\u00a0"}
        </span>
        <Show when={activeCount() > 0} fallback={<span aria-hidden="true" class="h-6" />}>
          <button
            type="button"
            onClick={() => props.onChangeFilters({})}
            class="inline-flex h-6 items-center rounded-md px-2 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            {t("Clear")}
          </button>
        </Show>
      </div>
    </Panel>
  );
}
