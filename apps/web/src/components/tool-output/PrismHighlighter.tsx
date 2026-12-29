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
import type { Element as HastElement, ElementContent, RootContent } from "hast";
import type { JSX } from "@solidjs/web";
import { codeseshPrismTheme } from "../../styles/prism-theme";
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

function resolveTokenStyle(classes: readonly string[]): JSX.CSSProperties | undefined {
  let merged: JSX.CSSProperties | undefined;
  for (const cls of classes) {
    if (cls === "token") continue;
    const style = codeseshPrismTheme[cls];
    if (!style) continue;
    merged = merged ? { ...merged, ...style } : { ...style };
  }
  return merged;
}

function renderHastNode(node: RootContent | ElementContent): JSX.Element {
  if (node.type === "text") return node.value;
  if (node.type !== "element") return null;
  const el: HastElement = node;
  const rawClasses: unknown = el.properties?.className;
  const classes = Array.isArray(rawClasses)
    ? rawClasses.map(String)
    : typeof rawClasses === "string"
      ? rawClasses.split(/\s+/).filter(Boolean)
      : [];
  const style = resolveTokenStyle(classes);
  return (
    <span class={classes.length > 0 ? classes.join(" ") : undefined} style={style}>
      {el.children.map((child) => renderHastNode(child))}
    </span>
  );
}

export function PrismHighlighter(props: CodeHighlighterProps): JSX.Element {
  const highlighted = (): JSX.Element => {
    const lang = normalizeLanguage(props.language);
    if (!refractor.registered(lang)) return props.text;
    const root = refractor.highlight(props.text, lang);
    return root.children.map((child) => renderHastNode(child));
  };

  return (
    <pre
      class="console-mono m-0 overflow-x-auto whitespace-pre-wrap break-words"
      style={{
        ...codeseshPrismTheme['pre[class*="language-"]'],
        margin: 0,
        padding: "0.75rem",
        "border-radius": 0,
        background: "transparent",
        "white-space": "pre-wrap",
        "word-break": "break-word",
        ...CODE_METRICS,
      }}
    >
      <code
        class={`console-mono language-${normalizeLanguage(props.language)}`}
        style={{
          ...codeseshPrismTheme['code[class*="language-"]'],
          "white-space": "pre-wrap",
          "word-break": "break-word",
        }}
      >
        {highlighted()}
      </code>
    </pre>
  );
}
