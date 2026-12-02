# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Google Antigravity integration (Phase 5, `monarch-antigravity` crate): the documented hooks `SessionStart`, `PreInvocation`, `PreToolUse`, `PostToolUse`, `PostInvocation` and `Stop` mapped to normalized events keyed by `conversationId`, with model names in summaries, project attribution across multi-root workspaces, tool failures and stop reasons (errors, cancellation, invocation and token limits). No permission or session-end events are emitted, because Antigravity exposes no hooks for them. The hook (`--monarch-antigravity-hook`) answers every event with a neutral response (`{"decision":"allow"}` for `PreToolUse`, `{}` otherwise), always exits 0, tolerates protobuf JSON variants and buffers events while Monarch is unavailable.
- Settings → Google Antigravity card: turn global hooks (`~/.gemini/config/hooks.json`) on/off, add, repair and remove workspace hooks (`<workspace>/.agents/hooks.json`), and see health, warnings, last event and buffered events. Monarch only adds or removes its own `monarch` entry (backup, atomic write, invalid files untouched, emptied files removed). New commands `get_antigravity_status`, `set_antigravity_enabled`, `add_antigravity_workspace`, `remove_antigravity_workspace` (dashboard window only).
- Claude Code integration (Phase 3, `monarch-claude-code` crate): official lifecycle hooks (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `PermissionRequest`, `Notification`, `Stop`, `StopFailure`, `TaskCompleted`, `SessionEnd`) mapped to normalized events with session and project correlation; secret redaction of summaries; delivery to the local event service with a bounded on-disk buffer while Monarch is unavailable, drained by later hooks and at app start. Monarch's executable handles the hook (`--monarch-claude-code-hook`) as an `async` exec-form command, so it never blocks Claude Code or answers permission requests.
- Settings → Claude Code card: turn the integration on/off, repair outdated hooks, and see health, last event, buffered events and the settings file. Monarch only adds or removes its own entries in `~/.claude/settings.json` (backup, atomic write, invalid files untouched). New commands `get_claude_code_status` and `set_claude_code_enabled` (dashboard window only).
- `docs/INTEGRATIONS.md`.

### Changed

- Delivery, buffering, redaction and config-file editing moved from `monarch-claude-code` into the new shared `monarch-hook-runtime` crate, used by both hook connectors. Claude Code behaviour is unchanged.

- Event engine (Phase 2, `monarch-engine` crate): local HTTP ingestion on `127.0.0.1` with per-install bearer-token authentication, `Host` checks, 16 KiB body limit and schema validation; normalization; per-session lifecycle state machine (`detected`, `starting`, `running`, `waiting_for_input`, `completed`, `failed`, `interrupted`, `disconnected`); projects derived from workspace paths; bounded queue, single writer and event bus; SQLite persistence with `(agent, eventId)` de-duplication; WebSocket broadcasting with snapshot and replay for reconnecting clients; inactivity detection; graceful shutdown. Started by the desktop app, which writes `event-service.json` for adapters.
- Migration `20261203000000_event_engine`: `projects` table, session state/project columns, event `outcome`; maps stored schema v1 kinds to v2.
- `MONARCH_PORT` environment variable.

- Complete dashboard interface on preview data: Overview, Agent monitor (session list + detail with event stream), Activity timeline (search and agent/event/project filters, grouped by day), Projects, Analytics (stacked active-time chart with keyboard-accessible tooltips and table view, time per agent, most used tools), Notifications center (filter, mark read/unread, dismiss) and Settings.
- Floating widget redesign with compact, expanded and attention-required states, previewed in Settings. Monarch never offers to approve agent actions; the attention state points the user back to the agent.
- Dark-first design system: tokens in `styles/theme.css`, bundled Inter and JetBrains Mono (Fontsource, CSP-safe), shadcn/ui-style primitives on Radix, Lucide icons and Motion transitions that respect reduced motion.
- `DataSource` boundary with an isolated preview source (`src/mocks`) that simulates active, empty, loading, disconnected and error states; the UI labels preview data.
- Keyboard navigation: skip link, Ctrl+1…7 screen shortcuts, visible focus rings and accessible names throughout.
- Desktop foundation (Phase 1): dashboard window and a compact, transparent, draggable floating widget (expand/collapse, optional always-on-top) whose position is restored across restarts and kept on a connected monitor.
- System tray: open dashboard, show/hide widget, widget always-on-top, notifications preference, launch on Windows startup, exit. Closing or minimizing the dashboard keeps Monarch running in the tray.
- Launch on Windows startup (`tauri-plugin-autostart`); autostarted instances open in the tray only. A second launch focuses the running instance (`tauri-plugin-single-instance`).
- Desktop settings persisted in a new `app_settings` table (migration `20261202000000`), written with a 500 ms debounce and flushed on exit.
- Per-window capabilities (`dashboard`, `widget`) with generated permissions for each app command; `core:default` is no longer granted.

- `monarch-events` Rust crate and `@monarch/event-schema` TypeScript package: normalized `AgentEvent` schema (v1) with validation, kept in sync by shared contract tests.
- `monarch-storage` Rust crate: SQLite via sqlx (WAL, foreign keys) with an embedded initial migration for `sessions` and `events`.
- Desktop startup: environment configuration (`MONARCH_DATA_DIR`, `MONARCH_LOG`), `tracing` logging and database initialization in the app data directory.
- `.env.example`, `docs/ARCHITECTURE.md` (including architectural decisions) and `docs/EVENT_SCHEMA.md`.
- `pnpm check` and `pnpm check:rust` scripts.
- Monorepo foundation: pnpm workspace, Cargo workspace, Tauri 2 desktop shell (React, TypeScript, Vite, Tailwind CSS) and VS Code extension skeleton.
- Pinned toolchains (`.nvmrc`, `rust-toolchain.toml`) and shared editor, lint and format configuration.
- GitHub Actions workflows: CI (frontend, backend, security & quality), Windows build, CodeQL, dependency review.
- Dependabot configuration for npm, Cargo and GitHub Actions.
- Contribution guide, security policy, PR and issue templates.

### Changed

- **Breaking:** the product is renamed from DevPulse AI to **Monarch**, with the new logo and app icons. Renamed: Tauri identifier (`com.monarch.desktop`), executable (`monarch-desktop.exe`), Rust crates (`monarch-*`), npm packages (`@monarch/*`), environment variables (`MONARCH_*`), database file (`monarch.db`), WebSocket subprotocols (`monarch.v1`, `monarch.token.*`) and CI repository variables (`MONARCH_*`). On first start the existing data directory and database are moved to the new location. Applied SQL migrations are unchanged.

- **Breaking:** event schema v2. Event kinds are now `session_started`, `activity_started`, `activity_completed`, `permission_required`, `task_completed`, `agent_error`, `session_ended`, `build_completed`, `test_completed`; optional `outcome` (`success`/`failure`); shared `SessionState` enum. Rust, TypeScript, contract and fixtures updated together; preview data uses the new kinds.

- The dashboard settings view moved into the new Settings screen; desktop switches still use the backend commands.
