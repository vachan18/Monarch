# Architecture

Monarch is a local-first Windows desktop app that collects activity from AI coding agents, normalizes it into one event model, stores it in a local SQLite database and presents it in the desktop UI.

This document describes the **current** structure and marks planned components explicitly. Nothing marked _planned_ exists in the code yet.

## System overview

```text
 Claude Code ──(hooks)───────┐  monarch-claude-code: hook payload → AgentEvent
 Antigravity ──(hooks)───────┤  monarch-antigravity: hook payload → AgentEvent
 VS Code ext ──(Extension API)┘  extensions/vscode: editor signals → AgentEvent (TypeScript)
                              │
                              ▼  POST /v1/events — 127.0.0.1 only, bearer token, 16 KiB limit
                  ┌──────────────────────────────┐
                  │  Desktop backend (Rust)      │  apps/desktop/src-tauri
                  │  ├─ config (env vars)        │
                  │  ├─ monarch-engine          │  validate → normalize → queue → processor
                  │  │   ├─ session state machine│                              │
                  │  │   └─ event bus ◄──────────┼──────────────────────────────┤
                  │  └─ monarch-storage ────────┼──► SQLite (WAL) in the app data directory
                  └───────┬──────────────┬───────┘
     Tauri IPC (settings) │              │ GET /v1/ws — snapshot + live updates, replay on reconnect
                          ▼              ▼
                  ┌──────────────────────────────┐
                  │ Desktop UI (React + TS)      │  apps/desktop/src (data/live: WebSocket data source)
                  └──────────────────────────────┘
```

## Repository layout

```text
Monarch/
├── apps/
│   └── desktop/
│       ├── src/                    # React + TypeScript UI (Vite, Tailwind CSS, Radix, Motion)
│       │   ├── App.tsx, app/       #   dashboard window (index.html): shell, navigation
│       │   ├── screens/            #   overview, agents, timeline, projects, analytics, …
│       │   ├── components/         #   shared components; ui/ holds shadcn-style primitives
│       │   ├── domain/             #   UI view models + pure selectors (built on event schema)
│       │   ├── data/               #   DataSource interface + DataProvider
│       │   │   └── live/           #   live source: /v1/ws protocol, state, connection
│       │   ├── mocks/              #   preview data source (the only place with fake data)
│       │   ├── widget/             #   floating widget window (widget.html) + state model
│       │   ├── styles/theme.css    #   design tokens, glass layers (dark-first)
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
│           ├── src/connectors.rs   #   Claude Code integration on/off, health, buffered events
│           ├── src/notifications/  #   notification service, audio thread, WinRT backend
│           ├── src/config.rs       #   environment configuration
│           └── capabilities/       #   per-window permissions (least privilege)
├── crates/
│   ├── monarch-antigravity/       # Antigravity hooks connector (mapping, hooks.json installer, workspaces)
│   ├── monarch-claude-code/       # Claude Code hooks connector (mapping, settings.json installer)
│   ├── monarch-hook-runtime/      # Shared by hook connectors: delivery, buffer, redaction, config files
│   ├── monarch-engine/            # Local HTTP/WebSocket event service, sessions, projects, bus
│   ├── monarch-events/            # Normalized event model + validation (Rust)
│   ├── monarch-insights/          # Analytics, fact digests, optional AI summaries (no Tauri, no OS calls)
│   ├── monarch-notify/            # Notification policy (no Tauri, no OS calls)
│   └── monarch-storage/           # SQLite access + embedded migrations
│       └── migrations/             #   append-only SQL migrations
├── packages/
│   └── event-schema/               # Normalized event model (TypeScript)
│       ├── contract.json           #   cross-language source of truth (enums, limits)
│       └── fixtures/               #   sample events tested by both languages
├── extensions/
│   └── vscode/                     # Monarch Connector: VS Code extension (mapping, delivery, status bar)
│       ├── src/                    #   pure modules (text, mapping, transport, queue) + VS Code wiring
│       ├── src/host-test/          #   end-to-end test in a real VS Code extension host
│       └── fixtures/               #   mapper output replayed by monarch-engine's tests
└── docs/                           # Architecture and schema documentation
```

