import { Show, createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import { Dynamic, type JSX } from "@solidjs/web";
import type { Element as HastElement, ElementContent, Root as HastRoot, RootContent } from "hast";
import { unified } from "unified";
import remarkParse from "remark-parse";
import remarkGfm from "remark-gfm";
import remarkRehype from "remark-rehype";
import { t } from "../i18n/translate";
import { writeToClipboard } from "../lib/clipboard";
import {
  extractInlineImageDimensions,
  resolveLocalMediaSource,
  resolveSafeExternalLink,
} from "../lib/local-media-policy";
import { buildHighlightPattern, matchesHighlightPattern } from "../lib/search-highlight";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../lib/content-render-budget";
import { renderHighlightedText } from "./HighlightedText";
import { ProgressiveText } from "./ProgressiveContent";
import { CodeHighlighter } from "./tool-output/CodeHighlighter";
import { CODE_METRICS } from "./tool-output/code-metrics";
import { ArrowUpRight, Check, Copy } from "./ui/icons";
import { StableSwapLabel } from "./ui/stable-button-label";
import { StickyHorizontalScroll } from "./ui/scroll-area";

const PLAIN_CODE_LANGUAGES = new Set(["text", "plaintext", "txt"]);
const BLOCKED_TAGS = new Set(["script", "style", "iframe", "object", "embed"]);

interface MarkdownAstNode {
  type: string;
  position?: { end?: { offset?: number } };
  children?: MarkdownAstNode[];
}

function omitIncompleteDefinition(tree: MarkdownAstNode, lastLineStart: number): void {
  let parent = tree;
  while (parent.children) {
    const last = parent.children.at(-1);
    if (!last) break;
    if (last.type === "definition" && (last.position?.end?.offset ?? 0) > lastLineStart) {
      parent.children.pop();
      return;
    }
    parent = last;
  }
}

function extractHastText(nodes: readonly (RootContent | ElementContent)[]): string | null {
  let result = "";
  for (const node of nodes) {
    if (node.type === "text") {
      result += node.value;
    } else if (node.type === "element") {
      const inner = extractHastText(node.children);
      if (inner === null) return null;
      result += inner;
    } else {
      return null;
    }
  }
  return result;
}

function extractFencedCodeFromHast(
  preNode: HastElement,
): { code: string; language?: string } | null {
  const meaningful = preNode.children.filter(
    (child) => !(child.type === "text" && child.value === ""),
  );
  if (meaningful.length !== 1) return null;
  const only = meaningful[0];
  if (!only || only.type !== "element" || only.tagName !== "code") return null;
  const rawText = extractHastText(only.children);
  if (rawText === null) return null;
  const rawClass = only.properties?.className;
  const classStr = Array.isArray(rawClass)
    ? rawClass.join(" ")
    : typeof rawClass === "string"
      ? rawClass
      : "";
  const match = /\blanguage-([^\s]+)/.exec(classStr);
  return {
    code: rawText.replace(/\n$/, ""),
    language: match?.[1],
  };
}

function MarkdownCodeBlock(props: {
  code: string;
  complete: boolean;
  language?: string;
  highlightQuery?: string;
}): JSX.Element {
  const [copied, setCopied] = createSignal(false);

  createEffect(
    () => copied(),
    (isCopied) => {
      if (!isCopied) return;
      const timer = window.setTimeout(() => setCopied(false), 1_500);
      return () => window.clearTimeout(timer);
    },
  );

  const trimmedLanguage = () => props.language?.trim() || undefined;
  const useHighlighter = () => {
    const lang = trimmedLanguage();
    return props.complete && lang !== undefined && !PLAIN_CODE_LANGUAGES.has(lang.toLowerCase());
  };

  return (
    <div class="console-markdown-codeblock overflow-hidden rounded-md border border-[var(--console-border)] bg-[var(--console-surface-sunken)]">
      <div class="flex min-h-8 items-center justify-between gap-2 border-b border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3 py-1">
        <Show when={trimmedLanguage()} fallback={<span aria-hidden="true" />}>
          {(lang) => (
            <span class="console-mono truncate text-[11px] font-medium text-[var(--console-muted)]">
              {lang()}
            </span>
          )}
        </Show>
        <Show when={props.complete}>
          <button
            type="button"
            onClick={() => {
              void writeToClipboard(props.code).then((ok) => {
                if (ok) setCopied(true);
              });
            }}
            aria-label={copied() ? t("Code copied") : t("Copy code")}
            title={copied() ? t("Code copied") : t("Copy code")}
            class={`motion-hover motion-press inline-flex h-6 shrink-0 items-center gap-1 rounded-sm px-1.5 text-[11px] font-medium focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none ${
              copied()
                ? "text-[var(--positive)]"
                : "text-[var(--console-muted)] hover:bg-[var(--console-surface)] hover:text-[var(--console-text)]"
            }`}
          >
            <Show when={copied()} fallback={<Copy class="size-3" aria-hidden="true" />}>
              <Check class="size-3" aria-hidden="true" />
            </Show>
            <StableSwapLabel
              active={copied()}
              activeLabel={t("Copied")}
              inactiveLabel={t("Copy")}
            />
            <span class="sr-only" aria-live="polite">
              {copied() ? t("Code copied") : ""}
            </span>
          </button>
        </Show>
      </div>
      <StickyHorizontalScroll>
        <Show
          when={useHighlighter() ? trimmedLanguage() : undefined}
          fallback={
            <pre
              class="console-mono m-0 overflow-x-auto whitespace-pre-wrap break-words p-3 text-[var(--code-fg)]"
              style={{ background: "transparent", ...CODE_METRICS }}
            >
              <code class="console-mono">
                {renderHighlightedText(props.code, props.highlightQuery)}
              </code>
            </pre>
          }
        >
          {(lang) => (
            <CodeHighlighter
              language={lang()}
              text={props.code}
              highlightQuery={props.highlightQuery}
            />
          )}
        </Show>
      </StickyHorizontalScroll>
    </div>
  );
}

function parsePositiveDimension(value: unknown): number | undefined {
  if (typeof value === "number") return Number.isFinite(value) && value > 0 ? value : undefined;
  if (typeof value === "string") {
    const parsed = Number.parseFloat(value);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : undefined;
  }
  return undefined;
}

function MarkdownLocalImage(props: {
  src: string;
  alt: string;
  title?: string;
  width?: string | number;
  height?: string | number;
}): JSX.Element {
  const [loaded, setLoaded] = createSignal(false);
  const intrinsic = createMemo(() => {
    const explicitW = parsePositiveDimension(props.width);
    const explicitH = parsePositiveDimension(props.height);
    if (explicitW !== undefined && explicitH !== undefined) {
      return { width: explicitW, height: explicitH };
    }
    return extractInlineImageDimensions(props.src);
  });

  return (
    <Show
      when={intrinsic()}
      fallback={
        <img
          src={props.src}
          alt={props.alt}
          title={props.title}
          loading="lazy"
          class="max-h-[520px] max-w-full rounded-md object-contain"
        />
      }
    >
      {(dims) => {
        const maxDisplayWidth = () =>
          Math.min(dims().width, Math.max(1, Math.round((520 * dims().width) / dims().height)));
        return (
          <span
            class="relative my-2 inline-block max-h-[520px] max-w-full overflow-hidden rounded-md bg-[var(--console-surface-muted)] align-top"
            style={{
              "aspect-ratio": `${dims().width} / ${dims().height}`,
              width: `${maxDisplayWidth()}px`,
            }}
          >
            <Show when={!loaded()}>
              <span aria-hidden="true" class="skeleton-shimmer absolute inset-0 block" />
            </Show>
            <img
              src={props.src}
              alt={props.alt}
              title={props.title}
              width={dims().width}
              height={dims().height}
              loading="lazy"
              onLoad={() => setLoaded(true)}
              onError={() => setLoaded(true)}
              class={`h-full w-full rounded-md object-contain transition-opacity duration-200 motion-reduce:transition-none ${
                loaded() ? "opacity-100" : "opacity-0"
              }`}
            />
          </span>
        );
      }}
    </Show>
  );
}

/**
 * Avoid nesting `<mark>` inside an existing highlight element, and leave `<pre>`
 * untouched so `MarkdownCodeBlock` / `CodeHighlighter` receives the raw source
 * text for both copying and search highlighting.
 */
const OPAQUE_TAG_NAMES = new Set(["mark", "pre"]);

const markdownProcessor = unified().use(remarkParse).use(remarkGfm).use(remarkRehype).freeze();

function renderHighlightedTextWithPattern(value: string, pattern: RegExp): JSX.Element {
  pattern.lastIndex = 0;
  let match = pattern.exec(value);
  if (!match) return value;

  const nodes: JSX.Element[] = [];
  let lastIndex = 0;

  while (match !== null) {
    const start = match.index;
    const matched = match[0];
    if (!matched) {
      pattern.lastIndex = start + 1;
      match = pattern.exec(value);
      continue;
    }
    if (start > lastIndex) nodes.push(value.slice(lastIndex, start));
    nodes.push(<mark>{matched}</mark>);
    lastIndex = start + matched.length;
    match = pattern.exec(value);
  }

  if (nodes.length === 0) return value;
  if (lastIndex < value.length) nodes.push(value.slice(lastIndex));
  return nodes;
}

function HighlightedMarkdownText(props: {
  value: string;
  pattern: Accessor<RegExp | null>;
}): JSX.Element {
  const rendered = createMemo(() => {
    const pattern = props.pattern();
    return pattern ? renderHighlightedTextWithPattern(props.value, pattern) : props.value;
  });
  return <>{rendered()}</>;
}

const PROP_NAME_MAP: Record<string, string> = {
  className: "class",
  htmlFor: "for",
  colSpan: "colspan",
  rowSpan: "rowspan",
  tabIndex: "tabindex",
  readOnly: "readonly",
  ariaLabel: "aria-label",
  ariaHidden: "aria-hidden",
  ariaDescribedBy: "aria-describedby",
  ariaLabelledBy: "aria-labelledby",
};

type DomPropValue = string | number | boolean;

function toDomProps(properties: HastElement["properties"]): Record<string, DomPropValue> {
  const out: Record<string, DomPropValue> = {};
  if (!properties) return out;
  for (const [rawKey, rawValue] of Object.entries(properties)) {
    if (rawValue === undefined || rawValue === null || rawValue === false) continue;
    if (rawKey.startsWith("on")) continue;
    const key =
      PROP_NAME_MAP[rawKey] ??
      (rawKey.startsWith("data") || rawKey.startsWith("aria")
        ? rawKey.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)
        : rawKey);
    if (Array.isArray(rawValue)) {
      out[key] = rawValue.join(" ");
    } else {
      out[key] = rawValue;
    }
  }
  return out;
}

