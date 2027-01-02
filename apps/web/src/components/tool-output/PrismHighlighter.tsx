import { refractor } from "refractor/core";
import bash from "refractor/bash";
import c from "refractor/c";
import cpp from "refractor/cpp";
import csharp from "refractor/csharp";
import css from "refractor/css";
import docker from "refractor/docker";
import go from "refractor/go";
import ini from "refractor/ini";
import java from "refractor/java";
import javascript from "refractor/javascript";
import jsx from "refractor/jsx";
import json from "refractor/json";
import markdown from "refractor/markdown";
import markup from "refractor/markup";
import python from "refractor/python";
import rust from "refractor/rust";
import sql from "refractor/sql";
import toml from "refractor/toml";
import tsx from "refractor/tsx";
import typescript from "refractor/typescript";
import yaml from "refractor/yaml";
import { createMemo } from "solid-js";
import type { Element as HastElement, ElementContent, RootContent } from "hast";
import type { JSX } from "@solidjs/web";
import { CODE_METRICS } from "./code-metrics";
import type { CodeHighlighterProps } from "./CodeHighlighter";

for (const grammar of [
  bash,
  c,
  cpp,
  csharp,
  css,
  docker,
  go,
  ini,
  java,
  javascript,
  jsx,
  json,
  markdown,
  markup,
  python,
  rust,
  sql,
  toml,
  tsx,
  typescript,
  yaml,
]) {
  refractor.register(grammar);
}

const LANGUAGE_ALIASES: Record<string, string> = {
  "c++": "cpp",
  cc: "cpp",
  cs: "csharp",
  cxx: "cpp",
  dockerfile: "docker",
  h: "c",
  hpp: "cpp",
  html: "markup",
  js: "javascript",
  md: "markdown",
  py: "python",
  rs: "rust",
  sh: "bash",
  shell: "bash",
  svg: "markup",
  ts: "typescript",
  xml: "markup",
  yml: "yaml",
  zsh: "bash",
};

function normalizeLanguage(language: string): string {
  const lower = language.trim().toLowerCase();
  return LANGUAGE_ALIASES[lower] ?? lower;
}

function buildHastNode(node: RootContent | ElementContent): Node | null {
  if (node.type === "text") return document.createTextNode(node.value);
  if (node.type !== "element") return null;
  const el: HastElement = node;
  const span = document.createElement("span");
  const rawClasses: unknown = el.properties?.className;
  if (Array.isArray(rawClasses) && rawClasses.length > 0) {
    span.className = rawClasses.join(" ");
  } else if (typeof rawClasses === "string" && rawClasses.length > 0) {
    span.className = rawClasses;
  }
  for (let i = 0; i < el.children.length; i += 1) {
    const child = buildHastNode(el.children[i]!);
    if (child) span.appendChild(child);
  }
  return span;
}

export function PrismHighlighter(props: CodeHighlighterProps): JSX.Element {
  const lang = createMemo(() => normalizeLanguage(props.language));
  const highlighted = createMemo<JSX.Element>(() => {
    const language = lang();
    if (!refractor.registered(language)) return props.text;
    const root = refractor.highlight(props.text, language);
    if (typeof document === "undefined") return props.text;
    const nodes: Node[] = [];
    for (let i = 0; i < root.children.length; i += 1) {
      const built = buildHastNode(root.children[i]!);
      if (built) nodes.push(built);
    }
    return nodes;
  });

  return (
    <pre
      class="console-mono cs-prism-pre m-0 overflow-x-auto whitespace-pre-wrap break-words"
      style={CODE_METRICS}
    >
      <code class={`console-mono cs-prism-code language-${lang()}`}>{highlighted()}</code>
    </pre>
  );
}
