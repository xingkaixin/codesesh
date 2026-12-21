import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ScanStatusProvider } from "../../hooks/useScanStatus";
import { MobileUtilityMenu } from "./MobileUtilityMenu";
import { ShortcutHelpDialog } from "./ShortcutHelpDialog";
import { PreferencesMenu } from "./SidebarFooter";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("Single-key shortcut preference controls", () => {
  it("toggles Single-key shortcuts in PreferencesMenu and hides the ? badge when off", () => {
    function Harness() {
      const [enabled, setEnabled] = useState(true);
      return (
        <PreferencesMenu
          theme="light"
          onChangeTheme={vi.fn()}
          soundEnabled
          onChangeSoundEnabled={vi.fn()}
          singleKeyShortcutsEnabled={enabled}
          onChangeSingleKeyShortcutsEnabled={setEnabled}
          onShowShortcuts={vi.fn()}
        />
      );
    }

    render(<Harness />);
    const trigger = screen.getByRole("button", { name: /Preferences/i });
    fireEvent.click(trigger);

    const group = screen.getByRole("group", { name: "Single-key shortcuts" });
    const onItem = within(group).getByRole("menuitemradio", { name: "On" });
    const offItem = within(group).getByRole("menuitemradio", { name: "Off" });
    expect(onItem.getAttribute("aria-checked")).toBe("true");
    expect(offItem.getAttribute("aria-checked")).toBe("false");

    const shortcutsItem = screen.getByRole("menuitem", { name: /Shortcuts/i });
    expect(shortcutsItem.textContent).toContain("?");

    fireEvent.click(offItem);
    expect(offItem.getAttribute("aria-checked")).toBe("true");
    expect(onItem.getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("menuitem", { name: "Shortcuts" }).textContent).not.toContain("?");

    fireEvent.click(onItem);
    expect(onItem.getAttribute("aria-checked")).toBe("true");
    expect(screen.getByRole("menuitem", { name: /Shortcuts/i }).textContent).toContain("?");
  });

  it("toggles Single-key shortcuts in MobileUtilityMenu", () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(JSON.stringify({ active: false }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      }),
    );
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, enabled: false } },
    });

    function Harness() {
      const [enabled, setEnabled] = useState(true);
      return (
        <QueryClientProvider client={queryClient}>
          <ScanStatusProvider>
            <MobileUtilityMenu
              hubEnabled={false}
              sessionCount={3}
              theme="light"
              onChangeTheme={vi.fn()}
              soundEnabled
              onChangeSoundEnabled={vi.fn()}
              singleKeyShortcutsEnabled={enabled}
              onChangeSingleKeyShortcutsEnabled={setEnabled}
            />
          </ScanStatusProvider>
        </QueryClientProvider>
      );
    }

    render(<Harness />);
    fireEvent.click(screen.getByRole("button", { name: "Status & preferences" }));

    const radioGroup = screen.getByRole("radiogroup", { name: "Single-key shortcuts" });
    const onRadio = within(radioGroup).getByRole("radio", { name: "On" });
    const offRadio = within(radioGroup).getByRole("radio", { name: "Off" });
    expect(onRadio.getAttribute("aria-checked")).toBe("true");

    fireEvent.click(offRadio);
    expect(offRadio.getAttribute("aria-checked")).toBe("true");
    expect(onRadio.getAttribute("aria-checked")).toBe("false");
  });

  it("toggles Single-key shortcuts in ShortcutHelpDialog and marks single-key rows off while keeping modifier/control keys active", () => {
    function Harness() {
      const [enabled, setEnabled] = useState(true);
      return (
        <ShortcutHelpDialog
          open
          onClose={vi.fn()}
          singleKeyShortcutsEnabled={enabled}
          onChangeSingleKeyShortcutsEnabled={setEnabled}
        />
      );
    }

    render(<Harness />);
    const radioGroup = screen.getByRole("radiogroup", { name: "Single-key shortcuts" });
    const offRadio = within(radioGroup).getByRole("radio", { name: "Off" });
    const onRadio = within(radioGroup).getByRole("radio", { name: "On" });

    expect(onRadio.getAttribute("aria-checked")).toBe("true");
    expect(
      screen.getByText("Move through sessions or search results").closest("[data-disabled]"),
    ).toBeNull();

    fireEvent.click(offRadio);
    expect(offRadio.getAttribute("aria-checked")).toBe("true");

    // Single-key shortcuts are visually marked disabled.
    for (const label of [
      "Move through sessions or search results",
      "Jump to the first or last item",
      "Focus the search box",
      "Find in session",
      "Open this shortcuts panel",
    ]) {
      expect(screen.getByText(label).closest('[data-disabled="true"]')).not.toBeNull();
    }

    // Modifier and control shortcuts remain active.
    for (const label of [
      "Open the current selection",
      "Open global search",
      "Exit search or close the current detail view",
    ]) {
      expect(screen.getByText(label).closest("[data-disabled]")).toBeNull();
    }
  });
});
