import { describe, expect, it } from "vitest";
import {
  analyzePairingAddress,
  buildPairingCommand,
  detectConnectionScope,
  formatMaskedToken,
} from "./pairing-command";

describe("pairing-command", () => {
  it("generates commands for any valid Hub origin regardless of selected tab", () => {
    const localOnLanTab = analyzePairingAddress("http://127.0.0.1:4521", "lan");
    expect(localOnLanTab).toEqual({
      kind: "valid",
      url: "http://127.0.0.1:4521",
      detectedScope: "local",
      warning: null,
    });
    expect(buildPairingCommand(localOnLanTab.url, false)).toBe(
      'codesesh worker --hub "http://127.0.0.1:4521" --pair-token-stdin',
    );

    const lanOnLocalTab = analyzePairingAddress("http://192.168.1.10:4521", "local");
    expect(lanOnLocalTab).toEqual({
      kind: "valid",
      url: "http://192.168.1.10:4521",
      detectedScope: "lan",
      warning: null,
    });
    expect(buildPairingCommand(lanOnLocalTab.url, true)).toBe(
      'codesesh worker start --hub "http://192.168.1.10:4521" --pair-token-stdin',
    );

    expect(detectConnectionScope("http://mbp.tail06b93.ts.net:4521")).toBe("lan");
    expect(detectConnectionScope("http://100.100.131.73:4521")).toBe("lan");
    expect(detectConnectionScope("https://history.example.com")).toBe("public");
  });

  it("returns placeholder URLs when the address is empty", () => {
    expect(analyzePairingAddress("", "lan", "4521")).toEqual({
      kind: "placeholder",
      url: "http://<hub-ip>:4521",
      detectedScope: null,
      warning: null,
    });
    expect(analyzePairingAddress("   ", "public", "4521")).toEqual({
      kind: "placeholder",
      url: "https://<hub-domain>",
      detectedScope: null,
      warning: null,
    });
  });

  it("flags invalid origins and plain HTTP on public IPs while keeping a placeholder fallback", () => {
    for (const address of [
      "http://user:secret@localhost",
      "http://localhost/path",
      "http://localhost/?token=x",
      "http://a'$(whoami).local",
    ]) {
      const result = analyzePairingAddress(address, "lan", "4521");
      expect(result.kind).toBe("invalid");
      expect(result.warning).toBe("invalid_format");
      expect(result.url).toBe("http://<hub-ip>:4521");
    }

    const publicHttp = analyzePairingAddress("http://8.8.8.8:4521", "public", "4521");
    expect(publicHttp.kind).toBe("valid");
    expect(publicHttp.warning).toBe("public_http");
    expect(publicHttp.url).toBe("http://8.8.8.8:4521");
  });

  it("masks long tokens while preserving head and tail for verification", () => {
    const token = "2cae7592b1994bdea37ec31352b8a97362c8d57a29f54623b7bce2dbeb71fd3d";
    expect(formatMaskedToken(token)).toEqual({ head: "2cae7592", tail: "eb71fd3d" });
    expect(formatMaskedToken("short")).toEqual({ head: "short", tail: "" });
  });
});
