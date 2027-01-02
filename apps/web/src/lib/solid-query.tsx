import {
  InfiniteQueryObserver,
  MutationObserver,
  QueryClient,
  QueryObserver,
  defaultScheduler,
  hashKey,
  notifyManager,
  type DefaultError,
  type DefaultedInfiniteQueryObserverOptions,
  type InfiniteData,
  type InfiniteQueryObserverOptions,
  type InfiniteQueryObserverResult,
  type Mutation,
  type MutationFilters,
  type MutationObserverOptions,
  type MutationObserverResult,
  type MutationState,
  type QueryKey,
  type QueryObserverOptions,
  type QueryObserverResult,
} from "@tanstack/query-core";
import {
  createContext,
  createMemo,
  createRenderEffect,
  createSignal,
  getOwner,
  onCleanup,
  runWithOwner,
  untrack,
  useContext,
  type Accessor,
} from "solid-js";
import type { JSX } from "@solidjs/web";

export {
  InfiniteQueryObserver,
  MutationObserver,
  QueryClient,
  QueryObserver,
  defaultScheduler,
  hashKey,
  notifyManager,
  type DefaultError,
  type DefaultedInfiniteQueryObserverOptions,
  type InfiniteData,
  type InfiniteQueryObserverOptions,
  type InfiniteQueryObserverResult,
  type Mutation,
  type MutationFilters,
  type MutationObserverOptions,
  type MutationObserverResult,
  type MutationState,
  type QueryKey,
  type QueryObserverOptions,
  type QueryObserverResult,
};

export const QueryClientContext = createContext<QueryClient | null>(null);

export function QueryClientProvider(props: {
  client: QueryClient;
  children: JSX.Element;
}): JSX.Element {
  const client = untrack(() => props.client);
  client.mount();
  onCleanup(() => {
    client.unmount();
  });

  return <QueryClientContext value={client}>{props.children}</QueryClientContext>;
}

export function useQueryClient(queryClient?: QueryClient): QueryClient {
  if (queryClient) return queryClient;
  const client = useContext(QueryClientContext);
  if (!client) {
    throw new Error("No QueryClient set, use QueryClientProvider to set one");
  }
  return client;
}

export function queryOptions<
  TQueryFnData = unknown,
  TError = DefaultError,
  TData = TQueryFnData,
  TQueryKey extends QueryKey = QueryKey,
>(
  options: QueryObserverOptions<TQueryFnData, TError, TData, TQueryFnData, TQueryKey>,
): QueryObserverOptions<TQueryFnData, TError, TData, TQueryFnData, TQueryKey> {
  return options;
}

function createReactiveQueryResult<TResult>(
  getResult: Accessor<TResult>,
  keys: readonly (keyof TResult)[],
): TResult {
  const owner = getOwner();
  const proxy: Partial<TResult> = {};
  const memos = new Map<keyof TResult, Accessor<TResult[keyof TResult]>>();
  for (const key of keys) {
    Object.defineProperty(proxy, key, {
      enumerable: true,
      configurable: true,
      get() {
        if (!owner) return getResult()[key];
        let memo = memos.get(key);
        if (!memo) {
          memo = runWithOwner(owner, () => createMemo(() => getResult()[key]));
          if (memo) memos.set(key, memo);
        }
        return memo ? memo() : getResult()[key];
      },
    });
  }
  return proxy as TResult;
}

const QUERY_RESULT_KEYS = [
  "data",
  "dataUpdatedAt",
  "error",
  "errorUpdatedAt",
  "failureCount",
  "failureReason",
  "errorUpdateCount",
  "isError",
  "isFetched",
  "isFetchedAfterMount",
  "isFetching",
  "isInitialLoading",
  "isLoading",
  "isLoadingError",
  "isPaused",
  "isPending",
  "isPlaceholderData",
  "isRefetchError",
  "isRefetching",
  "isStale",
  "isSuccess",
  "isEnabled",
  "refetch",
  "status",
  "fetchStatus",
] as const;

const INFINITE_QUERY_RESULT_KEYS = [
  ...QUERY_RESULT_KEYS,
  "fetchNextPage",
  "fetchPreviousPage",
  "hasNextPage",
  "hasPreviousPage",
  "isFetchingNextPage",
  "isFetchingPreviousPage",
  "isFetchNextPageError",
  "isFetchPreviousPageError",
] as const;

const MUTATION_RESULT_KEYS = [
  "context",
  "data",
  "error",
  "failureCount",
  "failureReason",
  "isError",
  "isIdle",
  "isPaused",
  "isPending",
  "isSuccess",
  "mutate",
  "reset",
  "status",
  "submittedAt",
  "variables",
] as const;

export function useQuery<
  TQueryFnData = unknown,
  TError = DefaultError,
  TData = TQueryFnData,
  TQueryKey extends QueryKey = QueryKey,
