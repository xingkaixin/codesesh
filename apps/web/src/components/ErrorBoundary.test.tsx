import { createSignal, flush } from "solid-js";
import { cleanup, render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ErrorBoundary } from "./ErrorBoundary";

function Surface(props: { failed: boolean }) {
  return (
    <p>
      {(() => {
        if (props.failed) throw new Error("broken surface");
        return "Recovered surface";
      })()}
    </p>
  );
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("ErrorBoundary", () => {
  it("recovers when its reset key changes", () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const [route, setRoute] = createSignal("/broken");
    const [failed, setFailed] = createSignal(true);

    render(() => (
      <ErrorBoundary resetKey={route()}>
        <Surface failed={failed()} />
      </ErrorBoundary>
    ));

    expect(screen.getByText("Something went wrong")).toBeTruthy();

    setFailed(false);
    setRoute("/healthy");
    flush();

    expect(screen.getByText("Recovered surface")).toBeTruthy();
  });
});
