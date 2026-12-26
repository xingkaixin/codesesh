import { guideCopy } from "../data/guides";
import { copy, type Locale } from "../data/landing";
import { iconHref } from "../lib/icons";

interface HastNode {
  type: string;
  tagName?: string;
  properties?: Record<string, unknown>;
  children?: HastNode[];
  value?: string;
  data?: { meta?: string | null };
}

interface VisitContext {
  data: { astro?: { frontmatter?: { locale?: Locale } } };
  textContent(node: HastNode): string;
}

const el = (
  tagName: string,
  properties: Record<string, unknown> = {},
  children: HastNode[] = [],
): HastNode => ({ type: "element", tagName, properties, children });
const text = (value: string): HastNode => ({ type: "text", value });

const svg = (name: "copy" | "check") =>
  el("svg", { viewBox: "0 0 24 24", fill: "none", ariaHidden: "true" }, [
    el("use", { href: iconHref(name) }),
  ]);

const withPlaceholders = (line: string) =>
  line
    .split(/(<[a-z][a-z-]*>)/)
    .filter(Boolean)
    .map((part) =>
      /^<[a-z][a-z-]*>$/.test(part) ? el("span", { className: ["ph"] }, [text(part)]) : text(part),
    );

function terminalBlock(source: string, meta: string | null | undefined, locale: Locale) {
  const title = meta?.match(/title="([^"]+)"/)?.[1] ?? guideCopy[locale].terminal;
  const labels = copy[locale].hero;
  const lines: HastNode[] = [];
  let continued = false;
  source.split("\n").forEach((line, index) => {
    if (index) lines.push(text("\n"));
    // A shell line ending in a backslash continues the previous command, so it gets no prompt.
    lines.push(
      el("span", { className: continued ? ["ln"] : ["ln", "cmd"] }, withPlaceholders(line)),
    );
    continued = line.endsWith("\\");
  });

  return el("div", { className: ["code"] }, [
    el("div", { className: ["code-h"] }, [
      el("span", {}, [text(title)]),
      el(
        "button",
        {
          type: "button",
          className: ["term-cp"],
          dataCopyValue: source,
          dataCopyLabel: labels.copyCommand,
          dataCopiedLabel: labels.copied,
          dataCopyFailedLabel: guideCopy[locale].copyFailed,
        },
        [
          el("span", { className: ["copy-icon-stack"] }, [
            el("span", { dataCopyIcon: "idle", dataActive: "true" }, [svg("copy")]),
            el("span", { dataCopyIcon: "done" }, [svg("check")]),
          ]),
          el("span", { className: ["copy-label-stack"] }, [
            el("span", { className: ["copy-label-ghost"], ariaHidden: "true" }, [
              text(labels.copyCommand),
            ]),
            el("span", { className: ["copy-label-ghost"], ariaHidden: "true" }, [
              text(labels.copied),
            ]),
            el("span", { dataCopyText: "" }, [text(labels.copyCommand)]),
          ]),
        ],
      ),
      el("span", { className: ["sr-only"], ariaLive: "polite", dataCopyError: "" }, []),
    ]),
    el("pre", { tabIndex: 0 }, [el("code", {}, lines)]),
  ]);
}

export const terminalBlocks = {
  name: "terminal-blocks",
  element: {
    filter: ["pre"],
    visit(node: HastNode, ctx: VisitContext) {
      const code = node.children?.find((child) => child.tagName === "code");
      if (!code) return;
      const locale = ctx.data.astro?.frontmatter?.locale ?? "en";
      return terminalBlock(ctx.textContent(code).replace(/\n$/, ""), code.data?.meta, locale);
    },
  },
};
