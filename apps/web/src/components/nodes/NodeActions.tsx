import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { AGENT_CATALOG, type SourceNode } from "@codesesh/contract";
import { t } from "./pairing-messages";
import { createPairingToken, removeNode, requestRescan, updateNode } from "../../lib/api";
import { NodePairing } from "./NodePairing";
import { NativeSelect } from "../ui/native-select";
import { BusyButtonLabel } from "../ui/stable-button-label";
import { NodeDialog, nodeButton, nodePrimary } from "./NodeDialog";

export type NodeAction =
  | { kind: "pair"; token: string; expires: number }
  | { kind: "rescan"; nodes: SourceNode[]; all: boolean }
  | { kind: "revoke"; node: SourceNode }
  | { kind: "remove"; node: SourceNode }
  | { kind: "replace"; node: SourceNode }
  | { kind: "rename"; node: SourceNode };

export function NodeActions(props: {
  action: NodeAction;
  onClose: () => void;
  onUpdated: () => void;
}): JSX.Element {
  const [replacement, setReplacement] = createSignal<{ token: string; expires: number } | null>(
    null,
  );
  const [finished, setFinished] = createSignal(false);
  const [agent, setAgent] = createSignal("");
  const [name, setName] = createSignal(() =>
    props.action.kind === "rename" ? props.action.node.name : "",
  );
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);

  const title = createMemo(() => {
    const action = props.action;
    return action.kind === "pair"
      ? t("Pair a Worker")
      : action.kind === "replace"
        ? t("Replace Worker for {0}?", [action.node.name])
        : action.kind === "rename"
          ? t("Rename")
          : action.kind === "revoke"
            ? t("Revoke access to {0}?", [action.node.name])
            : action.kind === "remove"
              ? t("Remove {0}?", [action.node.name])
              : action.all
                ? t("Rescan all Workers")
                : t("Rescan {0}", [action.nodes[0]?.name ?? "Worker"]);
  });

  const description = createMemo(() => {
    const action = props.action;
    return action.kind === "pair"
      ? t("Run this command on the Worker machine, then paste the one-time token.")
      : action.kind === "replace"
        ? t(
            "Keep this source identity, history, bookmarks, and titles. The old Worker's credentials stop working when the replacement pairs successfully.",
          )
        : action.kind === "rename"
          ? t("Choose a name to identify this machine.")
          : action.kind === "revoke"
            ? t(
                "This Worker will stop uploading. Saved history remains. Reconnecting requires pairing again.",
              )
            : action.kind === "remove"
              ? t(
                  "Remove this revoked node from Source nodes. It has no saved history on this Hub.",
                )
              : t(
                  "Re-read source files and update existing sessions. Offline Workers will run this task when they reconnect.",
                );
  });

  const submitLabel = createMemo(() => {
    const action = props.action;
    return action.kind === "revoke"
      ? t("Confirm revoke")
      : action.kind === "remove"
        ? t("Confirm remove")
        : action.kind === "replace"
          ? t("Create replacement token")
          : action.kind === "rename"
            ? t("Save")
            : t("Confirm rescan");
  });

  const submit = async () => {
    if (busy()) return;
    const action = props.action;
    setBusy(true);
    setError(null);
    try {
      if (action.kind === "replace") {
        const value = await createPairingToken(action.node.id);
        setReplacement({ token: value.token, expires: Date.now() + value.expiresInSeconds * 1000 });
        return;
      }
      if (action.kind === "rescan") {
        const selectedAgent = agent();
        await requestRescan(
          action.nodes.map((node) => node.id),
          selectedAgent ? [selectedAgent] : [],
        );
      }
      if (action.kind === "revoke") await updateNode(action.node.id, "revoke");
      if (action.kind === "remove") await removeNode(action.node.id);
      if (action.kind === "rename") await updateNode(action.node.id, "name", name().trim());
      props.onUpdated();
      setFinished(true);
    } catch (failure) {
      setError(failure instanceof Error ? failure.message : t("Unable to update node."));
    } finally {
      setBusy(false);
    }
  };

  return (
    <NodeDialog
      title={title()}
      description={description()}
      onClose={() => props.onClose()}
      busy={busy()}
      closeRequested={finished()}
    >
      <Switch
        fallback={
          <form
            onSubmit={(event) => {
              event.preventDefault();
              void submit();
            }}
            class="mt-6 space-y-5"
          >
            <Show when={props.action.kind === "replace" ? props.action : undefined}>
              {(replaceAction) => (
                <p class="break-words text-sm">
                  {replaceAction().node.id === "local"
                    ? t(
                        "The local source can only be replaced from this Hub's data directory. Other machines must be added as new Workers.",
                      )
                    : t(
                        "Run the pairing command only on the machine that should continue this source. A new token replaces any earlier replacement token for this node.",
                      )}
                </p>
              )}
            </Show>
            <Show when={props.action.kind === "rescan" ? props.action : undefined}>
              {(rescanAction) => (
                <>
                  <p class="text-sm">
                    {t("Target Workers: {0}", [
                      rescanAction()
                        .nodes.map((node) => node.name)
                        .join(", "),
                    ])}
                  </p>
                  <label class="flex flex-wrap items-center gap-3 text-sm">
                    {t("Rescan Agent")}
                    <NativeSelect
                      value={agent()}
                      onChange={(event) => setAgent(event.currentTarget.value)}
                      disabled={busy()}
                    >
                      <option value="">{t("All agents")}</option>
                      <For each={AGENT_CATALOG}>
                        {(entry) => <option value={entry.name}>{entry.displayName}</option>}
                      </For>
                    </NativeSelect>
                  </label>
                </>
              )}
            </Show>
            <Show when={props.action.kind === "rename"}>
              <input
                aria-label={t("Node name")}
                value={name()}
                onInput={(event) => setName(event.currentTarget.value)}
                maxlength={128}
                disabled={busy()}
                class="w-full rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2 text-sm"
              />
            </Show>
            <p
              role={error() ? "alert" : undefined}
              class={
                error()
                  ? "min-h-5 text-sm leading-5 text-[var(--console-error)]"
                  : "min-h-5 text-sm leading-5 text-transparent select-none"
              }
            >
              {error() ?? "\u00a0"}
            </p>
            <div class="flex justify-end gap-2">
              <button
                type="button"
                disabled={busy()}
                class={nodeButton}
                onClick={() => setFinished(true)}
              >
                {t("Cancel")}
              </button>
              <button
                type="submit"
                disabled={busy() || (props.action.kind === "rename" && !name().trim())}
                class={
                  props.action.kind === "revoke" || props.action.kind === "remove"
                    ? `${nodeButton} text-[var(--console-error)] border-[var(--console-error)]`
                    : nodePrimary
                }
              >
                <BusyButtonLabel busy={busy()} busyLabel={t("Working…")}>
                  {submitLabel()}
                </BusyButtonLabel>
              </button>
            </div>
          </form>
        }
      >
        <Match when={props.action.kind === "pair" ? props.action : undefined}>
          {(pairAction) => (
            <NodePairing token={pairAction().token} expires={pairAction().expires} />
          )}
        </Match>
        <Match
          when={
            props.action.kind === "replace" && replacement()
              ? { nodeId: props.action.node.id, pairing: replacement()! }
              : undefined
          }
        >
          {(replacePairing) => (
            <NodePairing
              token={replacePairing().pairing.token}
              expires={replacePairing().pairing.expires}
              replacementNodeId={replacePairing().nodeId}
            />
          )}
        </Match>
      </Switch>
    </NodeDialog>
  );
}
