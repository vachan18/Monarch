# Architecture

DevPulse AI is a local-first Windows desktop app that collects activity from AI coding agents, normalizes it into one event model, stores it in a local SQLite database and presents it in the desktop UI.

This document describes the **current** structure and marks planned components explicitly. Nothing marked _planned_ exists in the code yet.

## System overview

```text
 Claude Code ──(hooks)───────┐
 Antigravity ──(hooks)───────┤  planned: adapters translate provider payloads
 VS Code ext ──(Extension API)┘  into the normalized AgentEvent (devpulse-events)
                              │
                              ▼  planned: authenticated, localhost-only ingestion
                  ┌─────────────────────────┐
                  │  Desktop backend (Rust) │  apps/desktop/src-tauri
                  │  ├─ config (env vars)   │
                  │  ├─ event engine (planned)
                  │  └─ devpulse-storage ───┼──► SQLite (WAL) in the app data directory
                  └───────────┬─────────────┘
                              │ Tauri IPC (capability-restricted)
                              ▼
                  ┌─────────────────────────┐
                  │ Desktop UI (React + TS) │  apps/desktop/src
                  └─────────────────────────┘
```

## Repository layout

```text
devpulse-ai/
├── apps/
│   └── desktop/
│       ├── src/                    # React + TypeScript UI (Vite, Tailwind CSS)
│       └── src-tauri/              # Tauri 2 shell: startup, config, app state
│           ├── src/lib.rs          #   builder, startup sequence, shutdown
│           ├── src/config.rs       #   environment configuration
│           └── capabilities/       #   webview permissions (least privilege)
├── crates/
│   ├── devpulse-events/            # Normalized event model + validation (Rust)
│   └── devpulse-storage/           # SQLite access + embedded migrations
│       └── migrations/             #   append-only SQL migrations
├── packages/
│   └── event-schema/               # Normalized event model (TypeScript)
│       ├── contract.json           #   cross-language source of truth (enums, limits)
│       └── fixtures/               #   sample events tested by both languages
├── extensions/
│   └── vscode/                     # VS Code extension (skeleton; Copilot integration planned)
└── docs/                           # Architecture and schema documentation
```

### Dependency rules

- `devpulse-events` and `devpulse-storage` have **no** dependency on Tauri. They can be tested and reused without the desktop shell.
- Only `apps/desktop/src-tauri` depends on Tauri. It wires crates together; it holds no business logic.
- Agent integrations depend on the event schema, never on each other.
- The UI talks to the backend only through Tauri commands/events allowed by `capabilities/`.

## Components

### Desktop shell (`apps/desktop/src-tauri`)

Startup sequence (`lib.rs`):

1. Resolve the per-user app data directory (`%APPDATA%\com.devpulseai.desktop`).
2. Read configuration from environment variables (`config.rs`, documented in `.env.example`).
3. Initialize logging (`tracing`, filter from `DEVPULSE_LOG`).
4. Create the data directory and open the database. Pending migrations are applied.
5. Register the `Database` handle as Tauri managed state.

On exit, the database pool is closed so the WAL is checkpointed. If any startup step fails, the error is logged and the app exits instead of running in a half-initialized state.

### Event model (`crates/devpulse-events`, `packages/event-schema`)

One provider-independent `AgentEvent` shape, defined in Rust and TypeScript. See [EVENT_SCHEMA.md](EVENT_SCHEMA.md).

### Storage (`crates/devpulse-storage`)

- SQLite via `sqlx` (bundled SQLite, async on Tokio). WAL journal, `synchronous=NORMAL`, foreign keys on, 5 s busy timeout, pool of 4 connections.
- Migrations in `migrations/` are embedded at compile time and applied on open. They are append-only: sqlx checksums applied migrations and refuses to start if one was edited.
- Initial schema: `sessions` (key `(agent, session_id)`) and `events` (unique `(agent, event_id)` for de-duplication, cascading delete with its session). Tables are `STRICT`.
- Queries use bound parameters only. Query APIs are added with the features that need them.

### Planned components

| Component                   | Phase | Notes                                                                         |
| --------------------------- | ----- | ----------------------------------------------------------------------------- |
| Event engine                | 2     | Validates, de-duplicates, persists and fans out events to the UI              |
| Local ingestion endpoint    | 2     | HTTP/WebSocket bound to `127.0.0.1`, per-install auth token, payload limits   |
| Claude Code adapter         | 3     | Official Claude Code hooks; existing user hook config is preserved            |
| VS Code / Copilot adapter   | 4     | Documented VS Code Extension APIs only; no private Copilot APIs               |
| Antigravity adapter         | 5     | Documented Antigravity hooks                                                  |
| Tray, widget, notifications | 1, 6  | Tauri plugins added with least-privilege capabilities when each feature lands |

## Architectural decisions

Short records of decisions that shape the codebase. Add a new entry rather than rewriting an old one; mark superseded entries.

### AD-1: Monorepo with pnpm and Cargo workspaces

**Decision:** One repository. `pnpm` workspace for `apps/*`, `extensions/*`, `packages/*`. Cargo workspace for `apps/desktop/src-tauri` and `crates/*`.
**Why:** The event schema is shared by Rust and TypeScript code and must change atomically across both. One CI pipeline covers everything.

### AD-2: Shared Rust crates outside the Tauri app

**Decision:** Domain code (event model, storage) lives in `crates/`, independent of Tauri.
**Why:** Fast unit tests without a webview, a clear boundary between domain logic and the desktop shell, and reuse by future components (for example a hook helper binary).

### AD-3: One normalized event schema, mirrored in Rust and TypeScript

**Decision:** Rust (`devpulse-events`) and TypeScript (`@devpulse/event-schema`) define the same `AgentEvent`. Instead of code generation, both are tested against `contract.json` and shared JSON fixtures.
**Why:** Code generation adds build tooling for a small, slow-changing schema. The contract tests catch drift in CI just as reliably.
**Revisit when:** The schema grows beyond a handful of types.

### AD-4: SQLite with sqlx and embedded migrations

**Decision:** `sqlx` with bundled SQLite, runtime queries (no compile-time `DATABASE_URL`) and migrations embedded via `sqlx::migrate!`.
**Why:** Async on the same Tokio runtime as Tauri. Builds need no database or system SQLite. Migrations are checksummed.

### AD-5: Configuration from environment variables, not `.env` files

**Decision:** The desktop backend reads `DEVPULSE_*` variables from the process environment. No `.env` loading at runtime.
**Why:** A desktop app is not started from the repository directory, so a `.env` file would be ignored or picked up by accident. User settings belong in the app's settings UI (planned). Environment variables are for development and diagnostics only.

### AD-6: Validation lives with the schema

**Decision:** `AgentEvent::validate` enforces size limits, non-blank identifiers and no control characters. Unknown JSON fields are rejected.
**Why:** Every ingestion path (hooks, extension, future sources) gets the same guarantees. Bounded fields keep the database and UI safe from oversized or malformed input.
