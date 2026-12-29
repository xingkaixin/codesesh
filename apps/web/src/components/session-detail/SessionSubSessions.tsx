import { For, Show, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SessionHead } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { formatInt, formatRelativeTime } from "../../lib/format";
import { Link } from "../../lib/router-link";
import { getSessionHeadReferenceKey, getSessionRoutePath } from "../../lib/session-indexes";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { playSound } from "../../lib/sound";
import { Collapsible } from "../ui/collapsible";
import { ArrowUpRight, ChevronDown, GitBranch } from "../ui/icons";

export function SessionSubSessions(props: { childSessions: SessionHead[] }): JSX.Element {
  const [expanded, setExpanded] = createSignal(true);

  return (
    <Show when={props.childSessions.length > 0}>
      <section
        aria-label={t("Sub-sessions")}
        class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]"
      >
        <button
          type="button"
          aria-expanded={expanded() ? "true" : "false"}
          onClick={() => {
            const next = !expanded();
            setExpanded(next);
            playSound(next ? "fold.open" : "fold.close");
          }}
          class="flex min-h-11 w-full items-center justify-between gap-3 px-[18px] py-2 text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset"
        >
          <span class="inline-flex items-center gap-2 text-sm font-semibold text-[var(--console-text)]">
            <GitBranch aria-hidden="true" class="size-4 text-[var(--console-muted)]" />
            {t("Sub-sessions")}
            <span class="console-mono inline-flex h-5 items-center rounded-md bg-[var(--console-surface-muted)] px-1.5 text-[11px] font-medium text-[var(--console-muted)]">
              {formatInt(props.childSessions.length)}
            </span>
          </span>
          <ChevronDown
            aria-hidden="true"
            data-open={expanded() || undefined}
            class="motion-chevron size-3.5 text-[var(--console-muted)]"
          />
        </button>
        <Collapsible open={expanded()}>
          {() => (
            <ul class="divide-y divide-[var(--console-border)] border-t border-[var(--console-border)]">
              <For each={props.childSessions} keyed={(child) => getSessionHeadReferenceKey(child)}>
                {(child) => {
                  const updated = () => child().time_updated || child().time_created;
                  return (
                    <li>
                      <Link
                        to={getSessionRoutePath(child())}
                        class="motion-hover flex items-center justify-between gap-4 px-[18px] py-2.5 text-sm text-[var(--console-text)] hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset"
                      >
                        <span class="min-w-0 truncate font-medium">
                          {getSessionDisplayTitle(child())}
                        </span>
                        <span class="console-mono flex shrink-0 items-center gap-2 text-xs text-[var(--console-muted)]">
                          <span>{t("{0} messages", [formatInt(child().stats.message_count)])}</span>
                          <Show when={updated()}>
                            {(time) => (
                              <>
                                <span aria-hidden="true">·</span>
                                <span>{formatRelativeTime(time())}</span>
                              </>
                            )}
                          </Show>
                          <ArrowUpRight aria-hidden="true" class="size-3.5" />
                        </span>
                      </Link>
                    </li>
                  );
                }}
              </For>
            </ul>
          )}
        </Collapsible>
      </section>
    </Show>
  );
}
