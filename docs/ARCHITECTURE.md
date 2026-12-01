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
│       ├── src/                    # React + TypeScript UI (Vite, Tailwind CSS, Radix, Motion)
│       │   ├── App.tsx, app/       #   dashboard window (index.html): shell, navigation
│       │   ├── screens/            #   overview, agents, timeline, projects, analytics, …
│       │   ├── components/         #   shared components; ui/ holds shadcn-style primitives
│       │   ├── domain/             #   UI view models + pure selectors (built on event schema)
│       │   ├── data/               #   DataSource interface + DataProvider
│       │   ├── mocks/              #   preview data source (the only place with fake data)
│       │   ├── widget/             #   floating widget window (widget.html) + state model
│       │   ├── styles/theme.css    #   design tokens (dark-first)
│       │   └── lib/, hooks/        #   typed settings client + sync hook, formatting
│       └── src-tauri/              # Tauri 2 shell
│           ├── build.rs            #   declares app commands -> generated permissions
│           ├── src/lib.rs          #   builder, plugins, startup sequence, shutdown
│           ├── src/windows.rs      #   dashboard + widget creation, close/minimize to tray
│           ├── src/placement.rs    #   multi-monitor widget placement (pure, unit tested)
│           ├── src/tray.rs         #   tray icon and menu
│           ├── src/settings.rs     #   persisted desktop preferences, debounced writer
│           ├── src/actions.rs      #   shared actions used by tray and commands
│           ├── src/commands.rs     #   frontend-callable commands
│           ├── src/config.rs       #   environment configuration
│           └── capabilities/       #   per-window permissions (least privilege)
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
6. Load desktop settings and start the debounced settings writer.
7. Create the dashboard (hidden when started with `--autostart`), the floating widget and the tray icon.

Plugins: `tauri-plugin-single-instance` (registered first) forwards a second launch to the running instance, which shows the dashboard. `tauri-plugin-autostart` manages the per-user `Run` registry entry with the `--autostart` argument.

**Windows.** Both windows are created once and then only shown or hidden.

- Dashboard (`main`): closing or minimizing it hides it to the tray. Tray left-click or "Open dashboard" restores and focuses it.
- Widget (`widget`): undecorated, transparent, no taskbar entry, not resizable; 320×64 collapsed, 320×280 expanded. Always-on-top is a setting. Dragging uses `data-tauri-drag-region`. Its position is saved in physical pixels; on startup, show and expand it is re-validated against the current monitors' work areas (`placement.rs`): it stays on the monitor it overlaps most and is pulled fully on screen, or moves to the primary monitor's bottom-right corner if its monitor is gone.

**State sync.** Tray and frontend commands call the same functions (`actions.rs`). Each change updates the settings, applies it to the windows, re-syncs the tray check marks and emits `settings-changed` to all windows.

**Lifetime and shutdown.** `ExitRequested` without an exit code (the last window closed) is prevented, so background services keep running. Tray "Exit" calls `app.exit(0)`; on `RunEvent::Exit` the settings writer is stopped, pending settings are flushed, and the database pool is closed so the WAL is checkpointed. If any startup step fails, the error is logged and the app exits instead of running in a half-initialized state.

### Event model (`crates/devpulse-events`, `packages/event-schema`)

One provider-independent `AgentEvent` shape, defined in Rust and TypeScript. See [EVENT_SCHEMA.md](EVENT_SCHEMA.md).

### Storage (`crates/devpulse-storage`)

- SQLite via `sqlx` (bundled SQLite, async on Tokio). WAL journal, `synchronous=NORMAL`, foreign keys on, 5 s busy timeout, pool of 4 connections.
- Migrations in `migrations/` are embedded at compile time and applied on open. They are append-only: sqlx checksums applied migrations and refuses to start if one was edited.
- Initial schema: `sessions` (key `(agent, session_id)`) and `events` (unique `(agent, event_id)` for de-duplication, cascading delete with its session). Tables are `STRICT`.
- `app_settings`: key/value store of JSON documents. The desktop shell stores its preferences under `desktop.preferences`.
- Queries use bound parameters only. Query APIs are added with the features that need them.

### Planned components

| Component                 | Phase | Notes                                                                       |
| ------------------------- | ----- | --------------------------------------------------------------------------- |
| Event engine              | 2     | Validates, de-duplicates, persists and fans out events to the UI            |
| Local ingestion endpoint  | 2     | HTTP/WebSocket bound to `127.0.0.1`, per-install auth token, payload limits |
| Claude Code adapter       | 3     | Official Claude Code hooks; existing user hook config is preserved          |
| VS Code / Copilot adapter | 4     | Documented VS Code Extension APIs only; no private Copilot APIs             |
| Antigravity adapter       | 5     | Documented Antigravity hooks                                                |
| Desktop notifications     | 6     | The tray/dashboard preference exists; delivery is not implemented yet       |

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

### AD-7: Windows created in Rust; desktop settings as one JSON document

**Decision:** The dashboard and widget are built in `windows.rs`, not in `tauri.conf.json`. Desktop preferences are a single `serde(default)` JSON document in `app_settings`, written by a debounced background task and flushed on exit. The OS registry, not the settings table, is the source of truth for launch on startup.
**Why:** The widget must be positioned in physical pixels before it becomes visible (no flash, correct on mixed-DPI setups). One tolerant document lets fields be added without migrations, and debouncing turns a drag (many `Moved` events per second) into a single write. The user can disable startup entries in Task Manager, so DevPulse reads the real state.

### AD-8: App commands are access-controlled per window

**Decision:** `build.rs` declares every app command through `AppManifest::commands`, which generates `allow-*` permissions and makes Tauri enforce capabilities for app commands. Each window has its own capability (`dashboard.json`, `widget.json`) listing only what it uses; `core:default` is not granted. Plugin commands are not granted to any window.
**Why:** Least privilege: the widget can drag, expand, hide itself and open the dashboard, but cannot change other preferences or register autostart. A frontend test checks that every command the client calls is declared in `build.rs`.

### AD-9: The UI reads activity through a `DataSource`; preview data is isolated

**Decision:** Screens and the widget read agent activity only through `DataProvider`, which loads a `DataSource` (`src/data/source.ts`). Until the event engine is connected, the composition roots (`main.tsx`, `widget/main.tsx`) pass the preview source from `src/mocks/`, and the top bar shows a "Preview data" badge whenever `source.kind === "preview"`. Desktop settings keep using the real Tauri commands.
**Why:** The full interface can be built and reviewed before the backend exists, without fabricated data leaking into production modules. Replacing the preview source with a live one is a change to the two entry points only. The preview source can simulate loading, empty, disconnected and error states so each is designed and tested.
