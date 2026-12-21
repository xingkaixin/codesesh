import { describe, expect, it } from "vitest";
import type { Message, SessionDetail } from "@codesesh/contract";
import {
  buildMultiSessionMarkdownFilename,
  buildSessionMarkdownFilename,
  formatMessageAsMarkdown,
  formatSessionAsMarkdown,
  formatSessionsAsMarkdown,
} from "./session-markdown";

function session(messages: Message[], overrides: Partial<SessionDetail> = {}): SessionDetail {
  return {
    reference: { agentName: "codex", sessionId: "session-1" },
    title: "Raw title",
    display_title: "Demo Session",
    directory: "/repo/codesesh",
    time_created: 1,
    stats: {
      message_count: messages.length,
      total_input_tokens: 0,
      total_output_tokens: 0,
      total_cost: 0,
    },
    messages,
    ...overrides,
  };
}

describe("formatSessionAsMarkdown", () => {
  it("uses a longer fence when tool text contains fenced Markdown", () => {
    const markdown = formatSessionAsMarkdown(
      session([
        {
          id: "assistant-1",
          role: "assistant",
          time_created: 1,
          parts: [
            {
              type: "tool",
              tool: "write",
              state: { status: "completed", output: "before\n```ts\nconst x = 1;\n```\nafter" },
            },
          ],
        },
      ]),
    );

    expect(markdown).toContain("````text\nbefore\n```ts\nconst x = 1;\n```\nafter\n````");
  });

  it("formats a single message with its role heading and parts", () => {
    const markdown = formatMessageAsMarkdown({
      id: "assistant-2",
      role: "assistant",
      time_created: 1,
      parts: [
        { type: "reasoning", text: "Check edge cases." },
        { type: "text", text: "Done." },
      ],
    });

    expect(markdown).toBe("## Assistant\n\n### Reasoning\n\nCheck edge cases.\n\nDone.");
  });

  it("builds a sanitized .md filename from the session title with sessionId fallback", () => {
    expect(
      buildSessionMarkdownFilename(session([], { display_title: "fix: auth / token? *bug*" })),
    ).toBe("fix-auth-token-bug.md");
    expect(buildSessionMarkdownFilename(session([], { display_title: "修复 登录问题" }))).toBe(
      "修复-登录问题.md",
    );
    expect(
      buildSessionMarkdownFilename(
        session([], {
          display_title: "///...",
          title: "///...",
          reference: { agentName: "codex", sessionId: "sess/42" },
        }),
      ),
    ).toBe("sess-42.md");
  });

  it("formats multiple sessions joined by horizontal rules", () => {
    const first = session(
      [
        {
          id: "m1",
          role: "user",
          time_created: 1,
          parts: [{ type: "text", text: "Hello one" }],
        },
      ],
      {
        display_title: "First Session",
        reference: { agentName: "codex", sessionId: "s1" },
      },
    );
    const second = session(
      [
        {
          id: "m2",
          role: "assistant",
          time_created: 2,
          parts: [{ type: "text", text: "Hello two" }],
        },
      ],
      {
        display_title: "Second Session",
        reference: { agentName: "claude", sessionId: "s2" },
      },
    );

    expect(formatSessionsAsMarkdown([])).toBe("");
    expect(formatSessionsAsMarkdown([first])).toBe(formatSessionAsMarkdown(first));
    expect(formatSessionsAsMarkdown([first, second])).toBe(
      `${formatSessionAsMarkdown(first)}\n---\n\n${formatSessionAsMarkdown(second)}`,
    );
  });

  it("builds a single-session or sanitized multi-session bundle filename", () => {
    const first = session([], { display_title: "Auth: Token / Fix?" });
    const second = session([], {
      display_title: "Second Session",
      reference: { agentName: "codex", sessionId: "s2" },
    });

    expect(buildMultiSessionMarkdownFilename([])).toBe("sessions.md");
    expect(buildMultiSessionMarkdownFilename([first])).toBe("Auth-Token-Fix.md");
    expect(buildMultiSessionMarkdownFilename([first, second])).toBe("codesesh-2-sessions.md");
    expect(buildMultiSessionMarkdownFilename([first, second], "fix: auth / bug?")).toBe(
      "fix-auth-bug-2-sessions.md",
    );
    expect(buildMultiSessionMarkdownFilename([first, second], "///...")).toBe(
      "codesesh-2-sessions.md",
    );
  });
});
