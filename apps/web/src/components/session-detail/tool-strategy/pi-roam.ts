import { t } from "../../../i18n/translate";
import type { ToolPart } from "@codesesh/contract";
import type { DiffBlock, PropertyItem, ToolOutputContent } from "../../tool-output/types";
import {
  BookOpenText,
  Bot,
  FilePenLine,
  Folder,
  PanelsTopLeft,
  Plug,
  SquareTerminal,
} from "../../ui/icons";
import type { ToolDetailItem } from "../codex-tool";
import { getDisplayPath } from "../path-extract";
import {
  type NormalizedToolState,
  type ToolDisplayStrategy,
  type ToolStrategyOptions,
  buildSemanticOutputContent,
  getOutputOrErrorText,
  toDisplayText,
  toPlainText,
  toRecord,
  toStringValue,
} from "../tool-normalize";
import { EMPTY_TOOL_OUTPUT } from "./shared";

function hasCapturedOutput(state: NormalizedToolState): boolean {
  return getOutputOrErrorText(state) !== t("No output captured.");
}

function formatByteSize(bytes: number): string {
  if (bytes < 1024) return t("{0} bytes", [bytes]);
  return `${(bytes / 1024).toFixed(1)} KB`;
}

function compactScalar(value: unknown): string | null {
  if (typeof value === "string") {
    const trimmed = value.replace(/\s+/g, " ").trim();
    if (!trimmed) return null;
    return trimmed.length > 28 ? `${trimmed.slice(0, 27)}…` : trimmed;
  }
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return null;
}

function summarizeWidgetPayload(value: unknown): string {
  if (value == null) return "";
  if (typeof value === "string") return compactScalar(value) ?? "";
  if (Array.isArray(value)) return value.length > 0 ? `${value.length} items` : "";
  if (typeof value !== "object") return compactScalar(value) ?? "";

  const entries = Object.entries(value as Record<string, unknown>);
  const snippets: string[] = [];
  for (const [key, item] of entries) {
    if (snippets.length >= 2) break;
    const scalar = compactScalar(item);
    if (scalar != null) {
      snippets.push(`${key}: ${scalar}`);
      continue;
    }
    if (Array.isArray(item) && item.length > 0) {
      const tail = compactScalar(item.at(-1));
      if (tail != null) {
        snippets.push(
          item.length === 1 ? `${key}: ${tail}` : `${key} (${item.length}): …, ${tail}`,
        );
      } else {
        snippets.push(`${key} (${item.length})`);
      }
    }
  }
  return snippets.join(" · ");
}

interface FormattedDeltaOp {
  path: string;
  summary: string;
  value: unknown;
}

function formatDeltaOps(ops: unknown): FormattedDeltaOp[] {
  if (!Array.isArray(ops)) return [];
  const formatted: FormattedDeltaOp[] = [];
  for (const rawOp of ops) {
    if (!Array.isArray(rawOp) || rawOp.length < 2) continue;
    const verb = toPlainText(rawOp[0]);
    const pathSegments = Array.isArray(rawOp[1])
      ? rawOp[1].map((segment) => String(segment)).filter(Boolean)
      : [];
    const path = pathSegments.join(".") || "(root)";
    if (verb === "s") {
      const val = rawOp[2];
      const scalar = compactScalar(val);
      formatted.push({
        path,
        summary: `${path} = ${scalar ?? toDisplayText(val)}`,
        value: val,
      });
    } else if (verb === "d") {
      formatted.push({ path, summary: `delete ${path}`, value: "(deleted)" });
    } else if (verb === "a") {
      const val = rawOp[2];
      formatted.push({ path, summary: `${path} += ${compactScalar(val) ?? ""}`, value: val });
    } else if (verb === "t") {
      const val = rawOp[2];
      formatted.push({ path, summary: `trim ${path}`, value: val });
    } else {
      formatted.push({ path, summary: `${verb} ${path}`, value: rawOp.slice(2) });
    }
  }
  return formatted;
}

