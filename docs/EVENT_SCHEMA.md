# Event Schema

Every agent integration converts provider-specific activity into one normalized `AgentEvent`. The rest of Monarch only handles this shape.

| Language   | Definition                                                                      |
| ---------- | ------------------------------------------------------------------------------- |
| Rust       | [`crates/monarch-events/src/lib.rs`](../crates/monarch-events/src/lib.rs)       |
| TypeScript | [`packages/event-schema/src/index.ts`](../packages/event-schema/src/index.ts)   |
| Contract   | [`packages/event-schema/contract.json`](../packages/event-schema/contract.json) |

**Schema version:** 2

## Wire format (JSON)

Field names are camelCase. Enum values are snake_case. Unknown fields are rejected.

```json
{
  "schemaVersion": 2,
  "eventId": "3f1c2a9e-0d4b-4c3a-9a51-7c2f8e6b1d20",
  "agent": "claude_code",
  "sessionId": "session-7d1e",
  "kind": "test_completed",
  "occurredAtMs": 1764547200000,
  "workspace": "C:\\projects\\demo",
  "toolName": "Bash",
  "summary": "Ran the test suite",
  "outcome": "success"
}
```

| Field           | Type    | Required | Rules                                                                                     |
| --------------- | ------- | -------- | ----------------------------------------------------------------------------------------- |
| `schemaVersion` | integer | yes      | Must be `2`                                                                               |
| `eventId`       | string  | yes      | Unique per agent; used for de-duplication. 1–128 bytes, no control characters             |
| `agent`         | enum    | yes      | See [Agents](#agents)                                                                     |
| `sessionId`     | string  | yes      | Agent-provided session id. 1–128 bytes, no control characters                             |
| `kind`          | enum    | yes      | See [Event kinds](#event-kinds)                                                           |
| `occurredAtMs`  | integer | yes      | Unix epoch milliseconds (UTC), > 0                                                        |
| `workspace`     | string  | no       | Project path. ≤ 1024 bytes, no control characters                                         |
| `toolName`      | string  | no       | ≤ 128 bytes, no control characters                                                        |
| `summary`       | string  | no       | Short description, ≤ 1024 bytes. Never the full prompt or tool output                     |
| `outcome`       | enum    | no       | `success` or `failure`. Only on `activity_completed`, `build_completed`, `test_completed` |

"Blank" identifiers (empty or whitespace only) are rejected.

## Agents

| Value         | Agent                    |
| ------------- | ------------------------ |
| `claude_code` | Claude Code              |
| `antigravity` | Google Antigravity       |
| `vscode`      | VS Code / GitHub Copilot |

## Event kinds

| Value                 | Meaning                                                                          | `outcome` |
| --------------------- | -------------------------------------------------------------------------------- | --------- |
| `session_started`     | An agent session began or was resumed                                            | —         |
| `activity_started`    | The agent started a unit of work, such as running a tool                         | —         |
| `activity_completed`  | A unit of work finished                                                          | optional  |
| `permission_required` | The agent is blocked until the user approves an action or answers                | —         |
| `task_completed`      | The agent finished the task it was given and is idle                             | —         |
| `agent_error`         | The agent reported an error that stopped its current work                        | —         |
| `session_ended`       | An agent session ended                                                           | —         |
| `build_completed`     | A build run by the agent finished                                                | optional  |
| `test_completed`      | A test run by the agent finished                                                 | optional  |
| `activity_noted`      | Something observed that is not a unit of work (a saved file, an opened terminal) | —         |

Which provider signals map to which kind is defined by each adapter and documented in [INTEGRATIONS.md](INTEGRATIONS.md) (Claude Code: [event mapping](INTEGRATIONS.md#event-mapping)). Adapters must not invent signals a provider does not offer. For example, there are no progress percentages, and `outcome` is omitted when the provider does not report one.

## Session states

The event engine derives a lifecycle state for every `(agent, sessionId)`. States are part of the contract because the UI receives them (`contract.json` → `sessionStates`).

| State               | Meaning                                                               |
| ------------------- | --------------------------------------------------------------------- |
| `detected`          | Monarch saw the session but not what it is doing (no start observed)  |
| `starting`          | The session started; no work yet                                      |
| `running`           | The agent is working                                                  |
| `waiting_for_input` | The agent is blocked until the user responds                          |
| `completed`         | The agent finished its task (a session can start another task)        |
| `failed`            | The agent reported an error                                           |
| `interrupted`       | The session ended while the agent was working or waiting for the user |
| `disconnected`      | Monarch stopped hearing from a session that had not ended             |

Transitions (implemented and unit-tested in `crates/monarch-engine/src/session.rs`):

| Event                                                 | New state                                                                             |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `session_started`                                     | `starting` (also reopens an ended session: agents reuse the id when resuming)         |
| `activity_started`, `activity_completed`              | `running`                                                                             |
| `permission_required`                                 | `waiting_for_input`                                                                   |
| `task_completed`                                      | `completed`                                                                           |
| `agent_error`                                         | `failed`                                                                              |
| `session_ended`                                       | `interrupted` if `running`/`waiting_for_input`; stays `failed`; otherwise `completed` |
| `build_completed`, `test_completed`, `activity_noted` | unchanged (informational); a `disconnected` session becomes `detected`                |

Rules that make the engine robust to missing and out-of-order events:

- A session's first event is applied to `detected`, so a session first seen mid-flight still gets a meaningful state.
- An event older than the session's latest event is stored but does not change the state.
- After `session_ended`, only `session_started` changes the state; late events are stored only.
- `detected`, `starting` and `running` sessions with no events for 30 minutes become `disconnected`. `waiting_for_input` is exempt: the user may take long to answer.
- On startup, sessions left live by the previous run become `disconnected`, since events may have been missed.
- The next event from a `disconnected` session moves it to the state that event implies.

## Projects

Sessions are associated with a project by their `workspace`. Paths are matched after normalization: `\` and `/` are equivalent, trailing separators are ignored, and Windows paths (`C:\…`, `\\server\share\…`) are case-insensitive. The project name is the last path component. The latest workspace an event reports wins.

## Engine normalization

Before storage, the engine trims identifiers and optional strings, drops optional strings that are blank, and replaces an `occurredAtMs` more than 5 minutes in the future with the receive time (a skewed clock must not freeze the state machine).

## Privacy

Events carry metadata, not content. Adapters must not put prompts, file contents, tool output or credentials into `summary` or any other field.

## Changing the schema

1. Update Rust, TypeScript, `contract.json` and fixtures **in the same PR**. The contract tests (`crates/monarch-events/tests/contract.rs`, `packages/event-schema/src/index.test.ts`) fail if they disagree.
2. Adding an enum value or an optional field is backward compatible for the backend, but older adapters cannot send it.
3. Removing or renaming a field or value, or changing a type, requires bumping `schemaVersion` and a documented migration path.
4. Storage keeps the wire names (`agent`, `kind`) as text. A renamed value needs a database migration.

### Version history

- **v2, addition** — Event kind `activity_noted` (informational, no state change), first used by the VS Code extension. Backward compatible: `schemaVersion` stays `2`, existing adapters are unaffected, and no migration is needed because kinds are stored as text.
- **v2** — Event kinds replaced by `session_started`, `activity_started`, `activity_completed`, `permission_required`, `task_completed`, `agent_error`, `session_ended`, `build_completed`, `test_completed`; optional `outcome` added. No adapter had shipped v1, so the engine accepts only v2. Stored v1 rows are mapped by migration `20261203000000_event_engine.sql` (`tool_started`/`prompt_submitted` → `activity_started`, `tool_completed` → `activity_completed`, `notification` → `permission_required`, `turn_completed` → `task_completed`).
- **v1** — Initial schema.

## Local event service (HTTP and WebSocket)

The desktop app runs the event engine on `127.0.0.1` (default port `47821`, falling back to a free port if it is taken; override with `MONARCH_PORT`). Adapters find the port and token in `event-service.json` in the Monarch data directory:

```json
{
  "version": 1,
  "schemaVersion": 2,
  "host": "127.0.0.1",
  "port": 47821,
  "token": "<64 hex characters>"
}
```

The token is generated once per installation and kept across restarts. Every request must use a `Host` of `127.0.0.1:<port>` or `localhost:<port>`.

### `POST /v1/events`

Headers: `Authorization: Bearer <token>`, `Content-Type: application/json`. Body: one `AgentEvent`, at most 16 KiB. The response is sent once the event is stored, so an adapter can retry until it gets an answer; retries are de-duplicated by `(agent, eventId)`.

| Status | Body                                  | Meaning                                                   |
| ------ | ------------------------------------- | --------------------------------------------------------- |
| 202    | `{"status":"accepted","seq":42}`      | Stored and broadcast                                      |
| 200    | `{"status":"duplicate"}`              | Already stored; nothing changed                           |
| 400    | `invalid_json`, `invalid_event`       | Not JSON, or not an `AgentEvent` (unknown field/kind/…)   |
| 401    | `unauthorized`                        | Missing or wrong token                                    |
| 403    | `forbidden_host`                      | `Host` is not the loopback address                        |
| 413    | `payload_too_large`                   | Body over 16 KiB                                          |
| 415    | `unsupported_media_type`              | Not `application/json`                                    |
| 422    | `validation_failed`                   | Fails `AgentEvent::validate` (limits, blank ids, version) |
| 503    | `unavailable` (with `Retry-After: 1`) | Queue full or shutting down; retry                        |
| 500    | `storage_error`                       | Not stored; retry                                         |

Errors have the shape `{"error":{"code":"…","message":"…"}}`. `GET /v1/health` (no token) returns `{"status":"ok","schemaVersion":2}`.

### `GET /v1/ws?since=<seq>`

Authenticate with `Authorization: Bearer <token>`, or — for browsers, which cannot set headers on WebSockets — by offering the subprotocols `monarch.v1` and `monarch.token.<token>`; the server selects `monarch.v1`. At most 16 clients.

Server → client messages (JSON text frames):

- `{"type":"snapshot","schemaVersion":2,"reset":bool,"events":[…],"sessions":[…],"projects":[…]}` — sent first. If `since` was given and at most 500 events followed it, `events` are exactly those and `reset` is `false` (append). Otherwise `events` are the latest 500 and `reset` is `true` (replace local history).
- `{"type":"event","event":{…},"session":{…},"project":{…}?}` — a new stored event with the session (and project) state after it. `event.seq` increases with every event.
- `{"type":"session_updated","session":{…}}` — a session changed without an event (for example, it became `disconnected`).

To reconnect without losing events, pass the highest `event.seq` received as `since`. A client that falls behind the live stream receives a new `snapshot` the same way. Messages sent by clients are ignored.

Example `event` and `session_updated` messages, with and without optional fields, are in [`packages/event-schema/fixtures/ws-messages.json`](../packages/event-schema/fixtures/ws-messages.json). The engine's serialization (`crates/monarch-engine/tests/ws_contract.rs`) and the desktop UI's parser (`apps/desktop/src/data/live/protocol.test.ts`) are both tested against it.