### Dependency rules

- `monarch-events`, `monarch-storage`, `monarch-engine`, `monarch-notify` and `monarch-insights` have **no** dependency on Tauri. They can be tested and reused without the desktop shell.
- Only `apps/desktop/src-tauri` depends on Tauri. It wires crates together; it holds no business logic.
- Agent integrations depend on the event schema, never on each other.
- The UI talks to the backend only through Tauri commands/events allowed by `capabilities/`.

## Components

### Desktop shell (`apps/desktop/src-tauri`)

Startup sequence (`lib.rs`):

1. Resolve the per-user app data directory (`%APPDATA%\com.monarch.desktop`).
2. Read configuration from environment variables (`config.rs`, documented in `.env.example`).
3. Initialize logging (`logging.rs`: `tracing`, filter from `MONARCH_LOG`) to the console and to `monarch.log` in `%LOCALAPPDATA%\com.monarch.desktop\logs` (`logs` inside `MONARCH_DATA_DIR` when that is set). At 2 MB the file becomes `monarch.old.log`, replacing the previous one. Panics are logged too. The logs are not in the data directory, because creating it early would stop the move of data from the previous app name.
4. Create the data directory and open the database. Pending migrations are applied.
5. Register the `Database` handle as Tauri managed state.
6. Load desktop settings and start the debounced settings writer.
7. Start the event engine (see below) and write `event-service.json` (port + token) for adapters.
8. Start the notification service on the engine's event bus (see [Notifications](#notifications-cratesmonarch-notify-src-taurisrcnotifications)).
9. Create the dashboard (hidden when started with `--autostart`), the floating widget and the tray icon.

Plugins: `tauri-plugin-single-instance` (registered first) forwards a second launch to the running instance, which shows the dashboard. `tauri-plugin-autostart` manages the per-user `Run` registry entry with the `--autostart` argument.

**Windows.** Both windows are created once and then only shown or hidden.

- Dashboard (`main`): closing or minimizing it hides it to the tray. Tray left-click or "Open dashboard" restores and focuses it.
- Widget (`widget`): undecorated, transparent, no taskbar entry, not resizable; 320×64 collapsed, 320×380 expanded. Always-on-top is a setting. Dragging uses `data-tauri-drag-region`. Its position is saved in physical pixels; on startup, show and expand it is re-validated against the current monitors' work areas (`placement.rs`): it stays on the monitor it overlaps most and is pulled fully on screen, or moves to the primary monitor's bottom-right corner if its monitor is gone. The widget's attention action calls `show_dashboard` with a session key (`<agent>:<id>`); the backend accepts only a non-empty, printable key of at most 512 bytes, sends it to the dashboard window alone (`dashboard-navigate`) and shows the dashboard, which opens that session. An invalid key is ignored and the dashboard still opens.

**State sync.** Tray and frontend commands call the same functions (`actions.rs`). Each change updates the settings, applies it to the windows, re-syncs the tray check marks and emits `settings-changed` to all windows.

**Lifetime and shutdown.** `ExitRequested` without an exit code (the last window closed) is prevented, so background services keep running. Tray "Exit" calls `app.exit(0)`; on `RunEvent::Exit` the notification service and its audio thread are stopped, the event engine is stopped (WebSocket clients closed, in-flight requests and queued events finished), the settings writer is stopped, pending settings are flushed, and the database pool is closed so the WAL is checkpointed. If any startup step fails, the error is logged and the app exits instead of running in a half-initialized state.

### Installer

Tauri builds a per-user NSIS installer. `installer/hooks.nsh` adds one step to the uninstaller: before any file is deleted, it runs `monarch-desktop.exe --monarch-remove-hooks`. That mode starts no window, tray or database. It removes Monarch's hooks from Claude Code's user settings and from Antigravity's global file and remembered workspaces, using the same code as the switches in Settings. If a file cannot be changed, the others are still cleaned up and the uninstaller shows a message.