interface RenderContext {
  highlightQuery: Accessor<string | undefined>;
  highlightPattern: Accessor<RegExp | null>;
  inOpaque: boolean;
  preview?: string;
  lastTokenStart: number;
  lastContentEnd: number;
}

function renderHastChildren(
  nodes: readonly (RootContent | ElementContent)[],
  ctx: RenderContext,
): JSX.Element[] {
  const rendered: JSX.Element[] = [];
  for (const node of nodes) {
    const el = renderHastNode(node, ctx);
    if (el !== null && el !== undefined) rendered.push(el);
  }
  return rendered;
}

function renderHastNode(node: RootContent | ElementContent, ctx: RenderContext): JSX.Element {
  if (node.type === "text") {
    return ctx.inOpaque ? (
      node.value
    ) : (
      <HighlightedMarkdownText value={node.value} pattern={ctx.highlightPattern} />
    );
  }
  if (node.type !== "element") return null;

  const tag = node.tagName.toLowerCase();
  if (BLOCKED_TAGS.has(tag)) return null;
  const childCtx = !ctx.inOpaque && OPAQUE_TAG_NAMES.has(tag) ? { ...ctx, inOpaque: true } : ctx;

  if (tag === "table") {
    return (
      <StickyHorizontalScroll
        class="max-w-full overflow-clip rounded-sm border border-[var(--console-border)]"
        viewportClassName="focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]"
        viewportProps={{
          tabindex: 0,
          role: "region",
          "aria-label": t("Markdown table"),
        }}
      >
        <table>{renderHastChildren(node.children, ctx)}</table>
      </StickyHorizontalScroll>
    );
  }

  if (tag === "img") {
    const srcProp = node.properties?.src;
    const altProp = node.properties?.alt;
    const titleProp = node.properties?.title;
    const widthProp = node.properties?.width;
    const heightProp = node.properties?.height;
    const safeSrc = resolveLocalMediaSource(typeof srcProp === "string" ? srcProp : undefined);
    const alt = typeof altProp === "string" ? altProp : "";
    if (!safeSrc) {
      return (
        <span class="console-mono inline-block rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-2 py-1 text-[11px] text-[var(--console-muted)]">
          {t("Remote image not loaded")}
          {alt ? `: ${alt}` : ""}
        </span>
      );
    }
    return (
      <MarkdownLocalImage
        src={safeSrc}
        alt={alt}
        title={typeof titleProp === "string" ? titleProp : undefined}
        width={
          typeof widthProp === "string" || typeof widthProp === "number" ? widthProp : undefined
        }
        height={
          typeof heightProp === "string" || typeof heightProp === "number" ? heightProp : undefined
        }
      />
    );
  }

  if (tag === "a") {
    const hrefProp = node.properties?.href;
    const safeHref = resolveSafeExternalLink(typeof hrefProp === "string" ? hrefProp : undefined);
    const children = renderHastChildren(node.children, ctx);
    if (
      !safeHref ||
      (ctx.preview !== undefined && (node.position?.end.offset ?? Infinity) > ctx.lastTokenStart)
    ) {
      return <span class="console-markdown-link">{children}</span>;
    }
    return (
      <a
        href={safeHref}
        target="_blank"
        rel="noopener noreferrer"
        title={safeHref}
        class="rounded-xs focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
      >
        {children}
        <ArrowUpRight aria-hidden="true" class="ml-0.5 inline size-3 align-baseline opacity-70" />
      </a>
    );
  }

  if (tag === "pre") {
    const fenced = extractFencedCodeFromHast(node);
    if (!fenced) return <pre>{renderHastChildren(node.children, childCtx)}</pre>;
    return (
      <MarkdownCodeBlock
        complete={
          ctx.preview === undefined || (node.position?.end.offset ?? Infinity) < ctx.lastContentEnd
        }
        code={fenced.code}
        language={fenced.language}
        highlightQuery={ctx.highlightQuery()}
      />
    );
  }

  const domProps = toDomProps(node.properties);
  const children = renderHastChildren(node.children, childCtx);
  if (children.length === 0) {
    return <Dynamic component={tag} {...domProps} />;
  }
  return (
    <Dynamic component={tag} {...domProps}>
      {children}
    </Dynamic>
  );
}

