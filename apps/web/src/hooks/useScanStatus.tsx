import {
  createContext,
  createMemo,
  createSignal,
  onSettled,
  untrack,
  useContext,
  type Accessor,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import type { ScanStatusEvent } from "@codesesh/contract";
import { fetchScanStatus } from "../lib/api";
import { hasScanStatusIssue } from "../lib/scan-format";

interface ScanStatusStore {
  readonly status: Accessor<ScanStatusEvent | null>;
  readonly hasIssue: Accessor<boolean>;
  readonly publish: (next: ScanStatusEvent) => void;
  readonly load: () => void;
}

function createScanStatusStore(
  initialStatus: ScanStatusEvent | null,
  loadStatus: () => Promise<ScanStatusEvent>,
): ScanStatusStore {
  const [status, setStatus] = createSignal<ScanStatusEvent | null>(initialStatus);
  const hasIssue = createMemo(() => hasScanStatusIssue(status()));
  // Track the latest accepted snapshot synchronously so back-to-back publish()
  // calls within the same microtask compare against the newest updatedAt.
  let latestStatus = initialStatus;
  let loadPromise: Promise<void> | null = null;

  const publish = (next: ScanStatusEvent): void => {
    if (latestStatus && next.updatedAt < latestStatus.updatedAt) return;
    latestStatus = next;
    setStatus(next);
  };

  const load = (): void => {
    if (latestStatus || loadPromise) return;
    loadPromise = loadStatus()
      .then(publish)
      .catch((error) => {
        console.error("Failed to load scan status:", error);
      })
      .finally(() => {
        loadPromise = null;
      });
  };

  return { status, hasIssue, publish, load };
}

const ScanStatusContext = createContext<ScanStatusStore | null>(null);

export interface ScanStatusProviderProps {
  children?: JSX.Element;
  initialStatus?: ScanStatusEvent | null;
  loadStatus?: () => Promise<ScanStatusEvent>;
}

export function ScanStatusProvider(props: ScanStatusProviderProps): JSX.Element {
  const store = createScanStatusStore(
    untrack(() => props.initialStatus ?? null),
    untrack(() => props.loadStatus ?? fetchScanStatus),
  );

  onSettled(() => {
    store.load();
  });

  return <ScanStatusContext value={store}>{props.children}</ScanStatusContext>;
}

export function useScanStatus(): Accessor<ScanStatusEvent | null> {
  return useScanStatusStore().status;
}

export function useHasScanStatusIssue(): Accessor<boolean> {
  return useScanStatusStore().hasIssue;
}

export function useScanStatusPublisher(): (status: ScanStatusEvent) => void {
  return useScanStatusStore().publish;
}

function useScanStatusStore(): ScanStatusStore {
  const store = useContext(ScanStatusContext);
  if (!store) throw new Error("ScanStatusProvider is missing");
  return store;
}
