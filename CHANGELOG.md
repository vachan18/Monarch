# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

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
