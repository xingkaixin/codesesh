import { describe, expect, it } from "vitest";
import type { Message, SessionDetail } from "@codesesh/contract";
import {
  buildSessionMarkdownFilename,
  formatMessageAsMarkdown,
  formatSessionAsMarkdown,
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
        { type: "image", mime_type: "image/png" },
      ],
    });

    expect(markdown).toBe(
      "## Assistant\n\n### Reasoning\n\nCheck edge cases.\n\nDone.\n\n_Embedded image (image/png) omitted._",
    );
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
});