function parseMarkdownToHast(
  visibleText: string,
  partialLine: boolean,
  preview: string | undefined,
): HastRoot {
  const mdast = markdownProcessor.parse(visibleText);
  if (partialLine && preview !== undefined) {
    const lastLineStart = Math.max(preview.lastIndexOf("\n"), preview.lastIndexOf("\r")) + 1;
    omitIncompleteDefinition(mdast, lastLineStart);
  }
  const tree: unknown = markdownProcessor.runSync(mdast);
  return tree as HastRoot;
}

interface MarkdownContentProps {
  text: string;
  highlightQuery?: string;
}

export function MarkdownContent(props: MarkdownContentProps): JSX.Element {
  const highlightPattern = createMemo(() => buildHighlightPattern(props.highlightQuery));

  return (
    <ProgressiveText text={props.text} initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.markdown}>
      {(visibleText) => {
        const baseParsed = createMemo(() => {
          const truncated = visibleText.length < props.text.length;
          // The Markdown parser excludes the leading BOM from node positions.
          const preview = truncated ? visibleText.replace(/^\uFEFF/u, "") : undefined;
          const partialLine =
            preview !== undefined && !/[\r\n]/u.test(props.text.charAt(visibleText.length));
          const source = preview ?? "";
          const lastTokenStart =
            Math.max(...[" ", "\t", "\r", "\n"].map((char) => source.lastIndexOf(char))) + 1;
          let lastContentEnd = source.length;
          while (lastContentEnd > 0 && /[\s>]/u.test(source.charAt(lastContentEnd - 1))) {
            lastContentEnd -= 1;
          }
          const hast = parseMarkdownToHast(visibleText, partialLine, preview);
          return { hast, preview, lastTokenStart, lastContentEnd };
        });

        const hasMatch = createMemo(() => matchesHighlightPattern(visibleText, highlightPattern()));
        const activeHighlightQuery = createMemo(() =>
          hasMatch() ? props.highlightQuery : undefined,
        );
        const activeHighlightPattern = createMemo(() => (hasMatch() ? highlightPattern() : null));

        const rendered = createMemo(() => {
          const parsed = baseParsed();
          return renderHastChildren(parsed.hast.children, {
            highlightQuery: activeHighlightQuery,
            highlightPattern: activeHighlightPattern,
            inOpaque: false,
            preview: parsed.preview,
            lastTokenStart: parsed.lastTokenStart,
            lastContentEnd: parsed.lastContentEnd,
          });
        });

        return <div>{rendered()}</div>;
      }}
    </ProgressiveText>
  );
}
