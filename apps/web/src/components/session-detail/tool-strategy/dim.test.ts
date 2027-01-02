import type { ToolPart } from "@codesesh/contract";
import { describe, expect, it } from "vitest";
import { getToolDisplayStrategy, normalizeToolState } from "./index";

function strategyFor(part: ToolPart, baseDirectory = "/repo") {
  return getToolDisplayStrategy("dim", part, normalizeToolState(part), baseDirectory);
}

describe("Dim tool display strategy", () => {
  it("renders exec with title, exit code, wall time, and non-default workdir", () => {
    const strategy = strategyFor({
      type: "tool",
      tool: "exec",
      state: {
        status: "completed",
        input: {
          command: "git status",
          title: "Check git status",
          cwd: "/repo/crates",
        },
        output: "On branch main\n",
        metadata: {
          exitCode: 0,
          wallTimeMs: 596,
          cwd: "/repo/crates",
        },
      },
    });

    expect(strategy.title).toBe("exec");
    expect(strategy.secondaryText).toBe("Check git status (git status)");
    expect(strategy.details).toEqual([
      { label: "Workdir", value: "crates" },
      { label: "Exit code", value: "0" },
      { label: "Wall time", value: "596 ms" },
    ]);
    expect(strategy.outputContent).toMatchObject({ kind: "plain", text: "On branch main" });
  });

  it("renders read output without tab line numbers and highlights by path", () => {
    const strategy = strategyFor({
      type: "tool",
      tool: "read",
      state: {
        status: "completed",
        input: { path: "/repo/src/app.ts", offset: 1, limit: 20 },
        output: "1\tconst answer = 42;\n2\texport default answer;\n",
        metadata: { totalLines: 2 },
      },
    });

    expect(strategy.title).toBe("read");
    expect(strategy.secondaryText).toBe("src/app.ts");
    expect(strategy.outputContent).toEqual({
      kind: "plain",
      text: "const answer = 42;\nexport default answer;",
      language: "typescript",
      isCode: true,
    });
  });

  it("renders edit structured diffs from unified hunks or edits array", () => {
    const fromHunks = strategyFor({
      type: "tool",
      tool: "edit",
      state: {
        status: "completed",
        input: {
          path: "/repo/src/lib.rs",
          edits: [{ oldText: "old", newText: "new" }],
        },
        output: "Edited",
        metadata: {
          hunks: "@@ -1,1 +1,1 @@\n-old\n+new\n",
        },
      },
    });

    expect(fromHunks.outputContent).toEqual({
      kind: "structured-diff",
      blocks: [
        {
          label: "lib.rs · src/lib.rs",
          lines: [
            { type: "context", text: "@@ -1,1 +1,1 @@" },
            { type: "remove", text: "old" },
            { type: "add", text: "new" },
          ],
        },
      ],
    });

    const fromEdits = strategyFor({
      type: "tool",
      tool: "edit",
      state: {
        status: "completed",
        input: {
          path: "/repo/src/lib.rs",
          edits: [{ oldText: "let x = 1;", newText: "let x = 2;" }],
        },
        output: "Edited",
      },
    });

    expect(fromEdits.outputContent).toMatchObject({ kind: "structured-diff" });
  });

  it("renders ask_user questions with App Server array answers", () => {
    const strategy = strategyFor({
      type: "tool",
      tool: "ask_user",
      state: {
        status: "completed",
        input: {
          questions: [
            {
              id: "1",
              header: "Channel",
              question: "Which channel?",
              options: [{ label: "Alpha (Recommended)" }, { label: "Beta" }],
            },
          ],
        },
        output: "Answered",
        metadata: {
          answers: [{ questionId: "1", selected: ["Alpha"] }],
        },
      },
    });

    expect(strategy.title).toBe("ask_user");
    expect(strategy.secondaryText).toBe("Alpha");
    expect(strategy.outputContent).toEqual({
      kind: "question-list",
      questions: [
        {
          header: "Channel",
          question: "Which channel?",
          options: [
            { label: "Alpha", description: undefined, recommended: true },
            { label: "Beta", description: undefined, recommended: undefined },
          ],
          answers: ["Alpha"],
          unansweredLabel: undefined,
        },
      ],
    });
  });

  it("renders run_js as javascript code execution and agent delegation details", () => {
    const js = strategyFor({
      type: "tool",
      tool: "run_js",
      state: {
        status: "completed",
        input: {
          title: "Inspect files",
          code: "return await tools.call('glob', { pattern: '*' });",
        },
        output: '["README.md"]',
      },
    });

    expect(js.title).toBe("run_js");
    expect(js.secondaryText).toBe("Inspect files");
    expect(js.outputContent).toMatchObject({
      kind: "code-execution",
      language: "javascript",
      failed: false,
    });

    const agent = strategyFor({
      type: "tool",
      tool: "agent",
      state: {
        status: "completed",
        input: {
          action: "request",
          title: "Review diff",
          profile: { name: "Reviewer" },
          modelId: "gpt-5",
        },
        output: "Done",
        metadata: { sessionId: "child-1", status: "completed" },
      },
    });

    expect(agent.title).toBe("agent · request");
    expect(agent.secondaryText).toBe("Reviewer · Review diff");
    expect(agent.details).toEqual([
      { label: "Agent", value: "Reviewer" },
      { label: "Model", value: "gpt-5" },
      { label: "Status", value: "completed" },
      { label: "Session ID", value: "child-1" },
    ]);
  });
});
