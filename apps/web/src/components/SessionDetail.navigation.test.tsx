import { createSignal, flush } from "solid-js";
import { cleanup, render, waitFor } from "@solidjs/testing-library";
import { afterEach, expect, it, vi } from "vitest";
import type { SessionDetail as Detail } from "@codesesh/contract";
import { createAgentCatalog } from "../lib/agents";
import { SessionDetail } from "./SessionDetail";
import { VIRTUALIZED_MESSAGE_THRESHOLD } from "./session-detail/MessageList";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("opens an offscreen match and keeps the reader position on append", async () => {
  vi.stubGlobal("innerHeight", 0);
  vi.spyOn(window, "scrollTo").mockImplementation(() => undefined);
  const scrolled: string[] = [];
  vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (
    this: HTMLElement,
  ) {
    scrolled.push(this.id);
  });
  const baseSession: Detail = {
    reference: { agentName: "codex", sessionId: "search-target" },
    title: "Search target",
    directory: "/repo",
    time_created: 1,
    stats: { message_count: 100, total_input_tokens: 0, total_output_tokens: 0, total_cost: 0 },
    messages: Array.from({ length: VIRTUALIZED_MESSAGE_THRESHOLD + 10 }, (_, index) => ({
      id: "duplicate",
      role: "user",
      time_created: index + 1,
      parts: [{ type: "text", text: `Message ${index}` }],
    })),
  };
  const target = VIRTUALIZED_MESSAGE_THRESHOLD + 5;
  const catalog = createAgentCatalog([]);
  const [session, setSession] = createSignal<Detail>(baseSession);
  const [targetIndex, setTargetIndex] = createSignal(target);

  render(() => (
    <SessionDetail session={session()} agentCatalog={catalog} targetMessageIndex={targetIndex()} />
  ));

  await waitFor(() => expect(scrolled).toContain(`session-message-${target}`));
  const scrollCount = scrolled.length;

  setSession({
    ...baseSession,
    messages: [...baseSession.messages, { ...baseSession.messages[0]!, id: "appended" }],
  });
  flush();
  expect(scrolled).toHaveLength(scrollCount);

  setSession(baseSession);
  setTargetIndex(2);
  flush();
  await waitFor(() => expect(scrolled.at(-1)).toBe("session-message-2"));
});
