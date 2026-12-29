import type { JSX } from "@solidjs/web";
import { QueryClientProvider, type QueryClient } from "../lib/solid-query";
import { createQueryClient } from "../lib/query-client";

export function createQueryWrapper(): {
  client: QueryClient;
  Wrapper: (props: { children: JSX.Element }) => JSX.Element;
} {
  const client = createQueryClient();
  return {
    client,
    Wrapper: (props) => <QueryClientProvider client={client}>{props.children}</QueryClientProvider>,
  };
}
