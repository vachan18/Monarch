# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Complete dashboard interface on preview data: Overview, Agent monitor (session list + detail with event stream), Activity timeline (search and agent/event/project filters, grouped by day), Projects, Analytics (stacked active-time chart with keyboard-accessible tooltips and table view, time per agent, most used tools), Notifications center (filter, mark read/unread, dismiss) and Settings.
- Floating widget redesign with compact, expanded and attention-required states, previewed in Settings. DevPulse never offers to approve agent actions; the attention state points the user back to the agent.
- Dark-first design system: tokens in `styles/theme.css`, bundled Inter and JetBrains Mono (Fontsource, CSP-safe), shadcn/ui-style primitives on Radix, Lucide icons and Motion transitions that respect reduced motion.
- `DataSource` boundary with an isolated preview source (`src/mocks`) that simulates active, empty, loading, disconnected and error states; the UI labels preview data.
- Keyboard navigation: skip link, Ctrl+1…7 screen shortcuts, visible focus rings and accessible names throughout.
- Desktop foundation (Phase 1): dashboard window and a compact, transparent, draggable floating widget (expand/collapse, optional always-on-top) whose position is restored across restarts and kept on a connected monitor.
- System tray: open dashboard, show/hide widget, widget always-on-top, notifications preference, launch on Windows startup, exit. Closing or minimizing the dashboard keeps DevPulse running in the tray.
- Launch on Windows startup (`tauri-plugin-autostart`); autostarted instances open in the tray only. A second launch focuses the running instance (`tauri-plugin-single-instance`).
- Desktop settings persisted in a new `app_settings` table (migration `20261202000000`), written with a 500 ms debounce and flushed on exit.
- Per-window capabilities (`dashboard`, `widget`) with generated permissions for each app command; `core:default` is no longer granted.

- `devpulse-events` Rust crate and `@devpulse/event-schema` TypeScript package: normalized `AgentEvent` schema (v1) with validation, kept in sync by shared contract tests.
- `devpulse-storage` Rust crate: SQLite via sqlx (WAL, foreign keys) with an embedded initial migration for `sessions` and `events`.
- Desktop startup: environment configuration (`DEVPULSE_DATA_DIR`, `DEVPULSE_LOG`), `tracing` logging and database initialization in the app data directory.
- `.env.example`, `docs/ARCHITECTURE.md` (including architectural decisions) and `docs/EVENT_SCHEMA.md`.
- `pnpm check` and `pnpm check:rust` scripts.
- Monorepo foundation: pnpm workspace, Cargo workspace, Tauri 2 desktop shell (React, TypeScript, Vite, Tailwind CSS) and VS Code extension skeleton.
- Pinned toolchains (`.nvmrc`, `rust-toolchain.toml`) and shared editor, lint and format configuration.
- GitHub Actions workflows: CI (frontend, backend, security & quality), Windows build, CodeQL, dependency review.
- Dependabot configuration for npm, Cargo and GitHub Actions.
- Contribution guide, security policy, PR and issue templates.

### Changed

- The dashboard settings view moved into the new Settings screen; desktop switches still use the backend commands.
