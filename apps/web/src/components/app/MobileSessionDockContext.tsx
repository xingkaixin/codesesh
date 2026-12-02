import { createContext, useContext, type ReactNode } from "react";

export interface SessionDockOverride {
  disableFold: boolean;
  tray: ReactNode;
  trayOpen: boolean;
  onCloseTray: () => void;
  foldedIcon: ReactNode;
  foldedLabel: string;
  bar: ReactNode;
}

export interface MobileSessionDockContextValue {
  setSessionDock: (dock: SessionDockOverride | null) => void;
  setOpenReceipt: (opener: (() => void) | null) => void;
  toggleQuickNav: () => void;
  quickNavOpen: boolean;
  closeQuickNav: () => void;
}

const NOOP = () => {};

export const MobileSessionDockContext = createContext<MobileSessionDockContextValue>({
  setSessionDock: NOOP,
  setOpenReceipt: NOOP,
  toggleQuickNav: NOOP,
  quickNavOpen: false,
  closeQuickNav: NOOP,
});

export function useMobileSessionDock() {
  return useContext(MobileSessionDockContext);
}
