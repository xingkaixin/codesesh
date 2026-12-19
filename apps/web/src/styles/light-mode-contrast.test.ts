import { describe, expect, it } from "vitest";
import wwwCss from "../../../www/src/styles/global.css?raw";
import webCss from "../index.css?raw";

function parseRootTokens(css: string): Record<string, string> {
  const rootMatch = css.match(/:root\s*\{([\s\S]*?)\n\s*\}/);
  const rootBlock = rootMatch?.[1];
  if (!rootBlock) {
    throw new Error("Missing :root token block");
  }
  const tokens: Record<string, string> = {};
  for (const match of rootBlock.matchAll(/(--[a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;/g)) {
    const name = match[1];
    const value = match[2];
    if (name && value) {
      tokens[name] = value.toLowerCase();
    }
  }
  return tokens;
}

function requireToken(tokens: Record<string, string>, name: string): string {
  const value = tokens[name];
  if (!value) {
    throw new Error(`Missing CSS token ${name}`);
  }
  return value;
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
  const webTokens = parseRootTokens(webCss);
  const wwwTokens = parseRootTokens(wwwCss);

  it("ensures brand button tokens meet 4.5:1 against --brand-fg", () => {
    const brandFg = requireToken(webTokens, "--brand-fg");
    expect(contrastRatio(requireToken(webTokens, "--brand"), brandFg)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio(requireToken(webTokens, "--brand-hover"), brandFg)).toBeGreaterThanOrEqual(
      4.5,
    );
  });

  it("ensures status and positive tokens meet 4.5:1 on white and tinted surfaces", () => {
    const white = requireToken(webTokens, "--console-surface");
    const pairs: Array<[string, string]> = [
      ["--console-error", white],
      ["--console-error", requireToken(webTokens, "--console-error-bg")],
      ["--console-warning", white],
      ["--console-warning", requireToken(webTokens, "--console-warning-bg")],
      ["--console-success", white],
      ["--console-success", requireToken(webTokens, "--console-success-bg")],
      ["--positive", white],
      ["--positive", requireToken(webTokens, "--positive-soft")],
    ];

    for (const [token, background] of pairs) {
      const foreground = requireToken(webTokens, token);
      expect(
        contrastRatio(foreground, background),
        `${token} (${foreground}) on ${background}`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("ensures all Prism syntax tokens meet 4.5:1 on --console-surface-sunken", () => {
    const sunken = requireToken(webTokens, "--console-surface-sunken");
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
      const foreground = requireToken(webTokens, token);
      expect(
        contrastRatio(foreground, sunken),
        `${token} (${foreground}) on ${sunken}`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("ensures apps/www --muted meets 4.5:1 on header and page surfaces", () => {
    const muted = requireToken(wwwTokens, "--muted");
    const surfaces = ["--side-accent", "--frame", "--panel", "--surface"];
    for (const surface of surfaces) {
      const background = requireToken(wwwTokens, surface);
      expect(
        contrastRatio(muted, background),
        `--muted (${muted}) on ${surface} (${background})`,
      ).toBeGreaterThanOrEqual(4.5);
    }
  });
});
