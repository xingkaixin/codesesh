import { cn } from "../../lib/utils";

type SplitResult = { head: string; tail: string } | null;

function splitPath(value: string, trailingSegments: 1 | 2): SplitResult {
  const separator = value.includes("/") ? "/" : value.includes("\\") ? "\\" : null;
  if (!separator) return null;

  let index = value.length;
  for (let count = 0; count < trailingSegments; count += 1) {
    const prev = value.lastIndexOf(separator, index - 1);
    if (prev <= 0) break;
    index = prev;
  }

  if (index <= 0 || index >= value.length - 1) return null;
  return { head: value.slice(0, index), tail: value.slice(index) };
}

function splitModelSuffix(value: string): SplitResult {
  if (value.length <= 16) return null;
  const lastDash = value.lastIndexOf("-");
  if (lastDash > 6 && value.length - lastDash <= 10) {
    return { head: value.slice(0, lastDash), tail: value.slice(lastDash) };
  }
  return { head: value.slice(0, -6), tail: value.slice(-6) };
}

export function SmartMiddleText({
  value,
  mode = "path",
  trailingSegments = 1,
  emphasizeTail = false,
  className,
}: {
  value: string;
  mode?: "path" | "suffix";
  trailingSegments?: 1 | 2;
  emphasizeTail?: boolean;
  className?: string;
}) {
  const split = mode === "path" ? splitPath(value, trailingSegments) : splitModelSuffix(value);

  if (!split) {
    return (
      <span data-overflow-check="" className={cn("block min-w-0 truncate", className)}>
        {value}
      </span>
    );
  }

  return (
    <span
      className={cn("flex w-full max-w-full min-w-0 overflow-hidden whitespace-nowrap", className)}
    >
      {/* Higher shrink weight collapses the repeated prefix to its 2.5ch floor before the tail truncates. */}
      <span
        data-overflow-check=""
        className={cn(
          "flex-[0_10000_auto] truncate",
          split.head.length >= 3 ? "min-w-[2.5ch]" : "min-w-0",
        )}
      >
        {split.head}
      </span>
      <span
        data-overflow-check=""
        className={cn(
          "min-w-0 flex-[0_1_auto] truncate whitespace-nowrap",
          emphasizeTail && "font-medium text-[var(--console-text)]",
        )}
      >
        {split.tail}
      </span>
    </span>
  );
}