function buildWidgetEditDiffBlocks(edits: unknown, label: string): DiffBlock[] {
  if (!Array.isArray(edits) || edits.length === 0) return [];
  const lines: DiffBlock["lines"] = [];
  for (const raw of edits) {
    const edit = toRecord(raw);
    const oldText = toStringValue(edit.old);
    const newText = toStringValue(edit.new);
    if (!oldText && !newText) continue;
    if (lines.length > 0) lines.push({ type: "context", text: "…" });
    for (const line of oldText.split("\n")) {
      if (oldText) lines.push({ type: "remove", text: line });
    }
    for (const line of newText.split("\n")) {
      if (newText) lines.push({ type: "add", text: line });
    }
  }
  return lines.length > 0 ? [{ label, lines }] : [];
}

function formatGenericPiTitle(toolKey: string): string {
  const rest = toolKey.slice("pi__".length);
  const segments = rest.split("__").filter(Boolean);
  if (segments.length >= 2) {
    const first = segments[0]!.replaceAll("_", " ");
    const last = segments.at(-1)!.replaceAll("_", " ");
    return `${first} · ${last}`;
  }
  return rest.replaceAll("_", " ");
}

export function buildPiRoamToolStrategy(
  tool: ToolPart,
  state: NormalizedToolState,
  defaultStrategy: ToolDisplayStrategy,
  baseDirectory?: string,
  options?: ToolStrategyOptions,
): ToolDisplayStrategy | null {
  const toolKey = tool.tool.toLowerCase();
  if (!toolKey.startsWith("pi__")) return null;

  const includeOutput = options?.includeOutput ?? true;
  const input = toRecord(state.inputValue);
  const metadata = toRecord(state.metadataValue);
  const outputCaptured = hasCapturedOutput(state);

  if (toolKey === "pi__html_widgets__send") {
    const name = toPlainText(input.name) || toPlainText(metadata.widgetName) || t("Widget");
    const version =
      typeof input.version === "number" && input.version > 0 ? `v${input.version}` : "";
    const payloadSummary = summarizeWidgetPayload(state.outputValue);
    const semanticOutput = includeOutput ? buildSemanticOutputContent(state.outputValue) : null;
    const outputContent: ToolOutputContent = !includeOutput
      ? EMPTY_TOOL_OUTPUT
      : (semanticOutput ?? {
          kind: "plain",
          text: getOutputOrErrorText(state),
          language: "json",
          isCode: true,
        });
    return {
      ...defaultStrategy,
      Icon: PanelsTopLeft,
      title: "widget · send",
      secondaryText: [name, version, payloadSummary].filter(Boolean).join(" · "),
      details: [
        { label: t("Widget"), value: name },
        version ? { label: t("Version"), value: version } : null,
      ].filter((item): item is ToolDetailItem => item != null),
      expandable: true,
      showInputPreview: false,
      contentLabel: t("Output"),
      outputContent,
    };
  }

  if (toolKey.startsWith("pi__html_widgets__widget__")) {
    const action = toolKey.slice("pi__html_widgets__widget__".length);
    const widgetName =
      toPlainText(metadata.widgetName) || toPlainText(input.name) || toPlainText(input.widget);
    const version =
      typeof metadata.version === "number" && metadata.version > 0
        ? `v${metadata.version}`
        : typeof input.version === "number" && input.version > 0
          ? `v${input.version}`
          : "";

    if (action === "make" || action === "write") {
      const html = toStringValue(metadata.html) || toStringValue(input.html);
      const htmlBytes = html ? new TextEncoder().encode(html).length : 0;
      return {
        ...defaultStrategy,
        Icon: PanelsTopLeft,
        title: `widget · ${action}`,
        secondaryText: [widgetName, version].filter(Boolean).join(" · ") || undefined,
        details: [
          widgetName ? { label: t("Widget"), value: widgetName } : null,
          version ? { label: t("Version"), value: version } : null,
          htmlBytes > 0 ? { label: t("Size"), value: formatByteSize(htmlBytes) } : null,
        ].filter((item): item is ToolDetailItem => item != null),
        expandable: Boolean(html) || outputCaptured,
        showInputPreview: false,
        contentLabel: html ? t("HTML") : t("Output"),
        outputContent: !includeOutput
          ? EMPTY_TOOL_OUTPUT
          : html
            ? { kind: "plain", text: html, language: "html", isCode: true }
            : { kind: "plain", text: getOutputOrErrorText(state), language: "text", isCode: false },
      };
    }

    if (action === "edit") {
      const html = toStringValue(metadata.html);
      const diffBlocks = includeOutput
        ? buildWidgetEditDiffBlocks(input.edits, widgetName || t("Widget"))
        : [];
      return {
        ...defaultStrategy,
        Icon: FilePenLine,
        title: "widget · edit",
        secondaryText: [widgetName, version].filter(Boolean).join(" · ") || undefined,
        details: [
          widgetName ? { label: t("Widget"), value: widgetName } : null,
          version ? { label: t("Version"), value: version } : null,
        ].filter((item): item is ToolDetailItem => item != null),
        expandable: Array.isArray(input.edits) || Boolean(html) || outputCaptured,
        showInputPreview: false,
        contentLabel: diffBlocks.length > 0 ? t("Changes") : html ? t("HTML") : t("Output"),
        outputContent: !includeOutput
          ? EMPTY_TOOL_OUTPUT
          : diffBlocks.length > 0
            ? { kind: "structured-diff", blocks: diffBlocks }
            : html
              ? { kind: "plain", text: html, language: "html", isCode: true }
              : {
                  kind: "plain",
                  text: getOutputOrErrorText(state),
                  language: "text",
                  isCode: false,
                },
      };
    }

    if (action === "change_state") {
      const ops = formatDeltaOps(input.ops);
      const opSummary = ops
        .slice(0, 2)
        .map((op) => op.summary)
        .join(", ");
      const moreOps = ops.length > 2 ? ` (+${ops.length - 2})` : "";
      const items: PropertyItem[] = ops.map((op) => ({ label: op.path, value: op.value }));
      return {
        ...defaultStrategy,
        Icon: PanelsTopLeft,
        title: "widget · state",
        secondaryText:
          [widgetName, opSummary ? `${opSummary}${moreOps}` : ""].filter(Boolean).join(" · ") ||
          undefined,
        details: widgetName ? [{ label: t("Widget"), value: widgetName }] : [],
        expandable: items.length > 0 || outputCaptured,
        showInputPreview: false,
        contentLabel: items.length > 0 ? t("Changes") : t("Output"),
        outputContent: !includeOutput
          ? EMPTY_TOOL_OUTPUT
          : items.length > 0
            ? { kind: "property-list", items }
            : { kind: "plain", text: getOutputOrErrorText(state), language: "text", isCode: false },
      };
    }

    if (action === "run") {
      const code = toStringValue(input.code);
      return {
        ...defaultStrategy,
        Icon: SquareTerminal,
        title: "widget · run",
        secondaryText: widgetName || undefined,
        details: [
          widgetName ? { label: t("Widget"), value: widgetName } : null,
          outputCaptured && code ? { label: t("Code"), value: code } : null,
        ].filter((item): item is ToolDetailItem => item != null),
        expandable: Boolean(code) || outputCaptured,
        showInputPreview: false,
        contentLabel: outputCaptured ? t("Output") : t("Code"),
        outputContent: !includeOutput
          ? EMPTY_TOOL_OUTPUT
          : outputCaptured
            ? { kind: "plain", text: getOutputOrErrorText(state), language: "text", isCode: false }
            : { kind: "plain", text: code, language: "javascript", isCode: true },
      };
    }

    return {
      ...defaultStrategy,
      Icon: PanelsTopLeft,
      title: action === "state" ? "widget · read state" : `widget · ${action.replaceAll("_", " ")}`,
      secondaryText: [widgetName, version].filter(Boolean).join(" · ") || undefined,
      details: widgetName ? [{ label: t("Widget"), value: widgetName }] : [],
      expandable: outputCaptured,
      showInputPreview: false,
      outputContent: includeOutput
        ? (buildSemanticOutputContent(state.outputValue) ?? {
            kind: "plain",
            text: getOutputOrErrorText(state),
            language: "text",
            isCode: false,
          })
        : EMPTY_TOOL_OUTPUT,
    };
  }

  if (toolKey.startsWith("pi__subagents__tools__")) {
    const action = toolKey.slice("pi__subagents__tools__".length);
    const target = toPlainText(input.name) || toPlainText(input.to);
    const context = toPlainText(input.context);
    const task = toStringValue(input.task) || toStringValue(input.message);
    return {
      ...defaultStrategy,
      Icon: Bot,
      title: `subagent · ${action.replaceAll("_", " ")}`,
      secondaryText: [target, context].filter(Boolean).join(" · ") || undefined,
      details: [
        target ? { label: t("Agent"), value: target } : null,
        context ? { label: t("Mode"), value: context } : null,
        task ? { label: t("Request"), value: task } : null,
      ].filter((item): item is ToolDetailItem => item != null),
      expandable: Boolean(task) || outputCaptured,
      showInputPreview: false,
      outputContent: includeOutput
        ? {
            kind: "plain",
            text: getOutputOrErrorText(state),
            language: "markdown",
            isCode: false,
          }
        : EMPTY_TOOL_OUTPUT,
    };
  }

  if (toolKey.startsWith("pi__things__workspace__")) {
    const action = toolKey.slice("pi__things__workspace__".length);
    const target =
      toPlainText(metadata.thingName) ||
      toPlainText(input.thing) ||
      toPlainText(input.kind) ||
      toPlainText(input.workspace);
    return {
      ...defaultStrategy,
      Icon: action === "open" ? PanelsTopLeft : Folder,
      title: `workspace · ${action.replaceAll("_", " ")}`,
      secondaryText: target || undefined,
      details: [],
      expandable: outputCaptured,
      showInputPreview: false,
      outputContent: includeOutput
        ? (buildSemanticOutputContent(state.outputValue) ?? {
            kind: "plain",
            text: getOutputOrErrorText(state),
            language: "text",
            isCode: false,
          })
        : EMPTY_TOOL_OUTPUT,
    };
  }

  if (toolKey.startsWith("pi__docs__tools__")) {
    const action = toolKey.slice("pi__docs__tools__".length);
    const doc = toPlainText(input.doc);
    const prefix = toPlainText(input.prefix);
    return {
      ...defaultStrategy,
      Icon: BookOpenText,
      title: `docs · ${action.replaceAll("_", " ")}`,
      secondaryText: doc || prefix || undefined,
      details: [
        doc ? { label: t("Document"), value: doc } : null,
        prefix ? { label: t("Prefix"), value: prefix } : null,
      ].filter((item): item is ToolDetailItem => item != null),
      expandable: outputCaptured,
      showInputPreview: false,
      outputContent: includeOutput
        ? { kind: "plain", text: getOutputOrErrorText(state), language: "markdown", isCode: false }
        : EMPTY_TOOL_OUTPUT,
    };
  }

  if (toolKey.startsWith("pi__control__plugins__")) {
    const action = toolKey.slice("pi__control__plugins__".length);
    const rawSource = toPlainText(input.source);
    const source = rawSource ? getDisplayPath(rawSource, baseDirectory) : "";
    const plugin = toPlainText(input.plugin);
    const turnOn = Array.isArray(input.turnOn)
      ? input.turnOn.map((item) => toPlainText(item)).filter(Boolean)
      : [];
    return {
      ...defaultStrategy,
      Icon: Plug,
      title: `plugins · ${action.replaceAll("_", " ")}`,
      secondaryText: [plugin || source, turnOn.join(", ")].filter(Boolean).join(" · ") || undefined,
      details: [
        source ? { label: t("Source"), value: source } : null,
        plugin ? { label: t("Plugin"), value: plugin } : null,
      ].filter((item): item is ToolDetailItem => item != null),
      expandable: outputCaptured,
      showInputPreview: false,
      outputContent: includeOutput
        ? (buildSemanticOutputContent(state.outputValue) ?? {
            kind: "plain",
            text: getOutputOrErrorText(state),
            language: "text",
            isCode: false,
          })
        : EMPTY_TOOL_OUTPUT,
    };
  }

  return {
    ...defaultStrategy,
    title: formatGenericPiTitle(toolKey),
    expandable: outputCaptured || Object.keys(input).length > 0,
  };
}
