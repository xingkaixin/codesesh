# Antigravity Desktop and CLI compatibility

Both `antigravity` (Desktop) and `antigravity-cli` (CLI + T3 ACP) share `crates/codesesh-core/src/agents/antigravity.rs` while keeping separate Agent identities.

- **Desktop (`antigravity`)**: `~/.gemini/antigravity/conversations/*.db` (`ANTIGRAVITY_CONVERSATIONS_DIR` overrides; parent holds optional `conversation_summaries.db`). Legacy `.pb` files are ignored.
- **CLI & T3 ACP (`antigravity-cli`)**: `~/.gemini/antigravity-cli/conversations/*.db` plus `<T3 home>/userdata/providers/antigravity/<instance>/antigravity-acp/conversations/*.db` (`T3CODE_HOME` defaults to `~/.t3`). Setting `AGY_CONVERSATIONS_DIR` selects only that directory and disables automatic T3 profile discovery.
- Each conversation DB is an independent source opened read-only in a transaction; summary entries without an existing conversation DB are not imported (Desktop summaries can contain CLI entries). Missing directories retain cached sessions; removing an individual DB from an available directory confirms deletion.

## Reverse-engineered schema evidence

No official Protobuf schema exists. Field numbers were cross-checked against local databases (Desktop 2.32.1 and 780 local Desktop/CLI/T3 ACP DBs, 69,803 steps, 42,566 tool calls on 2026-11-27) and three third-party readers:
- [antigravity-acp-go `protobuf.go` @ e1f1893](https://github.com/meloniteai/antigravity-acp-go/blob/e1f18935cf63bdaccb94eaef8c7ac2a0e01f1f73/protobuf.go)
- [ccusage `antigravity/parser.rs` @ 11fa005](https://github.com/ccusage/ccusage/blob/11fa0056175332e69d7fdce37e66a744b1079b42/rust/adapters/antigravity/src/parser.rs)
- [T3 Code `antigravityUsageReader.ts` @ ee90bdc](https://github.com/pingdotgg/t3code/blob/ee90bdc9405d8d4b8ff78ce2133ccb04844298ab/apps/server/src/provider/Drivers/antigravityUsageReader.ts)

This is compatibility evidence, not an official schema guarantee. `prost` skips unknown fields; only verified fields are declared.

- **Ordering & payloads**: `steps.idx` provides message identity/order. `steps.step_payload` carries user prompt (`19`: direct text `2`, item segments `3`, file/dir URIs `2`), assistant text (`20`), title updates (`30`), and step metadata (`5`; matches `steps.metadata` semantics even when bytes differ).
- **Usage & model fallback**: Step metadata supplies creation time (`1`), tool calls (`4`), usage (`9`), and retries (`28`, usage `2`). Usage fields: input `2` (includes cache tokens), cache creation `4`, cache read `5`, total output `3` (includes reasoning), reasoning `9`, visible output `10`. Deduplicate within a conversation by response (`11`), provider message (`12`), and message (`7`) IDs; ignore zero-token records. `gen_metadata.data` field `1` maps model ID (`3`) → name (`19`); primary usage without ID falls back to step model config (metadata `24`, API name `12` or name `8`); retries without ID remain unknown. Generation-level usage repeats step usage and is not double-counted. Usage without visible text attaches to the next assistant message (or a final usage-only assistant message). Antigravity records no cost.
- **Workspaces & titles**: Candidate paths come from `conversation_summaries.workspace_uris` or `trajectory_metadata_blob.data` repeated field `7`. For T3 ACP, exclude `<T3 home>/userdata/attachments` (identified by relative location, not bare name) whenever another local workspace exists. Multi-workspace priority: `history.jsonl` match → explicit user context URIs & tool-call paths/commands → parent workspace → first local URI. Child fallback title uses nonempty `agent_name` before prompt fallback; names never establish identity or parent links.
- **Native tool outputs**:
  - Step type `132`: payload `140/2/1`, falling back to `140/2/3/10/1` (fired `schedule` timers).
  - Legacy `view_file` (`8`): `14/4`; `run_command` (`21`): `28/21/1`; `call_mcp_tool` (`38`): `47/3`.
  - Retain raw output strings without guessing success/failure from output text.
- **Tool statuses & errors**: Explicit errors come from `steps.error_details` fields `2`/`3` (fallback: payload field `31`), deduplicating identical message/detail text. Mapping: explicit error or numeric status `4` (invalid) / `7` (error) → `error`; `3` (done) → `completed`; `2` (running) → `running` (settled to `unknown` by `settle_interrupted` when superseded by a later user turn); pending/cleared/canceled/other (`1`, `5`, `6`, ...) → `unknown`.
- **Sub-session links**: `swarm add` (`status: "added"` + `conversation_id`) and `invoke_subagent` (`conversationId`) populate message-level `subagent_id`; explicit summary parent identity remains authoritative for session hierarchy.
- **Errors & fallbacks**: Missing step timestamps fall back to summary update time then DB mtime. Empty DBs are omitted; malformed Protobuf or unsupported schemas fail refresh and retain cache; valid unrecognized steps increment the compatibility notice (omitted when 0). Failed or unconfirmed edits/writes in Web UI (`apps/web/src/components/session-detail/tool-strategy/antigravity.ts`) separate execution evidence from requested changes. Resume commands remain unavailable.
