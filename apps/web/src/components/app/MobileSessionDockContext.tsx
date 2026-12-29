import { createContext, useContext } from "solid-js";
import type { JSX } from "@solidjs/web";

export interface SessionDockOverride {
  readonly disableFold: boolean;
  readonly tray: () => JSX.Element;
  readonly trayOpen: boolean;
  readonly onCloseTray: () => void;
  readonly quickNavTriggerRef?: { current: HTMLButtonElement | null };
  readonly foldedIcon: () => JSX.Element;
  readonly foldedLabel: string;
  readonly bar: () => JSX.Element;
}

export interface MobileSessionDockContextValue {
  setSessionDock: (dock: SessionDockOverride | null) => void;
  setOpenReceipt: (opener: (() => void) | null) => void;
  toggleQuickNav: () => void;
  readonly quickNavOpen: boolean;
  closeQuickNav: () => void;
  isRestoringSavedScroll: () => boolean;
  readonly isMobileViewport?: boolean;
}

const NOOP = () => {};
const FALSE = () => false;

export const MobileSessionDockContext = createContext<MobileSessionDockContextValue>({
  setSessionDock: NOOP,
  setOpenReceipt: NOOP,
  toggleQuickNav: NOOP,
  quickNavOpen: false,
  closeQuickNav: NOOP,
  isRestoringSavedScroll: FALSE,
  isMobileViewport: true,
});

export function useMobileSessionDock() {
  return useContext(MobileSessionDockContext);
}
