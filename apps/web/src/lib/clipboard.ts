import { playSound } from "./sound";

export async function writeToClipboard(text: string): Promise<boolean> {
  if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      playSound("copy.confirm");
      return true;
    } catch {
      // Fall through to the legacy path when the Clipboard API is blocked.
    }
  }

  if (typeof document === "undefined") {
    playSound("feedback.error");
    return false;
  }
  const textarea = document.createElement("textarea");
  textarea.value = text;
  textarea.setAttribute("readonly", "");
  textarea.style.position = "fixed";
  textarea.style.opacity = "0";
  document.body.appendChild(textarea);
  textarea.select();
  let copied = false;
  try {
    copied = document.execCommand("copy");
  } catch {
    copied = false;
  }
  document.body.removeChild(textarea);
  playSound(copied ? "copy.confirm" : "feedback.error");
  return copied;
}
