import { createMemo, type Accessor } from "solid-js";
import { useLocation, useNavigate } from "@solidjs/router";

export type UrlSearchParamsInit = URLSearchParams | ((prev: URLSearchParams) => URLSearchParams);

export interface SetUrlSearchParamsOptions {
  replace?: boolean;
  state?: unknown;
}

export function useUrlSearchParams(): [
  Accessor<URLSearchParams>,
  (nextInit: UrlSearchParamsInit, options?: SetUrlSearchParamsOptions) => void,
] {
  const location = useLocation();
  const navigate = useNavigate();

  const searchParams = createMemo(() => new URLSearchParams(location.search));

  const setSearchParams = (nextInit: UrlSearchParamsInit, options?: SetUrlSearchParamsOptions) => {
    const current = new URLSearchParams(location.search);
    const next = typeof nextInit === "function" ? nextInit(current) : nextInit;
    const qs = next.toString();
    const target = `${location.pathname}${qs ? `?${qs}` : ""}${location.hash}`;
    navigate(target, {
      replace: options?.replace,
      state: options && "state" in options ? options.state : location.state,
    });
  };

  return [searchParams, setSearchParams];
}
