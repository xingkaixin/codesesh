import { describe, expect, it } from "vitest";
import type { AgentInfo, SessionHead } from "@codesesh/contract";
import {
  buildSessionIndexes,
  buildSidebarSessionLookup,
  getProjectAgentKey,
  getSessionHeadReferenceKey,
  getSessionReferenceKey,
} from "./session-indexes";

const agents: AgentInfo[] = [
  {
    name: "codex",
    displayName: "Codex",
    count: 3,
    icon: "/codex.svg",
    resumeCommandPrefix: "codex resume",
  },
  {
    name: "claude",
    displayName: "Claude",
    count: 1,
    icon: "/claude.svg",
    resumeCommandPrefix: "claude --resume",
  },
];

function createSession(
  overrides: Partial<SessionHead> & Pick<SessionHead, "reference" | "title">,
): SessionHead {
  return {
    reference: overrides.reference,
    title: overrides.title,
    directory: overrides.directory ?? "/workspace/a",
    project_identity: overrides.project_identity,
    time_created: overrides.time_created ?? 1,
    time_updated: overrides.time_updated,
    stats: overrides.stats ?? {
      message_count: 1,
      total_input_tokens: 2,
      total_output_tokens: 3,
      total_cost: 0,
    },
    smart_tags: overrides.smart_tags,
  };
}

describe("session indexes", () => {
  it("indexes sessions once by route, agent, project, and activity order", () => {
    const projectA = { kind: "path" as const, key: "/workspace/a", displayName: "Project A" };
    const projectB = { kind: "path" as const, key: "/workspace/b", displayName: "Project B" };
    const oldCodex = createSession({
      reference: { agentName: "codex", sessionId: "old" },
      title: "Old",
      project_identity: projectA,
      time_updated: 100,
    });
    const claude = createSession({
      reference: { agentName: "claude", sessionId: "claude" },
      title: "Claude",
      project_identity: projectA,
      time_updated: 200,
    });
    const newCodex = createSession({
      reference: { agentName: "codex", sessionId: "new" },
      title: "New",
      project_identity: projectA,
      time_updated: 300,
    });
    const otherCodex = createSession({
      reference: { agentName: "codex", sessionId: "other" },
      title: "Other",
      directory: "/workspace/b",
      project_identity: projectB,
      time_updated: 400,
    });

    const indexes = buildSessionIndexes([oldCodex, claude, newCodex, otherCodex], agents);

    expect(
      indexes.byRouteKey.get(getSessionReferenceKey({ agentName: "CoDeX", sessionId: "old" })),
    ).toBe(oldCodex);
    expect(indexes.byAgent.get("codex")?.map((session) => session.reference.sessionId)).toEqual([
      "other",
      "new",
      "old",
    ]);
    expect(
      indexes.byProjectIdentityKey
        .get("path:/workspace/a")
        ?.map((session) => session.reference.sessionId),
    ).toEqual(["new", "claude", "old"]);
    expect(
      indexes.byProjectAgentKey
        .get(getProjectAgentKey("path:/workspace/a", "codex"))
        ?.map((session) => session.reference.sessionId),
    ).toEqual(["new", "old"]);
    expect(indexes.sessionsByActivity.map((session) => session.reference.sessionId)).toEqual([
      "other",
      "new",
      "claude",
      "old",
    ]);
    expect(indexes.landingSessions.map((session) => session.reference.sessionId)).toEqual([
      "old",
      "claude",
      "new",
      "other",
    ]);
    expect(
      indexes.byLandingAgent.get("codex")?.map((session) => session.reference.sessionId),
    ).toEqual(["old", "new", "other"]);
    expect(indexes.projectOptions).toEqual([
      {
        key: "path:/workspace/a",
        identityKind: "path",
        identityKey: "/workspace/a",
        label: "Project A",
        count: 3,
      },
      {
        key: "path:/workspace/b",
        identityKind: "path",
        identityKey: "/workspace/b",
        label: "Project B",
        count: 1,
      },
    ]);
  });

  it("keeps equal session ids from different agents in separate sidebar entries", () => {
    const first = createSession({
      reference: { agentName: "codex", sessionId: "same" },
      title: "First",
    });
    const duplicate = createSession({
      reference: { agentName: "claude", sessionId: "same" },
      title: "Duplicate",
    });
    const next = createSession({
      reference: { agentName: "codex", sessionId: "next" },
      title: "Next",
    });

    const lookup = buildSidebarSessionLookup([first, duplicate, next]);

    expect(lookup.byReference.get(getSessionHeadReferenceKey(first))).toBe(first);
    expect(lookup.indexByReference.get(getSessionHeadReferenceKey(first))).toBe(0);
    expect(lookup.byReference.get(getSessionHeadReferenceKey(duplicate))).toBe(duplicate);
    expect(lookup.indexByReference.get(getSessionHeadReferenceKey(duplicate))).toBe(1);
    expect(lookup.byReference.get(getSessionHeadReferenceKey(next))).toBe(next);
    expect(lookup.indexByReference.get(getSessionHeadReferenceKey(next))).toBe(2);
  });

  it("prefers ProjectGroup displayName and upgrades tail fallbacks for project options", () => {
    const fallbackSession = createSession({
      reference: { agentName: "codex", sessionId: "fallback" },
      title: "Fallback",
      project_identity: {
        kind: "git_remote",
        key: "github.com/xingkaixin/codesesh",
        displayName: "codesesh",
      },
    });
    const indexedWithGroups = buildSessionIndexes([fallbackSession], agents, [
      {
        identityKind: "git_remote",
        identityKey: "github.com/xingkaixin/codesesh",
        displayName: "codesesh-monorepo",
      },
    ]);
    expect(indexedWithGroups.projectOptions[0]?.label).toBe("codesesh-monorepo");

    const namedSession = createSession({
      reference: { agentName: "codex", sessionId: "named" },
      title: "Named",
      project_identity: {
        kind: "git_remote",
        key: "github.com/xingkaixin/codesesh",
        displayName: "codesesh-monorepo",
      },
    });
    const indexedWithoutGroups = buildSessionIndexes([fallbackSession, namedSession], agents);
    expect(indexedWithoutGroups.projectOptions[0]?.label).toBe("codesesh-monorepo");
  });
});
