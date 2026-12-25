import { createContext, useContext, type ReactNode, type RefObject } from "react";

export interface SessionDockOverride {
  disableFold: boolean;
  tray: ReactNode;
  trayOpen: boolean;
  onCloseTray: () => void;
  quickNavTriggerRef?: RefObject<HTMLButtonElement | null>;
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
  isRestoringSavedScroll: () => boolean;
  isMobileViewport?: boolean;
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
