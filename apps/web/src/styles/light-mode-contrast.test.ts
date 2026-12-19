import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

function parseRootTokens(css: string): Record<string, string> {
  const rootMatch = css.match(/:root\s*\{([\s\S]*?)\n\s*\}/);
  if (!rootMatch) {
    throw new Error("Missing :root token block");
  }
  const tokens: Record<string, string> = {};
  for (const match of rootMatch[1].matchAll(/(--[a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;/g)) {
    tokens[match[1]] = match[2].toLowerCase();
  }
  return tokens;
}

function srgbChannelToLinear(channel: number): number {
  const normalized = channel / 255;
  return normalized <= 0.04045 ? normalized / 12.92 : ((normalized + 0.055) / 1.055) ** 2.4;
}

function relativeLuminance(hex: string): number {
  const r = Number.parseInt(hex.slice(1, 3), 16);
  const g = Number.parseInt(hex.slice(3, 5), 16);
  const b = Number.parseInt(hex.slice(5, 7), 16);
  return (
    0.2126 * srgbChannelToLinear(r) +
    0.7152 * srgbChannelToLinear(g) +
    0.0722 * srgbChannelToLinear(b)
  );
}

function contrastRatio(foreground: string, background: string): number {
  const l1 = relativeLuminance(foreground);
  const l2 = relativeLuminance(background);
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
}

describe("light-mode CSS token WCAG AA contrast", () => {
  const webCssPath = path.resolve(import.meta.dirname, "../index.css");
  const wwwCssPath = path.resolve(import.meta.dirname, "../../../www/src/styles/global.css");
  const webTokens = parseRootTokens(readFileSync(webCssPath, "utf8"));
  const wwwTokens = parseRootTokens(readFileSync(wwwCssPath, "utf8"));

  it("ensures brand button tokens meet 4.5:1 against --brand-fg", () => {
    expect(contrastRatio(webTokens["--brand"], webTokens["--brand-fg"])).toBeGreaterThanOrEqual(
      4.5,
    );
    expect(
      contrastRatio(webTokens["--brand-hover"], webTokens["--brand-fg"]),
    ).toBeGreaterThanOrEqual(4.5);
  });

  it("ensures status and positive tokens meet 4.5:1 on white and tinted surfaces", () => {
    const white = webTokens["--console-surface"];
    const pairs: Array<[string, string]> = [
      ["--console-error", white],
      ["--console-error", webTokens["--console-error-bg"]],
      ["--console-warning", white],
      ["--console-warning", webTokens["--console-warning-bg"]],
      ["--console-success", white],
      ["--console-success", webTokens["--console-success-bg"]],
      ["--positive", white],
      ["--positive", webTokens["--positive-soft"]],
    ];

    for (const [token, background] of pairs) {
      expect(
        contrastRatio(webTokens[token], background),
        `${token} (${webTokens[token]}) on ${background}`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("ensures all Prism syntax tokens meet 4.5:1 on --console-surface-sunken", () => {
    const sunken = webTokens["--console-surface-sunken"];
    const syntaxTokens = [
      "--code-fg",
      "--code-comment",
      "--code-keyword",
      "--code-string",
      "--code-number",
      "--code-function",
      "--code-variable",
      "--code-punctuation",
      "--code-deleted",
      "--code-inserted",
    ];

    for (const token of syntaxTokens) {
      expect(
        contrastRatio(webTokens[token], sunken),
        `${token} (${webTokens[token]}) on ${sunken}`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("ensures apps/www --muted meets 4.5:1 on header and page surfaces", () => {
    const surfaces = ["--side-accent", "--frame", "--panel", "--surface"];
    for (const surface of surfaces) {
      expect(
        contrastRatio(wwwTokens["--muted"], wwwTokens[surface]),
        `--muted (${wwwTokens["--muted"]}) on ${surface} (${wwwTokens[surface]})`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });
});
