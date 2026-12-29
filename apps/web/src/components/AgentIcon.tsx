import { Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import { cn } from "../lib/utils";

/**
 * Renders an agent icon from AgentInfo. SVGs loaded via <img> cannot inherit
 * the page's CSS color, so monochrome icons are painted with a CSS mask over
 * currentColor to follow the surrounding text color in both themes. Icons
 * flagged iconColored keep their brand colors and render as a plain <img>.
 */
export function AgentIcon(props: {
  icon: string;
  iconColored?: boolean;
  alt: string;
  class?: string;
}): JSX.Element {
  const mask = () => `url("${props.icon}") center / contain no-repeat`;
  return (
    <Show
      when={props.iconColored}
      fallback={
        <span
          role={props.alt ? "img" : undefined}
          aria-label={props.alt || undefined}
          aria-hidden={props.alt ? undefined : "true"}
          class={cn("inline-block shrink-0 bg-current", props.class)}
          style={{ mask: mask(), "-webkit-mask": mask() }}
        />
      }
    >
      <img
        src={props.icon}
        alt={props.alt}
        width={24}
        height={24}
        class={cn("shrink-0", props.class)}
      />
    </Show>
  );
}
