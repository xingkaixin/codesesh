import { createContext, useContext, useLayoutEffect, type ReactNode } from "react";
import type { ScrollAreaProps } from "../ui/scroll-area";

export interface MainScrollTrackConfig {
  renderTrackOverlay?: ScrollAreaProps["renderTrackOverlay"];
  resolveGroupLabel?: ScrollAreaProps["resolveGroupLabel"];
}

type RegisterMainScrollTrack = (config: MainScrollTrackConfig) => void;

const MainScrollTrackContext = createContext<RegisterMainScrollTrack | null>(null);

export function MainScrollTrackProvider({
  onChange,
  children,
}: {
  onChange: RegisterMainScrollTrack;
  children: ReactNode;
}) {
  return (
    <MainScrollTrackContext.Provider value={onChange}>{children}</MainScrollTrackContext.Provider>
  );
}

export function useRegisterMainScrollTrack(config: MainScrollTrackConfig) {
  const register = useContext(MainScrollTrackContext);
  useLayoutEffect(() => {
    if (!register) return;
    register(config);
    return () => register({});
  }, [register, config]);
}
