import { flush } from "solid-js";
import { cleanup, fireEvent, render, screen, waitFor } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createQueryWrapper } from "../../test/query-wrapper";
import { NodePairing } from "./NodePairing";

const INITIAL_TOKEN = "2cae7592b1994bdea37ec31352b8a97362c8d57a29f54623b7bce2dbeb71fd3d";
const FRESH_TOKEN = "9f40c1a83e2b77d4019a56e288c4b1f0d73e9a24b60811fc44de90ab3172c5e1";

function jsonResponse(body: unknown) {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { "Content-Type": "application/json" },
  });
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("NodePairing", () => {
  it("shows placeholder commands on LAN/Public tabs and allows free-form Hub address edits", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(jsonResponse({ nodeId: null }));
    const { Wrapper } = createQueryWrapper();

    render(() => <NodePairing token={INITIAL_TOKEN} expires={Date.now() + 600_000} />, {
      wrapper: Wrapper,
    });

    const lanTab = screen.getByRole("radio", { name: "LAN / Private" });
    fireEvent.click(lanTab);
    flush();

    const expectedPort = window.location.port || "4521";
    expect(screen.getByText(`http://<hub-ip>:${expectedPort}`)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy command" })).toBeTruthy();

    const input = screen.getByLabelText("Hub address reachable from the Worker");
    fireEvent.input(input, { target: { value: "http://192.168.1.20:4521" } });
    flush();
    expect(screen.getByText("http://192.168.1.20:4521")).toBeTruthy();

    // Switching tabs after typing a custom address preserves the user's input.
    fireEvent.click(screen.getByRole("radio", { name: "Public HTTPS" }));
    flush();
    expect((input as HTMLInputElement).value).toBe("http://192.168.1.20:4521");
    expect(screen.getByText("http://192.168.1.20:4521")).toBeTruthy();

    // Switching run mode updates the command subcommand.
    fireEvent.click(screen.getByRole("radio", { name: /Foreground/ }));
    flush();
    expect(screen.getByText("worker", { selector: "code span" })).toBeTruthy();
  });

  it("masks the token by default, copies full plaintext, reveals via eye toggle, and revokes on refresh", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      if (url.endsWith("/api/nodes/pairing-token")) {
        return jsonResponse({ token: FRESH_TOKEN, expiresInSeconds: 600 });
      }
      return jsonResponse({ nodeId: null });
    });
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });

    const { Wrapper } = createQueryWrapper();
    render(() => <NodePairing token={INITIAL_TOKEN} expires={Date.now() + 600_000} />, {
      wrapper: Wrapper,
    });

    const tokenDisplay = screen.getByTestId("pairing-token-display");
    expect(tokenDisplay.textContent).not.toContain(INITIAL_TOKEN);
    expect(tokenDisplay.textContent).toContain("2cae7592");
    expect(tokenDisplay.textContent).toContain("eb71fd3d");

    fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith(INITIAL_TOKEN));

    fireEvent.click(screen.getByRole("button", { name: "Show full token" }));
    flush();
    expect(tokenDisplay.textContent).toBe(INITIAL_TOKEN);

    fireEvent.click(screen.getByRole("button", { name: "Refresh pairing token" }));
    await waitFor(() => expect(tokenDisplay.textContent).toContain("9f40c1a8"));
    expect(tokenDisplay.textContent).not.toContain(FRESH_TOKEN);

    const refreshCall = fetchSpy.mock.calls.find(([input]) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      return url.endsWith("/api/nodes/pairing-token");
    });
    expect(refreshCall).toBeTruthy();
    expect(JSON.parse(String(refreshCall?.[1]?.body))).toEqual({
      replaceToken: INITIAL_TOKEN,
    });
  });
});
