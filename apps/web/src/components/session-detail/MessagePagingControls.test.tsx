import { createSignal, flush } from "solid-js";
import { cleanup, fireEvent, render, screen } from "@solidjs/testing-library";
import { afterEach, expect, it, vi } from "vitest";
import { MessagePagingControls } from "./MessagePagingControls";

afterEach(cleanup);

it("stops loading all messages after a page failure until the user restarts it", () => {
  const loadMore = vi.fn();
  const [loaded, setLoaded] = createSignal(1);
  const [failed, setFailed] = createSignal(false);

  render(() => (
    <MessagePagingControls
      loaded={loaded()}
      total={3}
      paging={{ loading: false, failed: failed(), loadMore }}
      showLoadAll
    />
  ));

  fireEvent.click(screen.getByRole("button", { name: "Load all messages" }));
  flush();

  setFailed(true);
  flush();

  setLoaded(2);
  setFailed(false);
  flush();

  expect(loadMore).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("button", { name: "Load all messages" }).hasAttribute("disabled")).toBe(
    false,
  );
});
