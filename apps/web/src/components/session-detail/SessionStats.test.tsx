import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { SessionDetail } from "@codesesh/contract";
import { SAMPLE_SESSION_HEAD } from "@codesesh/contract/test-fixtures";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { SessionStats } from "./SessionStats";
import type { SessionDetailToc } from "./toc";

function makeToc(overrides?: Partial<SessionDetailToc>): SessionDetailToc {
  return {
    filterIds: new Set(["user", "agent_message", "tool:bash", "tool:read"]),
    counts: {
      user: 6,
      agent_message: 22,
      thinking: 0,
      plan: 0,
      tools_all: 14,
    },
    tools: [
      { id: "tool:read", toolKey: "read", label: "Read", count: 6, kind: "read" },
      { id: "tool:bash", toolKey: "bash", label: "Bash", count: 8, kind: "execute" },
      { id: "tool:edit", toolKey: "edit", label: "Edit", count: 2, kind: "write" },
    ],
    maxToolCount: 8,
    totalUnitCount: 44,
    ...overrides,
  };
}

function makeSession(overrides?: Partial<SessionDetail>): SessionDetail {
  const messages = Array.from({ length: 28 }, (_, index) => ({
    id: `m-${index}`,
    role: index < 6 ? ("user" as const) : ("assistant" as const),
    time_created: index + 1,
    parts: [{ type: "text" as const, text: `Message ${index}` }],
  }));
  return {
    ...SAMPLE_SESSION_HEAD,
    message_total: 28,
    stats: {
      message_count: 28,
      total_input_tokens: 1_000_000,
      total_output_tokens: 200_000,
      total_tokens: 1_200_000,
      total_cache_read_tokens: 1_032_000,
      total_cost: 1.42,
      cost_source: "estimated",
    },
    messages,
    ...overrides,
  };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("SessionStats", () => {
  it("renders compact metrics with hover, press, and keyboard breakdown tooltips", () => {
    const session = makeSession();
    render(<SessionStats session={session} toc={makeToc()} />);

    expect(screen.getByText("28")).toBeTruthy();
    expect(screen.getByText("(6/22)")).toBeTruthy();
    expect(screen.getByText("16")).toBeTruthy();
    expect(screen.getByText("1.2M")).toBeTruthy();
    expect(screen.getByText("· 86%")).toBeTruthy();
    expect(screen.getByText("$1.42")).toBeTruthy();
    expect(screen.getByText("Estimated")).toBeTruthy();

    const messagesButton = screen.getByText("(6/22)").closest("button")!;
    fireEvent.pointerEnter(messagesButton.parentElement!, { pointerType: "mouse" });
    fireEvent.mouseEnter(messagesButton.parentElement!);
    fireEvent.mouseMove(messagesButton.parentElement!);
    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(screen.getByRole("tooltip").textContent).toBe("You 6 · Agent 22");

    fireEvent.mouseLeave(messagesButton.parentElement!, { relatedTarget: document.body });
    fireEvent.pointerLeave(messagesButton.parentElement!, { pointerType: "mouse" });
    const toolsButton = screen.getByText("16").closest("button")!;
    fireEvent.click(toolsButton);
    expect(screen.getByRole("tooltip").textContent).toBe("Bash 8 · Read 6");

    // Touch tap emits pointerleave before click; a second tap should toggle closed.
    fireEvent.pointerLeave(toolsButton.parentElement!, { pointerType: "touch" });
    fireEvent.click(toolsButton);
    expect(screen.queryByRole("tooltip")).toBeNull();

    fireEvent.click(toolsButton);
    expect(screen.getByRole("tooltip").textContent).toBe("Bash 8 · Read 6");

    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole("tooltip")).toBeNull();

    const tokensButton = screen.getByText("· 86%").closest("button")!;
    fireEvent.pointerEnter(tokensButton.parentElement!, { pointerType: "mouse" });
    fireEvent.mouseEnter(tokensButton.parentElement!);
    expect(screen.getByRole("tooltip").textContent).toBe("Cache hit 86%");

    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("tooltip")).toBeNull();
  });

  it("shows partial-load tooltips and omits cache hit or estimated badge when not applicable", () => {
    const session = makeSession({
      message_total: 28,
      messages: [
        { id: "m-1", role: "user", time_created: 1, parts: [{ type: "text", text: "Hi" }] },
        { id: "m-2", role: "assistant", time_created: 2, parts: [{ type: "text", text: "Hello" }] },
      ],
      stats: {
        message_count: 28,
        total_input_tokens: 0,
        total_output_tokens: 0,
        total_tokens: 0,
        total_cache_read_tokens: 0,
        total_cost: 0,
        cost_source: "recorded",
      },
    });
    const toc = makeToc({
      counts: { user: 1, agent_message: 1, thinking: 0, plan: 0, tools_all: 0 },
      tools: [],
    });

    render(<SessionStats session={session} toc={toc} />);

    expect(screen.queryByText("(1/1)")).toBeNull();
    expect(screen.queryByText("Estimated")).toBeNull();
    expect(screen.queryByText(/%/)).toBeNull();

    const messagesFocusTarget = screen.getByText("28").closest("button") as HTMLElement;
    vi.spyOn(messagesFocusTarget, "matches").mockReturnValue(true);
    fireEvent.focus(messagesFocusTarget);
    act(() => {
      vi.advanceTimersByTime(300);
    });
    expect(screen.getByRole("tooltip").textContent).toBe("From 2 of 28 loaded messages");
    expect(messagesFocusTarget.getAttribute("aria-describedby")).toBeTruthy();
  });
});
