import { describe, expect, it } from "vitest";
import {
  extractInlineImageDimensions,
  inlineImageSource,
  resolveLocalMediaSource,
  resolveSafeExternalLink,
} from "./local-media-policy";

describe("CS-136: local media policy", () => {
  it.each([
    ["remote https", "https://tracker.example.com/pixel.png"],
    ["remote http", "http://tracker.example.com/pixel.png"],
    ["protocol relative", "//tracker.example.com/pixel.png"],
    ["remote with credentials", "https://user:pw@tracker.example.com/a.png"],
    ["blob reference", "blob:https://tracker.example.com/9f2b"],
    ["javascript url", "javascript:alert(1)"],
    ["non-image data url", "data:text/html;base64,PHNjcmlwdD4="],
    ["malformed", "https://"],
    ["empty", "   "],
  ])("refuses %s", (_name, value) => {
    expect(resolveLocalMediaSource(value)).toBeNull();
  });

  it("allows inline image data", () => {
    const src = "data:image/png;base64,iVBORw0KGgo=";
    expect(resolveLocalMediaSource(src)).toBe(src);
  });

  it("allows a same-origin path served by CodeSesh", () => {
    const resolved = resolveLocalMediaSource("/api/sessions/codex/s1/asset.png");
    expect(resolved).toBe(`${window.location.origin}/api/sessions/codex/s1/asset.png`);
  });

  it("builds inline sources only for image mime types", () => {
    expect(inlineImageSource("image/png", "iVBORw0KGgo=")).toBe(
      "data:image/png;base64,iVBORw0KGgo=",
    );
    expect(inlineImageSource("text/html", "PHNjcmlwdD4=")).toBeNull();
    expect(inlineImageSource("image/png", "")).toBeNull();
  });

  it("allows only explicit http and https external links", () => {
    expect(resolveSafeExternalLink("https://github.com/org/repo/pull/12")).toBe(
      "https://github.com/org/repo/pull/12",
    );
    expect(resolveSafeExternalLink("http://localhost:3000/docs")).toBe(
      "http://localhost:3000/docs",
    );
  });

  it.each([
    ["javascript", "javascript:alert(1)"],
    ["uppercase javascript", "JAVASCRIPT:alert(1)"],
    ["data", "data:text/html,<script>alert(1)</script>"],
    ["file", "file:///etc/passwd"],
    ["mailto", "mailto:test@example.com"],
    ["protocol relative", "//example.com/path"],
    ["relative path", "/docs/getting-started"],
    ["malformed", "https://"],
    ["empty", "   "],
  ])("blocks unsafe link scheme: %s", (_name, value) => {
    expect(resolveSafeExternalLink(value)).toBeNull();
  });
});

function toBase64(bytes: number[]): string {
  return btoa(String.fromCharCode(...bytes));
}

describe("extractInlineImageDimensions", () => {
  it("parses PNG IHDR dimensions", () => {
    // 8-byte PNG signature + 4-byte length + "IHDR" + 320x240 BE
    const png = [
      0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44,
      0x52, 0x00, 0x00, 0x01, 0x40, 0x00, 0x00, 0x00, 0xf0,
    ];
    expect(extractInlineImageDimensions(`data:image/png;base64,${toBase64(png)}`)).toEqual({
      width: 320,
      height: 240,
    });
  });

  it("parses GIF header dimensions", () => {
    // "GIF89a" + 160x90 LE
    const gif = [0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0xa0, 0x00, 0x5a, 0x00];
    expect(extractInlineImageDimensions(`data:image/gif;base64,${toBase64(gif)}`)).toEqual({
      width: 160,
      height: 90,
    });
  });

  it("parses JPEG SOF0 dimensions and swaps axes for EXIF orientations 5-8", () => {
    // SOI + SOF0 (length 11, precision 8, height 400, width 640)
    const jpeg = [
      0xff, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x01, 0x90, 0x02, 0x80, 0x03, 0x01, 0x11, 0x00,
    ];
    expect(extractInlineImageDimensions(`data:image/jpeg;base64,${toBase64(jpeg)}`)).toEqual({
      width: 640,
      height: 400,
    });

    // Little-endian EXIF APP1 with Orientation = 6 (90 deg CW) + SOF0 400x200 -> 200x400
    const exifLe = [
      0xff, 0xd8, 0xff, 0xe1, 0x00, 0x1e, 0x45, 0x78, 0x69, 0x66, 0x00, 0x00, 0x49, 0x49, 0x2a,
      0x00, 0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x12, 0x01, 0x03, 0x00, 0x01, 0x00, 0x00, 0x00,
      0x06, 0x00, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0xc8, 0x01, 0x90, 0x03, 0x01,
      0x11, 0x00,
    ];
    expect(extractInlineImageDimensions(`data:image/jpeg;base64,${toBase64(exifLe)}`)).toEqual({
      width: 200,
      height: 400,
    });

    // Big-endian EXIF APP1 with Orientation = 8 (270 deg CW) + SOF0 400x200 -> 200x400
    const exifBe = [
      0xff, 0xd8, 0xff, 0xe1, 0x00, 0x1e, 0x45, 0x78, 0x69, 0x66, 0x00, 0x00, 0x4d, 0x4d, 0x00,
      0x2a, 0x00, 0x00, 0x00, 0x08, 0x00, 0x01, 0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01,
      0x00, 0x08, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0xc8, 0x01, 0x90, 0x03, 0x01,
      0x11, 0x00,
    ];
    expect(extractInlineImageDimensions(`data:image/jpeg;base64,${toBase64(exifBe)}`)).toEqual({
      width: 200,
      height: 400,
    });

    // Malformed EXIF Orientation (type != SHORT or count != 1) is ignored -> raw 400x200
    const badType = [...exifLe];
    badType[24] = 0x01; // BYTE instead of SHORT
    expect(extractInlineImageDimensions(`data:image/jpeg;base64,${toBase64(badType)}`)).toEqual({
      width: 400,
      height: 200,
    });
    const badCount = [...exifLe];
    badCount[26] = 0x00; // count 0 instead of 1
    expect(extractInlineImageDimensions(`data:image/jpeg;base64,${toBase64(badCount)}`)).toEqual({
      width: 400,
      height: 200,
    });
  });

  it("parses SVG dimensions from width/height or viewBox", () => {
    const svgAttrs = `<svg xmlns="http://www.w3.org/2000/svg" width="40px" height="40px"></svg>`;
    expect(
      extractInlineImageDimensions(`data:image/svg+xml;utf8,${encodeURIComponent(svgAttrs)}`),
    ).toEqual({ width: 40, height: 40 });

    const svgViewBox = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 500">${"x".repeat(5000)}</svg>`;
    expect(extractInlineImageDimensions(`data:image/svg+xml;base64,${btoa(svgViewBox)}`)).toEqual({
      width: 800,
      height: 500,
    });
  });

  it("returns null for non-data URLs or malformed payloads", () => {
    expect(extractInlineImageDimensions("/api/sessions/codex/s1/asset.png")).toBeNull();
    expect(extractInlineImageDimensions("data:image/png;base64,not-valid")).toBeNull();
  });
});
