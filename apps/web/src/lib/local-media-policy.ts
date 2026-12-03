/**
 * What transcript content is allowed to display without touching the network.
 *
 * Everything CodeSesh renders was produced by an agent, so any URL inside it is
 * untrusted input. Fetching one would tell a third party the reader's IP and
 * when they opened the session — which is exactly what "100% local" rules out.
 * Callers ask for a displayable source and get nothing back when the policy
 * refuses; protocol, origin and size limits stay in here.
 */

/**
 * Roughly 9 MB of image data once base64 is decoded. Large enough for a
 * full-resolution screenshot, small enough that a malformed payload cannot
 * stall the renderer.
 */
const MAX_INLINE_IMAGE_CHARS = 12 * 1024 * 1024;

const INLINE_IMAGE_PATTERN = /^data:image\/[a-z0-9.+-]+(?:;[a-z0-9-]+=[^,;]*)*(?:;base64)?,/i;

function appOrigin(): string | null {
  return typeof window === "undefined" ? null : window.location.origin;
}

/** Resolves against the app origin so `//host/x` is judged by its target, not its prefix. */
function resolveAgainstApp(value: string): URL | null {
  const origin = appOrigin();
  try {
    return origin ? new URL(value, origin) : new URL(value);
  } catch {
    return null;
  }
}

function isInlineImage(value: string): boolean {
  if (!INLINE_IMAGE_PATTERN.test(value)) return false;
  return value.length <= MAX_INLINE_IMAGE_CHARS;
}

/**
 * Returns a source safe to put in `src`, or null when the policy refuses it.
 * Accepts inline image data and same-origin paths served by CodeSesh itself.
 */
export function resolveLocalMediaSource(value: string | null | undefined): string | null {
  const raw = value?.trim();
  if (!raw) return null;
  if (isInlineImage(raw)) return raw;

  const url = resolveAgainstApp(raw);
  if (!url) return null;
  // A blob URL only refers to something the current page created, so one stored
  // in a transcript is either stale or forged.
  if (url.protocol !== "http:" && url.protocol !== "https:") return null;

  const origin = appOrigin();
  return origin && url.origin === origin ? url.href : null;
}

/** Builds an inline image source from a mime type and base64 payload. */
export function inlineImageSource(mimeType: string, base64Data: string): string | null {
  if (!mimeType.startsWith("image/") || !base64Data) return null;
  return resolveLocalMediaSource(`data:${mimeType};base64,${base64Data}`);
}

/**
 * Returns a safe external `http:` or `https:` URL for user-initiated navigation
 * in Markdown links, or null for any other scheme or relative target.
 */
export function resolveSafeExternalLink(value: string | null | undefined): string | null {
  const raw = value?.trim();
  if (!raw) return null;

  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return null;
  }

  if (url.protocol !== "http:" && url.protocol !== "https:") return null;
  return url.href;
}

export interface ImageDimensions {
  width: number;
  height: number;
}

function decodeBase64Prefix(payload: string, maxChars: number): Uint8Array | null {
  if (typeof atob !== "function") return null;
  const clean = payload.slice(0, maxChars).replace(/\s+/g, "");
  const alignedLength = clean.length - (clean.length % 4);
  if (alignedLength < 4) return null;
  try {
    const binary = atob(clean.slice(0, alignedLength));
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) {
      bytes[i] = binary.charCodeAt(i);
    }
    return bytes;
  } catch {
    return null;
  }
}

function readUint16BE(bytes: Uint8Array, offset: number): number {
  return (bytes[offset]! << 8) | bytes[offset + 1]!;
}

function readUint16LE(bytes: Uint8Array, offset: number): number {
  return bytes[offset]! | (bytes[offset + 1]! << 8);
}

function readUint32BE(bytes: Uint8Array, offset: number): number {
  return (
    ((bytes[offset]! << 24) >>> 0) +
    (bytes[offset + 1]! << 16) +
    (bytes[offset + 2]! << 8) +
    bytes[offset + 3]!
  );
}

function parsePngDimensions(bytes: Uint8Array): ImageDimensions | null {
  if (
    bytes.length < 24 ||
    bytes[0] !== 0x89 ||
    bytes[1] !== 0x50 ||
    bytes[2] !== 0x4e ||
    bytes[3] !== 0x47
  ) {
    return null;
  }
  const width = readUint32BE(bytes, 16);
  const height = readUint32BE(bytes, 20);
  return width > 0 && height > 0 ? { width, height } : null;
}