The step is skipped when Monarch is only being replaced, so integrations stay on: automatic updates pass `/UPDATE`, and a newer setup runs the old uninstaller in place, from the install folder. There is no MSI installer, because this step exists only for NSIS.

### Event model (`crates/monarch-events`, `packages/event-schema`)

One provider-independent `AgentEvent` shape, defined in Rust and TypeScript. See [EVENT_SCHEMA.md](EVENT_SCHEMA.md).

### Event engine (`crates/monarch-engine`)

Receives events from local adapters, maintains sessions and projects, persists everything and broadcasts updates. Independent of any AI provider and of Tauri. Protocol details: [EVENT_SCHEMA.md](EVENT_SCHEMA.md#local-event-service-http-and-websocket).

- **Server** (`server.rs`, `ws.rs`): axum on `127.0.0.1` only. `POST /v1/events` (bearer token, `Host` must be loopback, JSON only, 16 KiB body limit), `GET /v1/ws`, public `GET /v1/health`. Authentication happens before the body is read.
- **Auth** (`auth.rs`, `service_file.rs`): a 256-bit token from the OS CSPRNG, compared in constant time, redacted in `Debug`. Stored with the port in `event-service.json` in the per-user data directory (mode `0600` on Unix); kept across restarts.
- **Pipeline** (`processor.rs`): the handler validates, then `try_send`s to a bounded queue (1024; full → HTTP 503). One processor task normalizes (`normalize.rs`), and in one `BEGIN IMMEDIATE` transaction checks for a duplicate `(agent, eventId)`, upserts the project, applies the session state machine (`session.rs`, pure) and stores the event. After commit it publishes an `EngineUpdate` on the bus and answers the request. The same task runs the inactivity sweep, so all writes are ordered.
- **Bus** (`bus.rs`): bounded `tokio::broadcast`. Subscribers never slow ingestion; a lagging WebSocket client is resynchronized from the database. Future AI summaries and notifications subscribe here.
- **WebSocket**: each client subscribes before reading a snapshot from SQLite, then streams live updates, skipping any already in the snapshot. Reconnecting clients pass `since=<seq>` and receive exactly the missed events (up to 500), otherwise a reset snapshot. At most 16 clients; slow readers are disconnected after 5 s.
- **History cleanup**: at startup and once a day, the processor task deletes activity older than 92 days (`prune_history`): events with their notifications, then sessions and projects without newer activity. Analytics and daily summaries reach back 90 local days. The newest event always stays, so `seq` values are never reused. SQLite reuses the freed space; the file does not shrink.
- **Recovery**: on start, sessions left `detected`/`starting`/`running`/`waiting_for_input` by the previous run become `disconnected`.

### Storage (`crates/monarch-storage`)

- SQLite via `sqlx` (bundled SQLite, async on Tokio). WAL journal, `synchronous=NORMAL`, foreign keys on, 5 s busy timeout, pool of 4 connections.
- Migrations in `migrations/` are embedded at compile time and applied on open. They are append-only: sqlx checksums applied migrations and refuses to start if one was edited.
- Initial schema: `sessions` (key `(agent, session_id)`) and `events` (unique `(agent, event_id)` for de-duplication, cascading delete with its session). Tables are `STRICT`.
- `app_settings`: key/value store of JSON documents. The desktop shell stores its preferences under `desktop.preferences`.
- Event engine schema (migration `20261203000000`): `projects` (unique normalized `path_key`), session `state`, `state_changed_at_ms`, `current_tool` and `project_id`, event `outcome`. Stored schema v1 kinds are mapped to v2.
- `WriteTx` wraps a `BEGIN IMMEDIATE` transaction for the engine's atomic per-event write; reads (`recent_sessions`, `recent_projects`, `events_after`, `recent_events`) back the WebSocket snapshot.
- Queries use bound parameters only. Query APIs are added with the features that need them.

### Claude Code connector (`crates/monarch-claude-code`)

Translates Claude Code hook payloads into `AgentEvent`s and delivers them; manages Monarch's entries in Claude Code's `settings.json`. Depends on `monarch-events` and `monarch-hook-runtime`. Details, event mapping and the settings format: [INTEGRATIONS.md](INTEGRATIONS.md#claude-code).

- **Hook process:** Claude Code runs `monarch-desktop.exe --monarch-claude-code-hook --data-dir <dir>`. `main.rs` dispatches this before the Tauri app is built. The process parses the payload (metadata only), maps and redacts it, and posts it to the event service with a minimal blocking loopback HTTP client. It never writes to stdout and always exits 0.
- **Buffer:** undelivered events go to a bounded JSONL spool (500 events, OS file lock). It is drained by later hooks and by the desktop app at startup, through `EngineHandle::submit`.
- **Desktop:** `connectors.rs` installs/removes the hooks and reports health (`get_claude_code_status`, `set_claude_code_enabled`, dashboard window only).

### Hook runtime (`crates/monarch-hook-runtime`)

The provider-independent half of every hook-based connector. Depends only on `monarch-events`.

- `delivery`: post an event or buffer it, then drain the buffer; per-connector timeouts and drain limit.
- `transport`: minimal blocking HTTP/1.1 client, loopback only, reads `event-service.json`.
- `spool`: bounded JSONL buffer with an OS file lock; `local_state`: last delivery error.
- `redact`, `text`: secret redaction and bounded single-line summaries.
- `config_file`: read (BOM, size limit) and back-up-then-rename write of an agent's JSON config.

### Antigravity connector (`crates/monarch-antigravity`)

Translates Antigravity hook payloads into `AgentEvent`s and delivers them; manages Monarch's `monarch` entry in the global `~/.gemini/config/hooks.json` and in workspace `.agents/hooks.json` files. Depends on `monarch-events` and `monarch-hook-runtime`. Details: [INTEGRATIONS.md](INTEGRATIONS.md#google-antigravity).

- **Hook process:** Antigravity runs `monarch-desktop.exe --monarch-antigravity-hook --data-dir <dir>` through `cmd.exe`. `main.rs` dispatches it before the Tauri app is built. Because Antigravity waits for hooks and reads their stdout, the process first writes a neutral response (`{"decision":"allow"}` for `PreToolUse`, `{}` otherwise), then delivers with short timeouts. It always exits 0.
- **Workspaces:** the folders Monarch configured are remembered in the connector directory for diagnostics, repair and removal.
- **Desktop:** `connectors.rs` installs/removes global and workspace hooks and reports health (`get_antigravity_status`, `set_antigravity_enabled`, `add_antigravity_workspace`, `remove_antigravity_workspace`, dashboard window only). Buffered events are delivered at app start, as for Claude Code.

### VS Code extension (`extensions/vscode`)

Runs inside VS Code (a UI extension, so it stays on the local machine in remote windows) and talks to Monarch only through the local event service. It shares the event types with `packages/event-schema` (type-only, so the packaged extension needs no bundler) and ports the hook runtime's redaction rules. Details: [INTEGRATIONS.md](INTEGRATIONS.md#vs-code--github-copilot).

- **Pure core:** `text.ts` (redaction, bounds), `mapping.ts` (VS Code signals → `AgentEvent`), `transport.ts` (service file, loopback HTTP), `queue.ts` (ordered delivery, backoff, health), `pendingStore.ts` (undelivered events across restarts). Unit-tested without VS Code.
- **VS Code wiring:** `extension.ts` subscribes to stable API events, tracks running tasks and commands for the idle signal, and renders health in the status bar; `copilotTool.ts` is the opt-in `#monarchStatus` language model tool.
- **Desktop:** no desktop code is involved; sessions appear with agent `vscode`.

### Notifications (`crates/monarch-notify`, `src-tauri/src/notifications/`)

```text
event bus ─► Notifier: classify ─► decide ─► dedup ─► notifications table ─► notifications-changed
                                                     ├─► WinRT toast ── click ─► dashboard (notification-activated)
                                                     └─► AnnouncementQueue ─► audio thread: alert sound (MediaPlayer) + speech (SpeechSynthesizer)
```

- **Policy crate (`monarch-notify`)**, pure and unit-tested: `classify` maps an event kind and outcome to a `Category` and builds title, body and spoken text (speech is generic and never contains summaries or paths); `Category::default_priority` encodes Low / Normal / High / Critical; `NotificationPreferences` (stored inside the desktop settings document, sanitized on load and save) hold thresholds for notifications, history, sound and voice, the alert style, voice name/volume/rate, quiet hours, per-agent settings and per-category priority overrides; `decide` applies them together with the local time and the Windows state; `Deduplicator` suppresses the same `(agent, session, category)` within 30 s; `AnnouncementQueue` is bounded (6), merges identical items, evicts lower priorities when full and drops items older than 60 s; `AlertSound::for_alert` picks the recorded sound (permission prompts have their own; other alerts sound by priority) and `chime::wav` synthesizes a fallback chime per priority. The recordings live in `src-tauri/sounds/` and are embedded with `include_bytes!`.
- **Desktop service**: one async task subscribes to the bus. Each alert is stored first (`notifications.event_seq` is unique, so an event never produces two entries; the newest 500 are kept), then shown and queued. A bus lag skips alerts instead of announcing them late. Audio plays on a dedicated OS thread, reading volume, voice and style at play time.
- **Windows backend (`platform_windows.rs`)**, WinRT only, no `unsafe`: toasts (`ToastNotificationManager`, text XML-escaped, Windows sound muted because Monarch plays its own chime); `ToastNotifier.Setting` and `ToastNotificationManagerForUser.NotificationMode` (Do not disturb / Focus Assist) decide whether Monarch may make sound — toasts are always handed to Windows, which applies its own rules; `MediaPlayer` (kept out of the media overlay) plays chimes and speech from memory streams. Other platforms compile a no-op backend (`platform_other.rs`) so CI on Linux builds and tests everything else.
- **ElevenLabs voice (`elevenlabs.rs`)**: when the speech engine is ElevenLabs (default voice "Bunty", `ibbx9zDYGvLgtYzRbqqG`), the audio thread asks for `POST https://api.elevenlabs.io/v1/text-to-speech/{voice_id}` (`xi-api-key` header, `eleven_multilingual_v2`, `mp3_44100_128`) through WinRT `HttpClient` (system TLS and proxy, 10 s limit, 2 MiB cap), validates the MP3 and caches it under `voice-cache/` (keyed by voice, model, format and text; newest 200 kept). Phrases are generic, so after the first use each alert plays from disk. The key is read from Windows Credential Manager (`PasswordVault`) on first use. Every failure falls back to the Windows voice; the last error is broadcast as `voice-status-changed` and shown in Settings. Secret store and transport are traits, so tests never touch Credential Manager or the network.
- **Click-to-open**: a toast's `Activated` handler shows the dashboard, emits `notification-activated` (the Notifications screen opens with that alert focused and its session details expanded) and marks it read. Clicking a toast later from the Windows notification center launches Monarch normally, which opens the dashboard.
- **Approvals**: permission alerts name the waiting agent and session and tell the user to respond there. No Monarch control approves, denies or answers a prompt; dismissing an alert only removes it from Monarch's history.

### Intelligence (`crates/monarch-insights`, `src-tauri/src/insights.rs`)

Two layers that are never mixed: **observed facts**, computed locally from stored events, and an optional **AI interpretation** of those facts.

- **Analytics** (`analytics.rs`): SQL aggregates (`activity_counts`, `daily_sessions`, `session_totals`, `live_sessions` in `monarch-storage`) grouped by local day (the caller passes the UTC offset), agent, project, kind and outcome; folded in Rust into totals, agent and project breakdowns, every day of the period and 7-day weeks ending today. Definitions are documented in the module; rates use only reported outcomes and are `null` without data.
- **Facts** (`facts.rs`, `sanitize.rs`): events become `FactEvent`s whose text is re-redacted (shared `Redactor` + absolute paths reduced to file names, URLs to hosts, e-mail addresses removed, bounded length). `Digest` produces the "Observed" sentences; `observed_context` builds notification context from the session's latest notable steps.
- **AI** (`service.rs`, `prompt.rs`, `provider.rs`, `limiter.rs`): `Prompt` holds rules (facts only, no percentages, plain prose) plus observed lines and up to 60 event lines. `provider.rs` builds and parses requests for Google AI (`generateContent`, `x-goog-api-key`), Groq (OpenAI-compatible chat completions, bearer key) and Anthropic (Messages API, `x-api-key`) without I/O. `InsightsService::generate` checks the AI switch and key, then the `ai_summaries` cache (keyed by scope, input hash, provider and model), then takes the single in-flight permit and the per-minute/per-day `RateLimiter`, sends through the injected `Transport` on a blocking thread, and passes the answer through `Prompt::accept` (markdown stripped, sentence limit, sentences with percentages absent from the input dropped).
- **Desktop** (`insights.rs`): API keys per provider in Credential Manager (`Monarch AI (<provider>)`), HTTPS through WinRT `HttpClient` (45 s, 512 KiB cap). The notification worker submits a `ContextJob` after the toast and audio have been dispatched; a bounded queue (32, dropped when full) feeds one worker that stores `observed_context` and, if enabled, `ai_context`, then emits `notifications-changed`.

### Live data source (`apps/desktop/src/data/live`)

The dashboard and widget each open their own connection to `GET /v1/ws`.

- **Endpoint:** `get_event_service` (dashboard and widget capabilities) returns `ws://127.0.0.1:<port>/v1/ws` and the token. The token is offered as the `monarch.token.<token>` subprotocol, never put in the URL. The CSP allows `connect-src ws://127.0.0.1:*`.
- **Protocol** (`protocol.ts`): every message is validated; invalid entries are dropped. `packages/event-schema/fixtures/ws-messages.json` is tested on both sides (`crates/monarch-engine/tests/ws_contract.rs` and `protocol.test.ts`).
- **State** (`model.ts`): snapshots replace (`reset`) or extend the history, events append once by `seq`, sessions are keyed by `(agent, sessionId)`. Memory is bounded (1,000 events, 500 sessions). Engine states map to UI states (`completed` without `endedAtMs` shows as idle, because the session is still open); `interrupted` and `disconnected` are shown as such. Values the engine does not track (prompt and file counters, branch, language) are left unset and hidden in the UI. Per-day session time for the analytics charts is each session's span from start to last event, split at local midnight.
- **Connection** (`liveSource.ts`): the first snapshot is delivered at once, later updates are coalesced (100 ms). A connection without a snapshot within 10 s is abandoned. When the connection drops, the last data stays visible as offline and the source reconnects (1, 2, 5, 10, 30 s) with `since=<last seq>`, looking up the endpoint again in case the port changed. Before any data arrives, failures are shown as an error while retrying continues.
- **Acknowledged prompts** are kept in `DataProvider` as an overlay keyed by session and the time it started waiting, so live updates do not bring them back and a new request for input is shown again.

## Architectural decisions

Short records of decisions that shape the codebase. Add a new entry rather than rewriting an old one; mark superseded entries.

### AD-1: Monorepo with pnpm and Cargo workspaces

**Decision:** One repository. `pnpm` workspace for `apps/*`, `extensions/*`, `packages/*`. Cargo workspace for `apps/desktop/src-tauri` and `crates/*`.
**Why:** The event schema is shared by Rust and TypeScript code and must change atomically across both. One CI pipeline covers everything.

### AD-2: Shared Rust crates outside the Tauri app

**Decision:** Domain code (event model, storage) lives in `crates/`, independent of Tauri.
**Why:** Fast unit tests without a webview, a clear boundary between domain logic and the desktop shell, and reuse by future components (for example a hook helper binary).

### AD-3: One normalized event schema, mirrored in Rust and TypeScript

**Decision:** Rust (`monarch-events`) and TypeScript (`@monarch/event-schema`) define the same `AgentEvent`. Instead of code generation, both are tested against `contract.json` and shared JSON fixtures.
**Why:** Code generation adds build tooling for a small, slow-changing schema. The contract tests catch drift in CI just as reliably.
**Revisit when:** The schema grows beyond a handful of types.

### AD-4: SQLite with sqlx and embedded migrations

**Decision:** `sqlx` with bundled SQLite, runtime queries (no compile-time `DATABASE_URL`) and migrations embedded via `sqlx::migrate!`.
**Why:** Async on the same Tokio runtime as Tauri. Builds need no database or system SQLite. Migrations are checksummed.

### AD-5: Configuration from environment variables, not `.env` files

**Decision:** The desktop backend reads `MONARCH_*` variables from the process environment. No `.env` loading at runtime.
**Why:** A desktop app is not started from the repository directory, so a `.env` file would be ignored or picked up by accident. User settings belong in the app's settings UI (planned). Environment variables are for development and diagnostics only.

### AD-6: Validation lives with the schema

**Decision:** `AgentEvent::validate` enforces size limits, non-blank identifiers and no control characters. Unknown JSON fields are rejected.
**Why:** Every ingestion path (hooks, extension, future sources) gets the same guarantees. Bounded fields keep the database and UI safe from oversized or malformed input.

### AD-7: Windows created in Rust; desktop settings as one JSON document

**Decision:** The dashboard and widget are built in `windows.rs`, not in `tauri.conf.json`. Desktop preferences are a single `serde(default)` JSON document in `app_settings`, written by a debounced background task and flushed on exit. The OS registry, not the settings table, is the source of truth for launch on startup.
**Why:** The widget must be positioned in physical pixels before it becomes visible (no flash, correct on mixed-DPI setups). One tolerant document lets fields be added without migrations, and debouncing turns a drag (many `Moved` events per second) into a single write. The user can disable startup entries in Task Manager, so Monarch reads the real state.

### AD-8: App commands are access-controlled per window

**Decision:** `build.rs` declares every app command through `AppManifest::commands`, which generates `allow-*` permissions and makes Tauri enforce capabilities for app commands. Each window has its own capability (`dashboard.json`, `widget.json`) listing only what it uses; `core:default` is not granted. Plugin commands are not granted to any window.
**Why:** Least privilege: the widget can drag, expand, hide itself and open the dashboard (optionally on one session), but cannot change other preferences or register autostart. A frontend test checks that every command the client calls is declared in `build.rs`.

### AD-9: The UI reads activity through a `DataSource`; preview data is isolated

**Decision:** Screens and the widget read agent activity only through `DataProvider`, which subscribes to a `DataSource` (`src/data/source.ts`). Inside the desktop app the composition roots (`main.tsx`, `widget/main.tsx`) pass the live source (`src/data/live/`). A plain browser (`pnpm dev`) has no backend, so it gets the preview source from `src/mocks/`, loaded with a dynamic import so the desktop app never loads it; the top bar shows a "Preview data" badge whenever `source.kind === "preview"`.
**Why:** The full interface can be built and reviewed before the backend exists, without fabricated data leaking into production modules. Adding the live source changed only the entry points and made `DataSource` push-based (`subscribe` instead of a one-shot `load`). The preview source can simulate loading, empty, disconnected and error states so each is designed and tested.

### AD-10: Event engine as a loopback HTTP + WebSocket service with a single writer

**Decision:** A Tauri-independent crate runs an axum server on `127.0.0.1`. Adapters POST events with a per-install bearer token read from `event-service.json`; the UI subscribes over WebSocket. A bounded queue feeds one processor task that performs every database write and publishes to a bounded broadcast bus. Sequence numbers are event row ids, which reconnecting clients use to resume.
**Why:** HTTP is easy to call from hook scripts in any language and from the VS Code extension; WebSocket reaches the webview without new Tauri permissions. A single writer gives a total order of session changes (SQLite serializes writes anyway), so state transitions stay simple and testable as a pure function. Bounded queues keep memory flat under bursts and turn overload into explicit `503`s instead of latency. Persisting before acknowledging gives adapters at-least-once delivery, and `(agent, eventId)` de-duplication makes retries safe.
**Revisit when:** Event volume needs batched writes, or a remote (non-loopback) client is required.

### AD-11: Claude Code hooks run the Monarch executable itself, asynchronously

**Decision:** The Claude Code connector registers exec-form `async` command hooks that run `monarch-desktop.exe --monarch-claude-code-hook`, handled in `main()` before Tauri starts. The hook delivers over the existing HTTP endpoint and buffers to a bounded on-disk spool when Monarch is unreachable. Only handlers whose first argument is the Monarch marker are ever added or removed from `settings.json`.
**Why:** The executable always exists at a known path in development and installed builds, so no separate sidecar must be bundled and kept in sync. Exec form avoids shell quoting and injection. `async` hooks never delay Claude Code and their output is ignored, so the integration is structurally unable to approve or block anything. Reusing `POST /v1/events` keeps a single authenticated ingestion path; the spool turns Monarch downtime into delayed rather than lost events.
**Revisit when:** Claude Code offers a push mechanism that needs no process per event, or hook volume makes process start-up cost noticeable.

### AD-12: Hook connectors share a runtime crate; provider logic stays separate

**Decision:** Delivery, buffering, redaction, text bounding and config-file editing live in `monarch-hook-runtime`. Each connector crate (`monarch-claude-code`, `monarch-antigravity`) owns only its payload schema, event mapping, hook configuration format and health rules, and connectors do not depend on each other.
**Why:** The Antigravity connector needed the same delivery guarantees as Claude Code (at-least-once, bounded buffer, redaction). Copying the code would have let the two drift; depending on the Claude Code crate would have coupled unrelated integrations.

### AD-13: The Antigravity hook answers neutrally and synchronously

**Decision:** Antigravity hooks are synchronous and their stdout is parsed, so Monarch's hook always prints a valid, neutral response before doing any work: `{"decision":"allow"}` for `PreToolUse` (defer to the next hook or the default policy, never `auto_approve`) and `{}` for every other event, then delivers with a 300 ms connect timeout.
**Why:** An empty or invalid response risks being treated as a failed hook, and a slow one delays the agent. Answering first means delivery problems can never change what Antigravity decides.

### AD-15: AI summarizes observed facts, on demand, and never replaces them

**Decision:** AI providers receive only the locally built, sanitized fact digest and event lines — never raw events, code, prompts or paths — and their answer is shown beside the facts, labelled as an interpretation. Summaries are generated on explicit request (notification context only when separately enabled), cached by exact input and limited per minute and per day. The provider HTTP format lives in a pure module; transport and key storage are injected.
**Why:** It keeps Monarch useful without any AI account, bounds cost and data exposure, makes caching exact (same facts → same request → cache hit), and lets every provider adapter be tested without network access. Filtering unsupported percentages enforces the rule that Monarch never reports invented progress.

### AD-14: Notifications use WinRT directly; Monarch owns the alert sound

**Decision:** Toasts, speech and audio go through the `windows` crate's WinRT bindings (already in the dependency tree through Tauri) instead of `tauri-plugin-notification` or a speech crate. Toasts are sent with Windows' sound muted; Monarch plays its own synthesized chime through `MediaPlayer`. Audio is suppressed while Windows notifications are off for Monarch or Do not disturb is on.
**Why:** The notification plugin cannot report clicks on Windows desktop, and toast sounds cannot be volume-controlled or used without a banner (sound-only mode). WinRT gives click activation, voice selection, volume and rate with safe APIs, so the workspace-wide `unsafe_code = "forbid"` stays intact. Windows cannot silence sounds Monarch plays itself, so Monarch checks the same settings Windows uses before playing.
