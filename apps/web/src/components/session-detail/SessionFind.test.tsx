import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Message, SessionDetail as Detail } from "@codesesh/contract";
import { createAgentCatalog } from "../../lib/agents";
import * as searchHighlightHelpers from "../../lib/search-highlight";
import { SessionDetail } from "../SessionDetail";
import { buildSessionDetailDisplayModel } from "./display-model";
import * as expandedItemsHelpers from "./ExpandedItemsRegistry";
import * as sessionFindHelpers from "./session-find";
import * as sessionFindBarHelpers from "./SessionFindBar";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function buildSession(messages: Message[], overrides: Partial<Detail> = {}): Detail {
  return {
    reference: { agentName: "claudecode", sessionId: "find-session" },
    title: "Find session",
    directory: "/repo",
    time_created: 1,
    stats: {
      message_count: overrides.message_total ?? messages.length,
      total_input_tokens: 0,
      total_output_tokens: 0,
      total_cost: 0,
    },
    messages,
    ...overrides,
  };
}

describe("Find in Session", () => {
  it("opens with f, cycles 1 / N across text and collapsed cards, auto-expands matches, and closes with Escape", async () => {
    const scrolled: string[] = [];
    vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (
      this: HTMLElement,
    ) {
      scrolled.push(this.id);
    });

    const session = buildSession([
      {
        id: "m0",
        role: "user",
        time_created: 1,
        parts: [{ type: "text", text: "Please check needleToken in the logs" }],
      },
      {
        id: "m1",
        role: "assistant",
        time_created: 2,
        parts: [
          { type: "reasoning", text: "Unrelated thinking" },
          {
            type: "tool",
            tool: "Bash",
            state: {
              status: "completed",
              input: { command: "grep needleToken" },
              output: "matched needleToken in output",
            },
          },
        ],
      },
      {
        id: "m2",
        role: "assistant",
        time_created: 3,
        parts: [
          {
            type: "plan",
            text: "Plan step to fix needleToken",
            approval_status: "success",
          },
        ],
      },
    ]);

    const view = render(<SessionDetail session={session} agentCatalog={createAgentCatalog([])} />);

    // Collapsed cards stay hidden before search.
    expect(view.container.textContent).not.toContain("matched needleToken in output");
    expect(view.container.textContent).not.toContain("Plan step to fix needleToken");

    fireEvent.keyDown(window, { key: "f" });
    const input = screen.getByRole("searchbox", { name: "Find in session" });
    fireEvent.change(input, { target: { value: "needleToken" } });

    expect(screen.getByText("1 / 3")).toBeTruthy();
    expect(view.container.textContent).toContain("matched needleToken in output");
    expect(view.container.textContent).toContain("Plan step to fix needleToken");
    expect(view.container.textContent).not.toContain("Unrelated thinking");
    expect(view.container.querySelectorAll("mark").length).toBeGreaterThanOrEqual(3);

    await waitFor(() => expect(scrolled).toContain("session-message-0"));

    // Enter advances to match 2 / 3 and 3 / 3, then wraps back to 1 / 3.
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("2 / 3")).toBeTruthy();
    expect(scrolled.at(-1)).toBe("tool-1-0");

    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("3 / 3")).toBeTruthy();
    expect(scrolled.at(-1)).toBe("session-message-2-block-0");

    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("1 / 3")).toBeTruthy();

    // Shift+Enter steps backward to 3 / 3.
    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
    expect(screen.getByText("3 / 3")).toBeTruthy();

    // Escape closes the bar, clears highlights, and prevents default so global Esc doesn't navigate away.
    const escEvent = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
    window.dispatchEvent(escEvent);
    expect(escEvent.defaultPrevented).toBe(true);
    await waitFor(() =>
      expect(screen.queryByRole("searchbox", { name: "Find in session" })).toBeNull(),
    );
    expect(view.container.querySelectorAll("mark")).toHaveLength(0);
  });

  it("queries backend matches for paged sessions and auto-loads pages when jumping to an unpaged hit", async () => {
    const scrolled: string[] = [];
    vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (
      this: HTMLElement,
    ) {
      scrolled.push(this.id);
    });

    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(JSON.stringify({ messageIndices: [0, 3] }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );

    const page1Messages: Message[] = [
      {
        id: "m0",
        role: "user",
        time_created: 1,
        parts: [{ type: "text", text: "First needleToken on page 1" }],
      },
      {
        id: "m1",
        role: "assistant",
        time_created: 2,
        parts: [{ type: "text", text: "Filler reply" }],
      },
    ];
    const page2Messages: Message[] = [
      ...page1Messages,
      {
        id: "m2",
        role: "user",
        time_created: 3,
        parts: [{ type: "text", text: "Another filler message" }],
      },
      {
        id: "m3",
        role: "assistant",
        time_created: 4,
        parts: [
          {
            type: "tool",
            tool: "Read",
            state: {
              status: "completed",
              input: { file_path: "/repo/deep.ts" },
              output: "Deep page needleToken hit",
            },
          },
        ],
      },
    ];

    const loadMore = vi.fn();
    const catalog = createAgentCatalog([]);
    const initialSession = buildSession(page1Messages, {
      reference: { sourceNodeId: "worker-a", agentName: "claudecode", sessionId: "paged-1" },
      message_total: 4,
    });

    const view = render(
      <SessionDetail
        session={initialSession}
        agentCatalog={catalog}
        messagePaging={{ loading: false, failed: false, loadMore }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: /Find in session/i }));
    const input = screen.getByRole("searchbox", { name: "Find in session" });
    fireEvent.change(input, { target: { value: "needleToken" } });

    await waitFor(() => {
      expect(fetchSpy).toHaveBeenCalledWith(
        "/api/sessions/nodes/worker-a/claudecode/paged-1/matches?q=needleToken",
        expect.objectContaining({ signal: expect.any(AbortSignal) }),
      );
      expect(screen.getByText("1 / 2")).toBeTruthy();
    });

    // Jumping to the second match (index 3, unpaged) triggers loadMore automatically.
    fireEvent.click(screen.getByRole("button", { name: "Next match" }));
    await waitFor(() => expect(loadMore).toHaveBeenCalledTimes(1));
    expect(screen.getByText("2 / 2")).toBeTruthy();

    // Once page 2 arrives, the unpaged tool card expands and scrolls into view.
    view.rerender(
      <SessionDetail
        session={buildSession(page2Messages, {
          reference: { sourceNodeId: "worker-a", agentName: "claudecode", sessionId: "paged-1" },
          message_total: 4,
        })}
        agentCatalog={catalog}
      />,
    );

    await waitFor(() => expect(scrolled).toContain("tool-3-0"));
    expect(view.container.textContent).toContain("Deep page needleToken hit");
    expect(screen.getByText("2 / 2")).toBeTruthy();
  });

  it("performs a single scan per settled query on 500 loaded messages without running collectMatchedCollapsibleKeys", () => {
    vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(() => {});

    const messages: Message[] = Array.from({ length: 500 }, (_, index) => ({
      id: `m${index}`,
      role: "assistant" as const,
      time_created: index + 1,
      parts: [
        {
          type: "tool" as const,
          tool: "Bash",
          state: {
            status: "completed" as const,
            input: { command: `run step ${index}` },
            output: index % 20 === 0 ? `matched needle500 in message ${index}` : `ok ${index}`,
          },
        },
      ],
    }));

    const scanSpy = vi.spyOn(sessionFindHelpers, "scanLoadedSessionFind");
    const collectKeysSpy = vi.spyOn(expandedItemsHelpers, "collectMatchedCollapsibleKeys");

    const session = buildSession(messages, {
      reference: { agentName: "claudecode", sessionId: "find-500" },
    });

    render(<SessionDetail session={session} agentCatalog={createAgentCatalog([])} />);

    fireEvent.keyDown(window, { key: "f" });
    const input = screen.getByRole("searchbox", { name: "Find in session" });

    scanSpy.mockClear();
    collectKeysSpy.mockClear();

    fireEvent.change(input, { target: { value: "needle500" } });

    expect(screen.getByText("1 / 25")).toBeTruthy();
    expect(scanSpy).toHaveBeenCalledTimes(1);
    expect(collectKeysSpy).not.toHaveBeenCalled();

    // Stepping through matches reuses the already-collected collapsible keys with zero additional scans.
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("2 / 25")).toBeTruthy();
    expect(scanSpy).toHaveBeenCalledTimes(1);
    expect(collectKeysSpy).not.toHaveBeenCalled();
  });

  it("preserves exact semantics for quoted phrases, OR queries, tool object keys, and MAX_NON_TARGET_AUTO_EXPAND", () => {
    const messages: Message[] = [
      {
        id: "m0",
        role: "assistant",
        time_created: 1,
        parts: [
          {
            type: "tool",
            tool: "Bash",
            state: {
              status: "completed",
              input: { secretObjectKey: "plain value" },
              output: "quoted exact phrase and alphaToken",
            },
          },
        ],
      },
      ...Array.from({ length: 24 }, (_, idx) => ({
        id: `m${idx + 1}`,
        role: "assistant" as const,
        time_created: idx + 2,
        parts: [
          {
            type: "tool" as const,
            tool: "Read",
            state: {
              status: "completed" as const,
              input: { file_path: `/repo/file-${idx}.ts` },
              output: `betaToken card ${idx}`,
            },
          },
        ],
      })),
    ];

    const displayModel = buildSessionDetailDisplayModel({
      messages,
      agentName: "claudecode",
    });
    const filteredMessages = displayModel.select(displayModel.toc.filterIds).messages;

    // Quoted phrase match
    const quotedScan = sessionFindHelpers.scanLoadedSessionFind(filteredMessages, '"exact phrase"');
    expect(quotedScan.matches.map((m) => m.displayMessageIndex)).toEqual([0]);
    expect(
      expandedItemsHelpers.selectMatchedCollapsibleKeys(
        quotedScan.matchedCollapsibleKeysByMessage,
        0,
      ),
    ).toEqual(
      expandedItemsHelpers.collectMatchedCollapsibleKeys(filteredMessages, '"exact phrase"', 0),
    );

    // OR query + MAX_NON_TARGET_AUTO_EXPAND (20 non-target + target priority)
    const orScan = sessionFindHelpers.scanLoadedSessionFind(
      filteredMessages,
      "alphaToken OR betaToken",
    );
    expect(orScan.matches).toHaveLength(25);
    const keysForTarget24 = expandedItemsHelpers.selectMatchedCollapsibleKeys(
      orScan.matchedCollapsibleKeysByMessage,
      24,
    );
    expect(keysForTarget24).toEqual(
      expandedItemsHelpers.collectMatchedCollapsibleKeys(
        filteredMessages,
        "alphaToken OR betaToken",
        24,
      ),
    );
    // 1 target card (message 24) + 20 non-target cards = 21 total
    expect(keysForTarget24).toHaveLength(21);
    expect(keysForTarget24[0]).toBe("tool-24-0");

    // Object key matching in tool payload auto-expands the tool card just like collectMatchedCollapsibleKeys
    const keyScan = sessionFindHelpers.scanLoadedSessionFind(filteredMessages, "secretObjectKey");
    expect(keyScan.matches).toHaveLength(0);
    expect(
      expandedItemsHelpers.selectMatchedCollapsibleKeys(
        keyScan.matchedCollapsibleKeysByMessage,
        undefined,
      ),
    ).toEqual(
      expandedItemsHelpers.collectMatchedCollapsibleKeys(
        filteredMessages,
        "secretObjectKey",
        undefined,
      ),
    );
    expect(keyScan.matchedCollapsibleKeysByMessage).toEqual([
      { displayMessageIndex: 0, keys: ["tool-0-0"] },
    ]);
  });

  it("defers highlightQuery to MarkdownContent and shows pending searching state until deferred query settles", () => {
    vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(() => {});

    const findBarRenders: Array<{ query: string; searching: boolean; matchCount: number }> = [];
    const originalFindBar = sessionFindBarHelpers.SessionFindBar;
    vi.spyOn(sessionFindBarHelpers, "SessionFindBar").mockImplementation((props) => {
      findBarRenders.push({
        query: props.query,
        searching: props.searching,
        matchCount: props.matchCount,
      });
      return originalFindBar(props);
    });

    const highlightPatternCalls: Array<string | undefined> = [];
    const originalBuildHighlightPattern = searchHighlightHelpers.buildHighlightPattern;
    vi.spyOn(searchHighlightHelpers, "buildHighlightPattern").mockImplementation((query) => {
      highlightPatternCalls.push(query);
      return originalBuildHighlightPattern(query);
    });

    const session = buildSession([
      {
        id: "m0",
        role: "user",
        time_created: 1,
        parts: [{ type: "text", text: "Deferred highlight needleToken in markdown body" }],
      },
    ]);

    const view = render(<SessionDetail session={session} agentCatalog={createAgentCatalog([])} />);

    fireEvent.keyDown(window, { key: "f" });
    const input = screen.getByRole("searchbox", { name: "Find in session" });

    findBarRenders.length = 0;
    highlightPatternCalls.length = 0;

    fireEvent.change(input, { target: { value: "needleToken" } });

    // Urgent render shows synchronous query with searching=true while deferredQuery is still "";
    // deferred render settles with searching=false and matchCount=1.
    expect(findBarRenders[0]).toEqual({ query: "needleToken", searching: true, matchCount: 0 });
    expect(findBarRenders.at(-1)).toEqual({
      query: "needleToken",
      searching: false,
      matchCount: 1,
    });

    // MarkdownContent only built highlight patterns for the settled deferred query (not during the urgent render).
    expect(highlightPatternCalls.filter((q) => q === "needleToken").length).toBeGreaterThanOrEqual(
      1,
    );
    expect(view.container.querySelectorAll("mark").length).toBeGreaterThanOrEqual(1);
  });

  it("preserves standalone collectMatchedCollapsibleKeys for global search highlightQuery when find is inactive", () => {
    const collectKeysSpy = vi.spyOn(expandedItemsHelpers, "collectMatchedCollapsibleKeys");

    const session = buildSession([
      {
        id: "m0",
        role: "assistant",
        time_created: 1,
        parts: [
          {
            type: "tool",
            tool: "Bash",
            state: {
              status: "completed",
              input: { command: "echo test" },
              output: "globalSearchHit output",
            },
          },
        ],
      },
    ]);

    const view = render(
      <SessionDetail
        session={session}
        agentCatalog={createAgentCatalog([])}
        highlightQuery="globalSearchHit"
      />,
    );

    expect(collectKeysSpy).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("searchbox", { name: "Find in session" })).toBeNull();
    expect(view.container.textContent).toContain("globalSearchHit output");
    expect(view.container.querySelectorAll("mark").length).toBeGreaterThanOrEqual(1);
  });
});