function parseGifDimensions(bytes: Uint8Array): ImageDimensions | null {
  if (bytes.length < 10 || bytes[0] !== 0x47 || bytes[1] !== 0x49 || bytes[2] !== 0x46) {
    return null;
  }
  const width = readUint16LE(bytes, 6);
  const height = readUint16LE(bytes, 8);
  return width > 0 && height > 0 ? { width, height } : null;
}

function parseWebpDimensions(bytes: Uint8Array): ImageDimensions | null {
  if (
    bytes.length < 30 ||
    bytes[0] !== 0x52 ||
    bytes[1] !== 0x49 ||
    bytes[2] !== 0x46 ||
    bytes[3] !== 0x46 ||
    bytes[8] !== 0x57 ||
    bytes[9] !== 0x45 ||
    bytes[10] !== 0x42 ||
    bytes[11] !== 0x50
  ) {
    return null;
  }
  const tag = String.fromCharCode(bytes[12]!, bytes[13]!, bytes[14]!, bytes[15]!);
  if (tag === "VP8X") {
    const width = 1 + (bytes[24]! | (bytes[25]! << 8) | (bytes[26]! << 16));
    const height = 1 + (bytes[27]! | (bytes[28]! << 8) | (bytes[29]! << 16));
    return width > 0 && height > 0 ? { width, height } : null;
  }
  if (tag === "VP8 " && bytes[23] === 0x9d && bytes[24] === 0x01 && bytes[25] === 0x2a) {
    const width = readUint16LE(bytes, 26) & 0x3fff;
    const height = readUint16LE(bytes, 28) & 0x3fff;
    return width > 0 && height > 0 ? { width, height } : null;
  }
  if (tag === "VP8L" && bytes[20] === 0x2f) {
    const bits = bytes[21]! | (bytes[22]! << 8) | (bytes[23]! << 16) | ((bytes[24]! << 24) >>> 0);
    const width = (bits & 0x3fff) + 1;
    const height = ((bits >>> 14) & 0x3fff) + 1;
    return width > 0 && height > 0 ? { width, height } : null;
  }
  return null;
}

function readUint32LE(bytes: Uint8Array, offset: number): number {
  return (
    ((bytes[offset + 3]! << 24) >>> 0) +
    (bytes[offset + 2]! << 16) +
    (bytes[offset + 1]! << 8) +
    bytes[offset]!
  );
}

function parseExifOrientation(bytes: Uint8Array, start: number, end: number): number | null {
  if (
    end - start < 14 ||
    bytes[start] !== 0x45 ||
    bytes[start + 1] !== 0x78 ||
    bytes[start + 2] !== 0x69 ||
    bytes[start + 3] !== 0x66 ||
    bytes[start + 4] !== 0x00 ||
    bytes[start + 5] !== 0x00
  ) {
    return null;
  }
  const tiffStart = start + 6;
  const littleEndian =
    bytes[tiffStart] === 0x49 && bytes[tiffStart + 1] === 0x49
      ? true
      : bytes[tiffStart] === 0x4d && bytes[tiffStart + 1] === 0x4d
        ? false
        : null;
  if (littleEndian === null) return null;
  const read16 = littleEndian ? readUint16LE : readUint16BE;
  const read32 = littleEndian ? readUint32LE : readUint32BE;
  if (read16(bytes, tiffStart + 2) !== 0x002a) return null;
  const ifdOffset = read32(bytes, tiffStart + 4);
  const ifdStart = tiffStart + ifdOffset;
  if (ifdOffset < 8 || ifdStart + 2 > end) return null;
  const entryCount = read16(bytes, ifdStart);
  for (let i = 0; i < entryCount; i += 1) {
    const entryOffset = ifdStart + 2 + i * 12;
    if (entryOffset + 12 > end) break;
    if (read16(bytes, entryOffset) === 0x0112) {
      if (read16(bytes, entryOffset + 2) !== 3 || read32(bytes, entryOffset + 4) !== 1) {
        return null;
      }
      return read16(bytes, entryOffset + 8);
    }
  }
  return null;
}

