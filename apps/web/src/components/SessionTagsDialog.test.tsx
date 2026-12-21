import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SessionTagsDialog } from "./SessionTagsDialog";

afterEach(cleanup);

function renderWithQueryClient(ui: React.ReactElement) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(<QueryClientProvider client={client}>{ui}</QueryClientProvider>);
}

describe("SessionTagsDialog", () => {
  it("normalizes, deduplicates, adds from autocomplete, removes tags, and saves", async () => {
    const onSave = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();

    renderWithQueryClient(
      <SessionTagsDialog
        target={{
          agentKey: "codex",
          sessionId: "session-1",
          title: "Investigate login race",
          customTags: ["sprint-42"],
        }}
        availableTags={[
          { tag: "sprint-42", count: 3 },
          { tag: "release-blocker", count: 2 },
          { tag: "customer-acme", count: 1 },
        ]}
        onClose={onClose}
        onSave={onSave}
      />,
    );

    const input = screen.getByRole("textbox", { name: "Add tag" });
    fireEvent.change(input, { target: { value: "  P0-Urgent  " } });
    fireEvent.keyDown(input, { key: "Enter" });

    // Duplicate of existing tag should not create a second entry.
    fireEvent.change(input, { target: { value: "SPRINT-42" } });
    fireEvent.keyDown(input, { key: "Enter" });

    // Click an autocomplete suggestion.
    fireEvent.click(screen.getByRole("button", { name: /release-blocker/i }));

    // Remove the original tag.
    fireEvent.click(screen.getByRole("button", { name: "Remove tag sprint-42" }));

    // Leave a draft value in the input to verify Save commits it too.
    fireEvent.change(input, { target: { value: "follow-up" } });
    fireEvent.click(screen.getByRole("button", { name: "Save tags" }));

    await waitFor(() =>
      expect(onSave).toHaveBeenCalledWith(["p0-urgent", "release-blocker", "follow-up"]),
    );
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("displays an error message when saving fails", async () => {
    const onSave = vi.fn().mockRejectedValue(new Error("State database unavailable"));
    const onClose = vi.fn();

    renderWithQueryClient(
      <SessionTagsDialog
        target={{
          agentKey: "codex",
          sessionId: "session-2",
          title: "Another session",
          customTags: [],
        }}
        availableTags={[]}
        onClose={onClose}
        onSave={onSave}
      />,
    );

    const input = screen.getByRole("textbox", { name: "Add tag" });
    fireEvent.change(input, { target: { value: "needs-review" } });
    fireEvent.click(screen.getByRole("button", { name: "Save tags" }));

    await waitFor(() => expect(screen.getByText("State database unavailable")).toBeTruthy());
    expect(onClose).not.toHaveBeenCalled();
  });

  it("rejects built-in smart tag names", async () => {
    const onSave = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();

    renderWithQueryClient(
      <SessionTagsDialog
        target={{
          agentKey: "codex",
          sessionId: "session-3",
          title: "Smart tag check",
          customTags: [],
        }}
        availableTags={[]}
        onClose={onClose}
        onSave={onSave}
      />,
    );

    const input = screen.getByRole("textbox", { name: "Add tag" });
    fireEvent.change(input, { target: { value: "Bugfix" } });
    fireEvent.keyDown(input, { key: "Enter" });

    expect(
      screen.getByText("Built-in smart tag names cannot be used as custom tags."),
    ).toBeTruthy();
    expect(onSave).not.toHaveBeenCalled();
  });
});
