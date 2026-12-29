import { createContext, createEffect, useContext, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { ScrollAreaProps } from "../ui/scroll-area";

export interface MainScrollTrackConfig {
  renderTrackOverlay?: ScrollAreaProps["renderTrackOverlay"];
  resolveGroupLabel?: ScrollAreaProps["resolveGroupLabel"];
}

type RegisterMainScrollTrack = (config: MainScrollTrackConfig) => void;

const MainScrollTrackContext = createContext<RegisterMainScrollTrack | null>(null);

export function MainScrollTrackProvider(props: {
  onChange: RegisterMainScrollTrack;
  children: JSX.Element;
}): JSX.Element {
  return (
    <MainScrollTrackContext value={(config) => props.onChange(config)}>
      {props.children}
    </MainScrollTrackContext>
  );
}

export function useRegisterMainScrollTrack(
  config: MainScrollTrackConfig | Accessor<MainScrollTrackConfig>,
): void {
  const register = useContext(MainScrollTrackContext);
  createEffect(
    () => (typeof config === "function" ? config() : config),
    (nextConfig) => {
      if (!register) return;
      register(nextConfig);
      return () => register({});
    },
  );
}
