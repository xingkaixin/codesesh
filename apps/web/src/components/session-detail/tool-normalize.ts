import { t } from "../../i18n/translate";
/**
 * Tool / message text normalization and the shared NormalizedToolState type.
 *
 * Leaf helpers (escapeRegExp, parseInputCandidate, compactText, toRecord,
 * toPlainText, toStringValue, parseJsonText) live
 * in ./utils and are re-exported here for convenience.
 */
import type { LoaderCircle } from "../ui/icons";
import type { Message, ToolPart } from "@codesesh/contract";
import type { ToolOutputContent } from "../tool-output/types";
import type { ToolDetailItem } from "./codex-tool";
import { inlineImageSource, resolveLocalMediaSource } from "../../lib/local-media-policy";
import { compactText, parseInputCandidate, toPlainText, toRecord, toStringValue } from "./utils";

export type ToolStatus = "unknown" | "running" | "completed" | "error";

export interface NormalizedToolState {
  status: ToolStatus;
  inputValue: unknown;
  outputValue: unknown;
  errorValue: unknown;
  metadataValue: unknown;
  inputText: string;
  command: string;
}

export interface ToolStrategyOptions {
  includeOutput?: boolean;
}

export interface ToolDisplayStrategy {
  Icon: typeof LoaderCircle;
  title: string;
  secondaryText?: string;
  details: ToolDetailItem[];
  expandable: boolean;
  showInputPreview: boolean;
  contentLabel?: string;
  outputContent: ToolOutputContent;
  rawOutput?: unknown;
}

function toSafeImageSource(part: Record<string, unknown>) {
  const inline = inlineImageSource(toPlainText(part.mime_type), toPlainText(part.data));
  if (inline) return inline;
  return resolveLocalMediaSource(toPlainText(part.url)) ?? "";
}

export function extractToolMedia(value: unknown) {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item, index) => {
    const record = toRecord(item);
    if (record.type !== "image") return [];
    const src = toSafeImageSource(record);
    if (!src) return [];
    return [{ src, alt: t("Tool output image {0}", [index + 1]) }];
  });
}

export function buildSemanticOutputContent(value: unknown): ToolOutputContent | null {
  const media = extractToolMedia(value);
  if (media.length > 0) {
    const text = joinToolText(value, false);
    return { kind: "media", items: media, text: text || undefined };
  }

  const parsed =
    typeof value === "string" && value.trim() ? parseInputCandidate(value.trim()) : value;
  if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
    const items = Object.entries(parsed as Record<string, unknown>).map(([label, itemValue]) => ({
      label,
      value: itemValue,
    }));
    return items.length > 0 ? { kind: "property-list", items } : null;
  }

  return null;
}

export function toDisplayText(value: unknown) {
  if (value == null) return "";

  if (typeof value === "string") {
    const text = value.trim();
    if (!text) return "";
    try {
      const parsed = JSON.parse(text) as unknown;
      return JSON.stringify(parsed, null, 2);
    } catch {
      return value;
    }
  }

  try {
    return JSON.stringify(value, null, 2);
  } catch {
    if (typeof value === "number" || typeof value === "bigint" || typeof value === "boolean") {
      return `${value}`;
    }
    if (typeof value === "symbol") {
      return value.description ? `Symbol(${value.description})` : "Symbol";
    }
    if (typeof value === "function") return "[Function]";
    return "[Unserializable value]";
  }
}

export { compactText, parseInputCandidate, toPlainText, toRecord, toStringValue };

export function extractToolTextSegments(value: unknown): string[] {
  if (typeof value === "string") return [value];
  if (Array.isArray(value)) return value.flatMap((item) => extractToolTextSegments(item));
  if (value && typeof value === "object") {
    const record = value as Record<string, unknown>;
    if (typeof record.text === "string") return [record.text];
    if (record.content !== undefined) return extractToolTextSegments(record.content);
  }
  return [];
}

export function stripSystemTag(text: string) {
  return text
    .replace(/^<system>/i, "")
    .replace(/<\/system>$/i, "")
    .trim();
}

export function joinToolText(value: unknown, includeSystem = true) {
  const segments = extractToolTextSegments(value)
    .map((segment) => segment.trim())
    .filter((segment) => {
      if (includeSystem) return Boolean(segment);
      return Boolean(segment) && !/^<system>[\s\S]*<\/system>$/i.test(segment);
    });

  if (segments.length === 0) return "";

  return segments
    .map((segment) =>
      includeSystem && /^<system>[\s\S]*<\/system>$/i.test(segment)
        ? stripSystemTag(segment)
        : segment,
    )
    .join("\n");
}

export function extractCommand(inputValue: unknown) {
  const parsed = parseInputCandidate(inputValue);
  if (parsed && typeof parsed === "object") {
    const input = parsed as { cmd?: unknown; command?: unknown };
    if (typeof input.cmd === "string") return input.cmd;
    if (typeof input.command === "string") return input.command;
  }
  return "";
}

