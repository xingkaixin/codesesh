import { createSignal, flush } from "solid-js";
import { cleanup, renderHook } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createSessionIdentity, type SessionHead } from "@codesesh/contract";
import { buildSidebarSessionLookup, getSessionHeadReferenceKey } from "../lib/session-indexes";
import type { ViewState } from "../lib/view-state";
import {
  useSidebarKeyboardNavigation,
  type SidebarKeyboardNavigationOptions,
} from "./useSidebarKeyboardNavigation";

afterEach(cleanup);

function makeSession(id: string, agentName = "codex"): SessionHead {
  return {
    ...createSessionIdentity({ agentName, sessionId: id }),
    title: id,
    directory: "/workspace",
    time_created: 1,
    stats: {
      message_count: 1,
      total_input_tokens: 0,
      total_output_tokens: 0,
      total_cost: 0,
    },
  };
}

const sessions = [makeSession("s1"), makeSession("s2"), makeSession("s3")];

function makeDeps(
  overrides: Partial<SidebarKeyboardNavigationOptions> = {},
): SidebarKeyboardNavigationOptions {
  return {
    viewState: {
      mode: "root",
      activeAgentKey: null,
      activeSessionId: null,
    } satisfies ViewState,
    sessions,
    sessionLookup: buildSidebarSessionLookup(sessions),
    isSearchMode: false,
    shortcutHelpOpen: false,
    onOpenSession: vi.fn(),
    ...overrides,
  };
}

function dispatchKey(key: string, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  window.dispatchEvent(event);
  flush();
  return event;
}

describe("useSidebarKeyboardNavigation", () => {
  it("uses the session reference when native ids overlap", () => {
    const codex = makeSession("same");
    const claude = makeSession("same", "claude");
    const projectSessions = [codex, claude];
    const deps = makeDeps({
      sessions: projectSessions,
      sessionLookup: buildSidebarSessionLookup(projectSessions),
      viewState: {
        mode: "session",
        activeAgentKey: "claude",
        activeSessionId: "same",
      } satisfies ViewState,
    });
    const { result } = renderHook(() => useSidebarKeyboardNavigation(deps));

    expect(result.selectedSessionReference).toBe(getSessionHeadReferenceKey(claude));
    dispatchKey("Enter");
    expect(deps.onOpenSession).toHaveBeenCalledWith(claude);
  });

  it("does not hijack Enter when focus is on an interactive control", () => {
    const deps = makeDeps({
      viewState: {
        mode: "session",
        activeAgentKey: "codex",
        activeSessionId: "s1",
      } satisfies ViewState,
    });
    renderHook(() => useSidebarKeyboardNavigation(deps));

    const button = document.createElement("button");
    const link = document.createElement("a");
    link.href = "/projects";
    const menuItem = document.createElement("div");
    menuItem.setAttribute("role", "menuitem");
    document.body.append(button, link, menuItem);

    for (const target of [button, link, menuItem]) {
      const event = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
      target.dispatchEvent(event);
      flush();
      expect(event.defaultPrevented).toBe(false);
    }

    expect(deps.onOpenSession).not.toHaveBeenCalled();

    button.remove();
    link.remove();
    menuItem.remove();
  });

  it("moves selection with j/k/g/G when enabled and ignores them when singleKeyShortcutsEnabled is false while keeping Enter active", () => {
    const [singleKeyShortcutsEnabled, setSingleKeyShortcutsEnabled] = createSignal(true);
    const baseDeps = makeDeps();
    const deps: SidebarKeyboardNavigationOptions = {
      ...baseDeps,
      get singleKeyShortcutsEnabled() {
        return singleKeyShortcutsEnabled();
      },
    };
    const { result } = renderHook(() => useSidebarKeyboardNavigation(deps));

    expect(dispatchKey("j").defaultPrevented).toBe(true);
    expect(result.selectedSessionReference).toBe(getSessionHeadReferenceKey(sessions[0]!));
    expect(dispatchKey("G").defaultPrevented).toBe(true);
    expect(result.selectedSessionReference).toBe(getSessionHeadReferenceKey(sessions[2]!));
    expect(dispatchKey("k").defaultPrevented).toBe(true);
    expect(result.selectedSessionReference).toBe(getSessionHeadReferenceKey(sessions[1]!));
    expect(dispatchKey("g").defaultPrevented).toBe(true);
    expect(result.selectedSessionReference).toBe(getSessionHeadReferenceKey(sessions[0]!));

    setSingleKeyShortcutsEnabled(false);
    flush();

    for (const key of ["j", "k", "g", "G"]) {
      expect(dispatchKey(key).defaultPrevented).toBe(false);
    }
    expect(result.selectedSessionReference).toBe(getSessionHeadReferenceKey(sessions[0]!));

    // Enter still opens the selected session when single-key shortcuts are disabled.
    expect(dispatchKey("Enter").defaultPrevented).toBe(true);
    expect(baseDeps.onOpenSession).toHaveBeenCalledWith(sessions[0]);
  });
});