function parseJpegDimensions(bytes: Uint8Array): ImageDimensions | null {
  if (bytes.length < 4 || bytes[0] !== 0xff || bytes[1] !== 0xd8) return null;
  let offset = 2;
  let orientation: number | null = null;
  while (offset + 9 <= bytes.length) {
    if (bytes[offset] !== 0xff) {
      offset += 1;
      continue;
    }
    while (offset < bytes.length && bytes[offset] === 0xff) offset += 1;
    if (offset >= bytes.length) break;
    const marker = bytes[offset]!;
    offset += 1;
    if (marker === 0xd9 || marker === 0xda) break;
    if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
    if (offset + 2 > bytes.length) break;
    const segmentLength = readUint16BE(bytes, offset);
    if (segmentLength < 2 || offset + segmentLength > bytes.length) break;
    if (marker === 0xe1 && orientation === null) {
      orientation = parseExifOrientation(bytes, offset + 2, offset + segmentLength);
    }
    const isSof =
      (marker >= 0xc0 && marker <= 0xc3) ||
      (marker >= 0xc5 && marker <= 0xc7) ||
      (marker >= 0xc9 && marker <= 0xcb) ||
      (marker >= 0xcd && marker <= 0xcf);
    if (isSof && segmentLength >= 7) {
      const height = readUint16BE(bytes, offset + 3);
      const width = readUint16BE(bytes, offset + 5);
      if (width <= 0 || height <= 0) return null;
      return orientation !== null && orientation >= 5 && orientation <= 8
        ? { width: height, height: width }
        : { width, height };
    }
    offset += segmentLength;
  }
  return null;
}

function parseSvgDimensions(markup: string): ImageDimensions | null {
  const svgTag = /<svg\b[^>]*>/i.exec(markup)?.[0];
  if (!svgTag) return null;
  const viewBox = /\bviewBox\s*=\s*["']([^"']+)["']/i.exec(svgTag)?.[1];
  const widthAttr = /\bwidth\s*=\s*["']\s*([\d.]+)(?:px)?\s*["']/i.exec(svgTag)?.[1];
  const heightAttr = /\bheight\s*=\s*["']\s*([\d.]+)(?:px)?\s*["']/i.exec(svgTag)?.[1];
  const width = widthAttr ? Number.parseFloat(widthAttr) : NaN;
  const height = heightAttr ? Number.parseFloat(heightAttr) : NaN;
  if (Number.isFinite(width) && width > 0 && Number.isFinite(height) && height > 0) {
    return { width, height };
  }
  if (viewBox) {
    const parts = viewBox
      .trim()
      .split(/[\s,]+/)
      .map(Number.parseFloat);
    if (parts.length === 4 && parts[2]! > 0 && parts[3]! > 0) {
      return { width: parts[2]!, height: parts[3]! };
    }
  }
  return null;
}

/**
 * Synchronously extracts intrinsic pixel dimensions from an inline `data:image/*`
 * URI so callers can reserve exact aspect-ratio space before image decode.
 */
export function extractInlineImageDimensions(src: string): ImageDimensions | null {
  const match = /^data:(image\/[a-z0-9.+-]+)((?:;[^,]+)*),/i.exec(src);
  if (!match) return null;
  const mime = match[1]!.toLowerCase();
  const isBase64 = (match[2] ?? "").toLowerCase().split(";").includes("base64");
  const payload = src.slice(match[0].length);

  if (mime === "image/svg+xml") {
    try {
      if (isBase64) {
        const bytes = decodeBase64Prefix(payload, 4096);
        if (!bytes) return null;
        return parseSvgDimensions(new TextDecoder().decode(bytes));
      }
      const safeSlice = payload.slice(0, 4096).replace(/%[0-9a-f]?$/i, "");
      return parseSvgDimensions(decodeURIComponent(safeSlice));
    } catch {
      return null;
    }
  }

  if (!isBase64) return null;
  if (mime === "image/png") {
    const bytes = decodeBase64Prefix(payload, 64);
    return bytes ? parsePngDimensions(bytes) : null;
  }
  if (mime === "image/gif") {
    const bytes = decodeBase64Prefix(payload, 32);
    return bytes ? parseGifDimensions(bytes) : null;
  }
  if (mime === "image/webp") {
    const bytes = decodeBase64Prefix(payload, 64);
    return bytes ? parseWebpDimensions(bytes) : null;
  }
  if (mime === "image/jpeg" || mime === "image/jpg") {
    const bytes = decodeBase64Prefix(payload, 131_072);
    return bytes ? parseJpegDimensions(bytes) : null;
  }
  return null;
}