>(
  options: Accessor<QueryObserverOptions<TQueryFnData, TError, TData, TQueryFnData, TQueryKey>>,
  queryClient?: Accessor<QueryClient>,
): QueryObserverResult<TData, TError> {
  const client = useQueryClient(queryClient?.());
  const defaultedOptions = createMemo(() => {
    const opts = client.defaultQueryOptions(options());
    opts._optimisticResults = "optimistic";
    return opts;
  });

  const initialOptions = untrack(defaultedOptions);
  const observer = new QueryObserver<TQueryFnData, TError, TData, TQueryFnData, TQueryKey>(
    client,
    initialOptions,
  );
  let lastAppliedOptions = initialOptions;
  let syncing = false;
  const [version, setVersion] = createSignal(0, { ownedWrite: true });

  const unsubscribe = observer.subscribe(() => {
    if (!syncing) setVersion((v) => v + 1);
  });
  onCleanup(unsubscribe);

  const syncOptions = (nextOptions: typeof initialOptions) => {
    if (nextOptions === lastAppliedOptions) return;
    lastAppliedOptions = nextOptions;
    syncing = true;
    try {
      observer.setOptions(nextOptions);
    } finally {
      syncing = false;
    }
  };

  createRenderEffect(defaultedOptions, (nextOptions) => {
    syncOptions(nextOptions);
  });

  const currentResult = createMemo(() => {
    version();
    const nextOptions = defaultedOptions();
    syncOptions(nextOptions);
    return observer.getOptimisticResult(nextOptions);
  });

  return createReactiveQueryResult(currentResult, QUERY_RESULT_KEYS);
}

export function useInfiniteQuery<
  TQueryFnData = unknown,
  TError = DefaultError,
  TData = InfiniteData<TQueryFnData>,
  TQueryKey extends QueryKey = QueryKey,
  TPageParam = unknown,
>(
  options: Accessor<
    InfiniteQueryObserverOptions<TQueryFnData, TError, TData, TQueryKey, TPageParam>
  >,
  queryClient?: Accessor<QueryClient>,
): InfiniteQueryObserverResult<TData, TError> {
  const client = useQueryClient(queryClient?.());
  const defaultedOptions = createMemo(() => {
    const rawOpts = options();
    const opts = client.defaultQueryOptions(
      // oxlint-disable-next-line anti-slop/no-chained-type-assertions -- SAFETY: TanStack QueryClient.defaultQueryOptions accepts infinite observer options at runtime despite the narrower base signature.
      rawOpts as unknown as QueryObserverOptions<
        TQueryFnData,
        TError,
        TData,
        InfiniteData<TQueryFnData, TPageParam>,
        TQueryKey,
        TPageParam
      >,
    );
    opts._optimisticResults = "optimistic";
    // oxlint-disable-next-line anti-slop/no-chained-type-assertions -- SAFETY: defaultQueryOptions preserves all DefaultedInfiniteQueryObserverOptions fields at runtime.
    return opts as unknown as DefaultedInfiniteQueryObserverOptions<
      TQueryFnData,
      TError,
      TData,
      TQueryKey,
      TPageParam
    >;
  });

  const initialOptions = untrack(defaultedOptions);
  const observer = new InfiniteQueryObserver<TQueryFnData, TError, TData, TQueryKey, TPageParam>(
    client,
    initialOptions,
  );
  let lastAppliedOptions = initialOptions;
  let syncing = false;
  const [version, setVersion] = createSignal(0, { ownedWrite: true });

  const unsubscribe = observer.subscribe(() => {
    if (!syncing) setVersion((v) => v + 1);
  });
  onCleanup(unsubscribe);

  const syncOptions = (nextOptions: typeof initialOptions) => {
    if (nextOptions === lastAppliedOptions) return;
    lastAppliedOptions = nextOptions;
    syncing = true;
    try {
      observer.setOptions(nextOptions);
    } finally {
      syncing = false;
    }
  };

  createRenderEffect(defaultedOptions, (nextOptions) => {
    syncOptions(nextOptions);
  });

  const currentResult = createMemo(() => {
    version();
    const nextOptions = defaultedOptions();
    syncOptions(nextOptions);
    return observer.getOptimisticResult(nextOptions);
  });

  return createReactiveQueryResult(currentResult, INFINITE_QUERY_RESULT_KEYS);
}

export function useMutation<
  TData = unknown,
  TError = DefaultError,
  TVariables = void,
  TOnMutateResult = unknown,
>(
  options: Accessor<MutationObserverOptions<TData, TError, TVariables, TOnMutateResult>>,
  queryClient?: Accessor<QueryClient>,
): MutationObserverResult<TData, TError, TVariables, TOnMutateResult> {
  const client = useQueryClient(queryClient?.());
  const observer = new MutationObserver<TData, TError, TVariables, TOnMutateResult>(
    client,
    untrack(options),
  );
  const [version, setVersion] = createSignal(0, { ownedWrite: true });

  const unsubscribe = observer.subscribe(() => {
    setVersion((v) => v + 1);
  });
  onCleanup(unsubscribe);

  createRenderEffect(options, (nextOptions) => {
    observer.setOptions(nextOptions);
  });

  const currentResult = createMemo(() => {
    version();
    return observer.getCurrentResult();
  });

  return createReactiveQueryResult(currentResult, MUTATION_RESULT_KEYS);
}

export interface UseMutationStateOptions<TResult> {
  filters?: MutationFilters;
  select?: (mutation: Mutation) => TResult;
}

export function useMutationState<TResult = MutationState>(
  options: Accessor<UseMutationStateOptions<TResult>> = () => ({}),
  queryClient?: Accessor<QueryClient>,
): Accessor<TResult[]> {
  const client = useQueryClient(queryClient?.());
  const cache = client.getMutationCache();
  const [version, setVersion] = createSignal(0, { ownedWrite: true });

  const unsubscribe = cache.subscribe(() => {
    setVersion((v) => v + 1);
  });
  onCleanup(unsubscribe);

  return createMemo(() => {
    version();
    const opts = options();
    return cache.findAll(opts.filters).map((mutation) => {
      if (opts.select) return opts.select(mutation);
      return mutation.state as TResult;
    });
  });
}
