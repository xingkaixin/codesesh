import { Show, createEffect, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { writeToClipboard } from "../../lib/clipboard";
import { Check, Copy } from "../ui/icons";
import { BusyButtonLabel, StableSwapLabel } from "../ui/stable-button-label";
import { nodeButton } from "./NodeDialog";

export function CopyButton(props: {
  value: string;
  label: string;
  disabled?: boolean;
}): JSX.Element {
  const [status, setStatus] = createSignal<"idle" | "copying" | "copied" | "failed">("idle");

  createEffect(
    () => status(),
    (current) => {
      if (current !== "copied") return;
      const timer = window.setTimeout(() => setStatus("idle"), 2000);
      return () => window.clearTimeout(timer);
    },
  );

  return (
    <div class="relative inline-flex flex-col items-start">
      <button
        type="button"
        class={nodeButton}
        disabled={(props.disabled ?? false) || status() === "copying"}
        onClick={async () => {
          setStatus("copying");
          setStatus((await writeToClipboard(props.value)) ? "copied" : "failed");
        }}
      >
        <BusyButtonLabel busy={status() === "copying"} busyLabel={t("Copying…")}>
          <span class="relative size-4 shrink-0" aria-hidden="true">
            <Copy
              class={`absolute inset-0 size-4 transition-[opacity,transform] duration-150 motion-reduce:transition-none ${status() === "copied" ? "scale-75 opacity-0" : "scale-100 opacity-100"}`}
            />
            <Check
              class={`absolute inset-0 size-4 text-[var(--console-success)] transition-[opacity,transform] duration-150 motion-reduce:transition-none ${status() === "copied" ? "scale-100 opacity-100" : "scale-75 opacity-0"}`}
            />
          </span>
          <span aria-live="polite">
            <StableSwapLabel
              active={status() === "copied"}
              activeLabel={t("Copied")}
              inactiveLabel={props.label}
            />
          </span>
        </BusyButtonLabel>
      </button>
      <Show when={status() === "failed"}>
        <p role="alert" class="mt-1.5 text-xs text-[var(--console-error)]">
          {t("Copy failed. Select and copy the text manually.")}
        </p>
      </Show>
    </div>
  );
}
