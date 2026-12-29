import { omit } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useNavigate } from "@solidjs/router";

export interface LinkProps extends Omit<
  JSX.AnchorHTMLAttributes<HTMLAnchorElement>,
  "href" | "state"
> {
  to: string;
  replace?: boolean;
  state?: unknown;
}

function isModifiedClick(event: MouseEvent): boolean {
  return (
    event.defaultPrevented ||
    event.button !== 0 ||
    event.metaKey ||
    event.altKey ||
    event.ctrlKey ||
    event.shiftKey
  );
}

export function Link(props: LinkProps): JSX.Element {
  const navigate = useNavigate();
  const rest = omit(props, "to", "replace", "state", "onClick");

  return (
    <a
      href={props.to}
      onClick={(event) => {
        if (typeof props.onClick === "function") props.onClick(event);
        if (props.state !== undefined || props.replace) {
          if (isModifiedClick(event) || (props.target && props.target !== "_self")) return;
          event.preventDefault();
          navigate(props.to, {
            replace: props.replace,
            state: props.state,
          });
        }
      }}
      {...rest}
    />
  );
}
