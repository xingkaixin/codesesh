export type ConnectionScope = "local" | "lan" | "public";

export type PairingAddressWarning = "invalid_format" | "public_http";

export interface PairingAddressAnalysis {
  kind: "valid" | "placeholder" | "invalid";
  url: string;
  detectedScope: ConnectionScope | null;
  warning: PairingAddressWarning | null;
}

function parseIpv4Octets(hostname: string): readonly [number, number, number, number] | null {
  const parts = hostname.split(".");
  if (parts.length !== 4 || !parts.every((part) => /^\d+$/.test(part))) return null;
  const nums = parts.map(Number);
  if (nums.some((value) => value > 255)) return null;
  return [nums[0]!, nums[1]!, nums[2]!, nums[3]!];
}

export function isLoopbackHost(hostname: string): boolean {
  const host = hostname.toLowerCase();
  if (host === "localhost" || host === "[::1]") return true;
  const octets = parseIpv4Octets(host);
  return octets !== null && octets[0] === 127;
}

export function isPrivateOrTailscaleHost(hostname: string): boolean {
  const host = hostname.toLowerCase();
  if (host.endsWith(".local") || host.endsWith(".ts.net") || host.endsWith(".lan")) return true;
  if (host.startsWith("[fd") || host.startsWith("[fc") || host.startsWith("[fe80:")) return true;
  const octets = parseIpv4Octets(host);
  if (!octets) return false;
  const [a, b] = octets;
  if (a === 10) return true;
  if (a === 172 && b >= 16 && b <= 31) return true;
  if (a === 192 && b === 168) return true;
  if (a === 100 && b >= 64 && b <= 127) return true;
  if (a === 169 && b === 254) return true;
  return false;
}

function isPublicIpv4(hostname: string): boolean {
  const octets = parseIpv4Octets(hostname);
  if (!octets) return false;
  return !isLoopbackHost(hostname) && !isPrivateOrTailscaleHost(hostname);
}

export function defaultLocalHubAddress(port?: string): string {
  return `http://127.0.0.1:${port || "4521"}`;
}

export function pairingInputPlaceholder(scope: ConnectionScope, port?: string): string {
  if (scope === "local") return defaultLocalHubAddress(port);
  if (scope === "lan") return `http://192.168.1.10:${port || "4521"}`;
  return "https://history.example.com";
}

export function pairingCommandPlaceholder(scope: ConnectionScope, port?: string): string {
  if (scope === "local") return defaultLocalHubAddress(port);
  if (scope === "lan") return `http://<hub-ip>:${port || "4521"}`;
  return "https://<hub-domain>";
}

function parseValidOrigin(address: string): URL | null {
  try {
    const url = new URL(address);
    if (
      !/^https?:$/.test(url.protocol) ||
      url.username ||
      url.password ||
      url.pathname !== "/" ||
      url.search ||
      url.hash
    ) {
      return null;
    }
    if (!/^https?:\/\/[a-z0-9.:[\]-]+$/i.test(url.origin)) return null;
    return url;
  } catch {
    return null;
  }
}

export function detectConnectionScope(address: string): ConnectionScope | null {
  const url = parseValidOrigin(address.trim());
  if (!url) return null;
  if (isLoopbackHost(url.hostname)) return "local";
  if (isPrivateOrTailscaleHost(url.hostname)) return "lan";
  if (url.protocol === "https:") return "public";
  return null;
}

export function analyzePairingAddress(
  address: string,
  scope: ConnectionScope,
  port?: string,
): PairingAddressAnalysis {
  const trimmed = address.trim();
  const placeholder = pairingCommandPlaceholder(scope, port);
  if (!trimmed) {
    return {
      kind: "placeholder",
      url: placeholder,
      detectedScope: null,
      warning: null,
    };
  }

  const url = parseValidOrigin(trimmed);
  if (!url) {
    return {
      kind: "invalid",
      url: placeholder,
      detectedScope: null,
      warning: "invalid_format",
    };
  }

  const detectedScope = detectConnectionScope(url.origin);
  const warning: PairingAddressWarning | null =
    url.protocol === "http:" && isPublicIpv4(url.hostname) ? "public_http" : null;

  return {
    kind: "valid",
    url: url.origin,
    detectedScope,
    warning,
  };
}

export function buildPairingCommand(hubUrl: string, background: boolean): string {
  return `codesesh worker${background ? " start" : ""} --hub "${hubUrl}" --pair-token-stdin`;
}

export function formatMaskedToken(token: string): { head: string; tail: string } {
  if (token.length <= 16) return { head: token, tail: "" };
  return {
    head: token.slice(0, 8),
    tail: token.slice(-8),
  };
}
