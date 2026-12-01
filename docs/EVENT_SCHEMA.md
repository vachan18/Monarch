# Event Schema

Every agent integration converts provider-specific activity into one normalized `AgentEvent`. The rest of DevPulse only handles this shape.

| Language   | Definition                                                                      |
| ---------- | ------------------------------------------------------------------------------- |
| Rust       | [`crates/devpulse-events/src/lib.rs`](../crates/devpulse-events/src/lib.rs)     |
| TypeScript | [`packages/event-schema/src/index.ts`](../packages/event-schema/src/index.ts)   |
| Contract   | [`packages/event-schema/contract.json`](../packages/event-schema/contract.json) |

**Schema version:** 1

## Wire format (JSON)

Field names are camelCase. Enum values are snake_case. Unknown fields are rejected.

```json
{
  "schemaVersion": 1,
  "eventId": "3f1c2a9e-0d4b-4c3a-9a51-7c2f8e6b1d20",
  "agent": "claude_code",
  "sessionId": "session-7d1e",
  "kind": "tool_started",
  "occurredAtMs": 1764547200000,
  "workspace": "C:\\projects\\demo",
  "toolName": "Bash",
  "summary": "Running the test suite"
}
```

| Field           | Type    | Required | Rules                                                                         |
| --------------- | ------- | -------- | ----------------------------------------------------------------------------- |
| `schemaVersion` | integer | yes      | Must be `1`                                                                   |
| `eventId`       | string  | yes      | Unique per agent; used for de-duplication. 1–128 bytes, no control characters |
| `agent`         | enum    | yes      | See [Agents](#agents)                                                         |
| `sessionId`     | string  | yes      | Agent-provided session id. 1–128 bytes, no control characters                 |
| `kind`          | enum    | yes      | See [Event kinds](#event-kinds)                                               |
| `occurredAtMs`  | integer | yes      | Unix epoch milliseconds (UTC), > 0                                            |
| `workspace`     | string  | no       | Project path. ≤ 1024 bytes, no control characters                             |
| `toolName`      | string  | no       | ≤ 128 bytes, no control characters                                            |
| `summary`       | string  | no       | Short description, ≤ 1024 bytes. Never the full prompt or tool output         |

"Blank" identifiers (empty or whitespace only) are rejected.

## Agents

| Value         | Agent                    |
| ------------- | ------------------------ |
| `claude_code` | Claude Code              |
| `antigravity` | Google Antigravity       |
| `vscode`      | VS Code / GitHub Copilot |

## Event kinds

| Value              | Meaning                                                         |
| ------------------ | --------------------------------------------------------------- |
| `session_started`  | An agent session began                                          |
| `session_ended`    | An agent session ended                                          |
| `prompt_submitted` | The user submitted a prompt                                     |
| `tool_started`     | The agent started running a tool                                |
| `tool_completed`   | A tool run finished (successfully or not)                       |
| `notification`     | The agent needs the user's attention (e.g. a permission prompt) |
| `turn_completed`   | The agent finished responding and is waiting for the user       |

Which provider signals map to which kind is defined by each adapter and documented with it when the adapter is implemented. Adapters must not invent signals a provider does not offer. For example, there are no progress percentages.

## Privacy

Events carry metadata, not content. Adapters must not put prompts, file contents, tool output or credentials into `summary` or any other field.

## Changing the schema

1. Update Rust, TypeScript, `contract.json` and fixtures **in the same PR**. The contract tests (`crates/devpulse-events/tests/contract.rs`, `packages/event-schema/src/index.test.ts`) fail if they disagree.
2. Adding an enum value or an optional field is backward compatible for the backend, but older adapters cannot send it.
3. Removing or renaming a field or value, or changing a type, requires bumping `schemaVersion` and a documented migration path.
4. Storage keeps the wire names (`agent`, `kind`) as text. A renamed value needs a database migration.