export function cleanToolTitle(value: string) {
  const trimmed = value.trim();
  if (!trimmed) return "";
  return trimmed.replace(/^tool:\s*/i, "").replace(/^\.+(?=\w)/, "");
}

export function normalizeToolLabel(part: ToolPart) {
  if (part.title?.trim()) {
    return cleanToolTitle(part.title);
  }
  if (part.tool.trim()) return cleanToolTitle(part.tool);
  return "tool";
}

export function normalizeToolName(part: ToolPart) {
  return normalizeToolLabel(part).trim().toLowerCase();
}

export function getToolTitle(tool: ToolPart, fallback = t("Tool")) {
  return cleanToolTitle(toPlainText(tool.title)) || toPlainText(tool.tool) || fallback;
}

export function formatToolOutput(value: unknown) {
  const structuredText = joinToolText(value);
  const text = structuredText || toDisplayText(value);
  return text || t("No output captured.");
}

export function getOutputOrErrorText(state: NormalizedToolState) {
  const outputText = formatToolOutput(state.outputValue);
  if (outputText !== t("No output captured.")) return outputText;
  const errorText = formatToolOutput(state.errorValue);
  if (errorText !== t("No output captured.")) return errorText;
  return t("No output captured.");
}

// ---------------------------------------------------------------------------
// Tool state normalization
// ---------------------------------------------------------------------------

export function formatBoundedInputPreview(value: unknown, maxChars = 140): string {
  if (value == null) return "";
  if (typeof value === "string") {
    const trimmed = value.trim();
    if (!trimmed) return "";
    return trimmed.length <= maxChars ? trimmed : trimmed.slice(0, maxChars);
  }
  if (typeof value === "number" || typeof value === "bigint" || typeof value === "boolean") {
    return `${value}`;
  }
  let out = "";
  const append = (chunk: string): boolean => {
    out += chunk;
    return out.length >= maxChars;
  };
  const visit = (node: unknown, depth: number): boolean => {
    if (out.length >= maxChars) return true;
    if (node == null) return append("null");
    if (typeof node === "string") {
      const slice = node.length > maxChars ? node.slice(0, maxChars) : node;
      return append(JSON.stringify(slice));
    }
    if (typeof node === "number" || typeof node === "boolean") {
      return append(String(node));
    }
    if (depth >= 4) return append("...");
    if (Array.isArray(node)) {
      if (node.length === 0) return append("[]");
      if (append("[")) return true;
      for (let i = 0; i < node.length; i += 1) {
        if (i > 0 && append(", ")) return true;
        if (visit(node[i], depth + 1)) return true;
      }
      return append("]");
    }
    if (typeof node === "object") {
      const entries = Object.entries(node as Record<string, unknown>);
      if (entries.length === 0) return append("{}");
      if (append("{ ")) return true;
      for (let i = 0; i < entries.length; i += 1) {
        const [k, v] = entries[i]!;
        if (i > 0 && append(", ")) return true;
        if (append(`${JSON.stringify(k)}: `)) return true;
        if (visit(v, depth + 1)) return true;
      }
      return append(" }");
    }
    return append(String(node));
  };
  visit(value, 0);
  return out;
}

export function normalizeToolState(part: ToolPart): NormalizedToolState {
  const { status, input, output, error, metadata } = part.state;
  const outputValue = output ?? "";
  const errorValue = error ?? "";
  const inputValue = parseInputCandidate(input ?? {});
  const metadataValue = metadata ?? {};
  const command = extractCommand(inputValue);
  let cachedInputText: string | undefined;

  return {
    status,
    command,
    inputValue,
    outputValue,
    errorValue,
    metadataValue,
    get inputText() {
      if (cachedInputText === undefined) {
        cachedInputText = toDisplayText(inputValue);
      }
      return cachedInputText;
    },
  };
}

// ---------------------------------------------------------------------------
// Message normalization
// ---------------------------------------------------------------------------

export function getAssistantDisplayLabel(msg: Message) {
  const nickname = compactText(msg.nickname);
  if (msg.role === "assistant" && nickname) return t("AGENT ({0})", [nickname]);
  if (msg.role === "user") return t("USER");
  if (msg.role === "tool") return t("TOOL");
  return t("AGENT");
}

export function normalizeMessagesForDisplay(messages: Message[], sessionAgentKey: string) {
  if (sessionAgentKey.toLowerCase() !== "cursor") return messages;

  const normalized: Message[] = [];
  for (const msg of messages) {
    if (msg.role !== "tool") {
      normalized.push({ ...msg, parts: [...msg.parts] });
      continue;
    }
    const previous = normalized.at(-1);
    if (previous?.role === "assistant") {
      previous.parts.push(...msg.parts);
      continue;
    }
    normalized.push({ ...msg, parts: [...msg.parts] });
  }
  return normalized;
}
