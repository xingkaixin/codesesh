import { trackEvent } from "./analytics";
import { playSound } from "./sound";

const INSTALL_COMMAND_RE = /\b(codesesh|install\.sh|brew\s+install|scoop\s+install)\b/;

export async function copyText(value: string) {
  try {
    await navigator.clipboard.writeText(value);
    return true;
  } catch {
    try {
      const textarea = document.createElement("textarea");
      textarea.value = value;
      textarea.setAttribute("readonly", "");
      textarea.style.position = "fixed";
      textarea.style.top = "-9999px";
      document.body.append(textarea);
      textarea.select();
      // Isolate the deprecated API retained for Clipboard API failures.
      const legacyDocument: {
        execCommand?: (command: "copy") => boolean;
      } = document;
      const copied =
        typeof legacyDocument.execCommand === "function" &&
        legacyDocument.execCommand("copy") === true;
      textarea.remove();
      return copied;
    } catch {
      return false;
    }
  }
}

export function bindCopyButtons() {
  const status = document.querySelector<HTMLElement>("[data-copy-value-status]");
  document.querySelectorAll<HTMLButtonElement>("[data-copy-value]").forEach((button) => {
    const text = button.querySelector<HTMLElement>("[data-copy-text]");
    const errorToast = button.parentElement?.querySelector<HTMLElement>("[data-copy-error]");
    const icons = button.querySelectorAll<HTMLElement>("[data-copy-icon]");
    const showIcon = (name: string) =>
      icons.forEach((icon) => {
        icon.dataset.active = String(icon.dataset.copyIcon === name);
      });
    let timer = 0;

    button.addEventListener("click", async () => {
      const value = button.dataset.copyValue ?? "";
      const copied = await copyText(value);
      const feedback = (copied ? button.dataset.copiedLabel : button.dataset.copyFailedLabel) ?? "";
      if (text)
        text.textContent = (copied ? button.dataset.copiedLabel : button.dataset.copyLabel) ?? "";
      if (status) status.textContent = feedback;
      if (errorToast) {
        errorToast.textContent = copied ? "" : feedback;
        errorToast.classList.toggle("sr-only", copied);
        errorToast.classList.toggle("copy-error-toast", !copied);
      }
      showIcon(copied ? "done" : "idle");
      playSound(copied ? "copy.confirm" : "feedback.error");
      if (copied) {
        const kind = button.dataset.copyKind;
        const isInstall = kind === "install" || (!kind && INSTALL_COMMAND_RE.test(value));
        void trackEvent(isInstall ? "install-copy" : "guide-copy", {
          method: kind ?? (isInstall ? "guide" : "command"),
          placement: button.dataset.copyPlacement ?? window.location.pathname,
          path: window.location.pathname,
        });
      }
      window.clearTimeout(timer);
      timer = window.setTimeout(
        () => {
          if (text) text.textContent = button.dataset.copyLabel ?? "";
          if (errorToast) {
            errorToast.textContent = "";
            errorToast.classList.add("sr-only");
            errorToast.classList.remove("copy-error-toast");
          }
          showIcon("idle");
        },
        copied ? 1600 : 3500,
      );
    });
  });
}
