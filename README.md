![Monarch — Desktop Monitoring Platform](.github/assets/monarch-banner.png)

# Monarch

[![CI](https://github.com/vachan18/Monarch/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/vachan18/Monarch/actions/workflows/ci.yml)
[![Windows Build](https://github.com/vachan18/Monarch/actions/workflows/build-windows.yml/badge.svg?branch=main)](https://github.com/vachan18/Monarch/actions/workflows/build-windows.yml)
[![CodeQL](https://github.com/vachan18/Monarch/actions/workflows/codeql.yml/badge.svg?branch=main)](https://github.com/vachan18/Monarch/actions/workflows/codeql.yml)

> Badges render only for signed-in collaborators while the repository is private.

**Monarch** is a desktop monitoring platform for AI-assisted development on Windows for AI-assisted development. It watches activity from **Claude Code**, **Google Antigravity** and **VS Code / GitHub Copilot** and surfaces what matters — sessions waiting for input, finished tasks, errors — in one place.

> **Status: in development.** The desktop shell, event engine and the **Claude Code**, **Google Antigravity** and **VS Code / Copilot** integrations are implemented, and the dashboard and widget show live activity from the event engine. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and [docs/INTEGRATIONS.md](docs/INTEGRATIONS.md).

## Technology stack

| Layer            | Technology                                                                                      |
| ---------------- | ----------------------------------------------------------------------------------------------- |
| Desktop shell    | [Tauri 2](https://v2.tauri.app/) (Rust, WebView2)                                               |
| UI               | React 19 + TypeScript, Vite, Tailwind CSS 4, shadcn/ui-style components (Radix), Motion, Lucide |
| Backend          | Rust (stable, pinned in `rust-toolchain.toml`)                                                  |
| Storage          | SQLite via sqlx (bundled, WAL, embedded migrations)                                             |
| Editor extension | VS Code extension (TypeScript)                                                                  |
| Tooling          | pnpm workspace, Cargo workspace, ESLint, Prettier, Vitest                                       |
| CI               | GitHub Actions, Dependabot, CodeQL                                                              |

## Repository structure

```text
Monarch/
├── apps/
│   └── desktop/                 # Tauri desktop application
│       ├── src/                 # React + TypeScript frontend (dashboard + widget)
│       ├── src-tauri/           # Rust desktop shell (windows, tray, settings, startup)
│       │   ├── capabilities/    # Per-window Tauri permission sets (least privilege)
│       │   ├── icons/           # Application icons
│       │   ├── src/             # lib.rs, windows.rs, tray.rs, settings.rs, ...
│       │   └── tauri.conf.json
│       ├── index.html           # Dashboard window entry
│       ├── widget.html          # Floating widget window entry
│       └── vite.config.ts       # Vite + Vitest config
├── crates/
│   ├── monarch-claude-code/    # Claude Code hooks connector
│   ├── monarch-engine/         # Local event service: ingestion, sessions, projects, WebSocket
│   ├── monarch-events/         # Normalized agent event model + validation (Rust)
│   ├── monarch-insights/       # Analytics, observed-fact summaries, optional AI (Google AI, Groq, Anthropic)
│   ├── monarch-notify/         # Notification policy: priorities, preferences, quiet hours, dedup, alert sounds
│   └── monarch-storage/        # SQLite access + migrations/
├── packages/
│   └── event-schema/            # Normalized agent event model (TypeScript) + shared contract
├── extensions/
│   └── vscode/                  # VS Code extension
├── docs/                        # ARCHITECTURE.md, EVENT_SCHEMA.md, INTEGRATIONS.md
├── .github/                     # Workflows, templates, Dependabot
├── .env.example                 # Documented environment variables
├── Cargo.toml / Cargo.lock      # Rust workspace
├── package.json / pnpm-lock.yaml / pnpm-workspace.yaml
├── rust-toolchain.toml / .nvmrc # Pinned toolchains
└── eslint.config.js / .prettierrc / .editorconfig
```

## Prerequisites

| Tool                                                                                    | Version               | Notes                                                                 |
| --------------------------------------------------------------------------------------- | --------------------- | --------------------------------------------------------------------- |
| Windows                                                                                 | 10 / 11               | Primary target platform                                               |
| [Node.js](https://nodejs.org/)                                                          | 24 LTS (see `.nvmrc`) | `nvm use` / `fnm use`                                                 |
| [pnpm](https://pnpm.io/)                                                                | 10.x                  | `corepack enable` picks the version from `package.json`               |
| [Rust](https://rustup.rs/)                                                              | via rustup            | `rust-toolchain.toml` installs the pinned version automatically       |
| [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) | latest                | Workload **Desktop development with C++** (MSVC linker + Windows SDK) |
| [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)                    | evergreen             | Preinstalled on Windows 11                                            |

See the [Tauri prerequisites guide](https://v2.tauri.app/start/prerequisites/) for details.

## Installation

```powershell
git clone https://github.com/vachan18/Monarch.git
cd Monarch
corepack enable
pnpm install
rustup toolchain install   # installs the toolchain from rust-toolchain.toml
```

## Development commands

| Command                                                                | Description                                                               |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| `pnpm dev`                                                             | Run the desktop app with hot reload (`tauri dev`)                         |
| `pnpm --filter @monarch/desktop dev`                                   | Run the frontend only in a browser (port 1420)                            |
| `pnpm build`                                                           | Build all JS/TS packages (desktop frontend, VS Code extension)            |
| `pnpm tauri build`                                                     | Build the release desktop app and Windows installers                      |
| `pnpm lint` / `pnpm lint:fix`                                          | ESLint                                                                    |
| `pnpm typecheck`                                                       | TypeScript type checking for all packages                                 |
| `pnpm format` / `pnpm format:check`                                    | Prettier                                                                  |
| `pnpm check`                                                           | All JS/TS checks: lint, typecheck, test, format check                     |
| `pnpm check:rust`                                                      | All Rust checks: fmt, clippy (`-D warnings`), test                        |
| `cargo fmt --all`                                                      | Format Rust code                                                          |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Rust lints                                                                |
| `pnpm --filter monarch-vscode package`                                 | Build the VS Code extension as `extensions/vscode/monarch-connector.vsix` |
| `pnpm --filter monarch-vscode test:host`                               | End-to-end test of the extension in a local VS Code                       |

## Configuration

The desktop backend reads optional `MONARCH_*` environment variables (data directory, log filter, event service port). They are documented in [`.env.example`](.env.example). Monarch does not load `.env` files; set variables in your shell:

```powershell
$env:MONARCH_LOG = "debug"; pnpm dev
```

By default, the database is stored at `%APPDATA%\com.monarch.desktop\monarch.db`. Data from builds made before the rename (DevPulse AI, `%APPDATA%\com.devpulseai.desktop\devpulse.db`) is moved there automatically on first start.

Activity older than 92 days is deleted automatically. If something goes wrong, look in the log file: `%LOCALAPPDATA%\com.monarch.desktop\logs\monarch.log` (`logs` inside `MONARCH_DATA_DIR` if you set it).

Desktop preferences (floating widget visibility, position, size and always-on-top, notifications) are changed from the dashboard or the tray menu and stored in that database. Alert priorities, sound and voice, quiet hours and per-agent settings are under **Settings › Alerts, sound & voice**.

**Notifications and voice.** Monarch shows Windows notifications, plays an alert sound (a dedicated sound when an agent asks for permission, notification sounds otherwise) and (optionally) speaks alerts with an installed Windows voice. By default only High and Critical alerts (finished tasks, failed builds and tests, permission requests, agent errors) interrupt you; voice is off until you choose **Sound & voice**. While Windows notifications are off for Monarch or Do not disturb / Focus Assist is on, Monarch makes no sound. Development builds (`pnpm dev`) have no Start menu shortcut, so their notifications are attributed to Windows PowerShell; installed builds use Monarch's own identity. Spoken alerts use the ElevenLabs voice **Bunty – Smart Friendly Assistant** once you paste your ElevenLabs API key under **Settings › Alerts, sound & voice › Voice** (stored in Windows Credential Manager); without a key, offline, or if ElevenLabs refuses a request, the local Windows voice is used. Each announcement phrase is sent to ElevenLabs once and then played from a local cache. ElevenLabs only allows Voice Library voices such as Bunty through the API on paid plans. A permission alert tells you which session is waiting: answer the prompt in the agent itself — Monarch never approves or denies anything. **Launch on Windows startup** adds a per-user entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`; toggling it during `pnpm dev` registers the development executable, so turn it off again before switching to an installed build.

**Uninstalling.** Uninstall Monarch from Windows **Settings › Apps**. The uninstaller first removes Monarch's hooks from Claude Code and Antigravity; your own hooks and settings stay. Updating keeps the integrations on.

**AI summaries (optional).** Analytics, summaries of observed facts and notification context work without any AI provider. To add AI interpretations, open **Settings › AI summaries**, turn them on, choose **Google AI** (free tier), **Groq** (free plan) or **Anthropic** (paid), and paste an API key created in Google AI Studio, the GroqCloud console or the Claude Console — consumer subscriptions such as Gemini or Claude.ai do not include API access. Keys are stored in Windows Credential Manager. AI summaries are generated only when you click **Generate AI summary** (and, if you turn it on, for important alerts). Only sanitized facts are sent; see [SECURITY.md](SECURITY.md).

## Testing

```powershell
pnpm test        # frontend unit tests (Vitest)
cargo test       # Rust unit and integration tests
```

Current coverage: notification policy (classification, priorities and overrides, quiet hours across midnight, per-agent rules, Windows state, staleness, deduplication, the bounded announcement queue, chime synthesis) and a pipeline test from the real event engine's bus to stored notification history; the event engine end to end over real loopback HTTP and WebSocket connections (authentication, host checks, payload validation and limits, session state transitions, concurrent sessions, deduplication, persistence across restarts, inactivity, reconnection replay, client limits, graceful shutdown), event validation and the Rust ↔ TypeScript schema contract (both languages test the same `contract.json` and fixtures), database migrations, constraints and settings storage (in-memory and file-backed SQLite), environment configuration parsing, desktop settings persistence and write debouncing, multi-monitor widget placement, autostart argument detection, the frontend settings client (command names checked against `build.rs`), UI selectors and formatting, the widget state model, the preview data source, the live data source (message validation against a fixture the engine's serialization is also tested against, state replay and bounds, mapping to view models, reconnect with backoff and `since` replay, connect timeout, update coalescing, abort cleanup), and DOM tests (jsdom + Testing Library) for navigation, keyboard shortcuts, timeline filters, notifications (live history, read/dismiss/clear, notification-click navigation, approval guidance), alert settings and all widget states. The ElevenLabs client (request format, key validation, error mapping, caching, fallback) is unit-tested with a fake transport. The Windows backend has opt-in tests that really show a toast, play sound and speech, round-trip a test entry in Credential Manager and make an HTTPS request to ElevenLabs with an invalid key (`cargo test -p monarch-desktop -- --ignored winrt`, Windows only, not run in CI).

The VS Code extension has unit tests (Vitest, part of `pnpm test`), a Rust test that replays its events through the real event engine, and an end-to-end test in a real VS Code extension host (`pnpm --filter monarch-vscode test:host`, needs a local VS Code; not run in CI). See [docs/INTEGRATIONS.md](docs/INTEGRATIONS.md#vs-code--github-copilot).

Window, tray, autostart and minimize/restore behavior needs a real Windows desktop session and is verified manually with `pnpm dev` (see the pull request for the checklist); there is no automated GUI test harness yet.

## Continuous integration

| Workflow                                                           | Trigger                                            | What it does                                                                                                                                                                                                                                                                                                                        |
| ------------------------------------------------------------------ | -------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`ci.yml`](.github/workflows/ci.yml)                               | push/PR to `main`, manual                          | **Frontend:** frozen-lockfile install, ESLint, typecheck, Vitest, production build. **Backend:** `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`. **Security & quality:** pnpm + Cargo lockfile validation, Prettier check, `pnpm audit`, `cargo audit`. **CI passed:** single aggregate check for branch protection. |
| [`build-windows.yml`](.github/workflows/build-windows.yml)         | push/PR to `main` touching the desktop app, manual | Builds the Tauri release executable on `windows-latest`, validates it and uploads it as an artifact. The installer (NSIS) is opt-in.                                                                                                                                                                                                |
| [`codeql.yml`](.github/workflows/codeql.yml)                       | push/PR to `main`, weekly, manual                  | CodeQL analysis for Actions, JavaScript/TypeScript and Rust.                                                                                                                                                                                                                                                                        |
| [`dependency-review.yml`](.github/workflows/dependency-review.yml) | PR to `main`                                       | Blocks PRs that introduce dependencies with known high/critical vulnerabilities.                                                                                                                                                                                                                                                    |

Design choices:

- **Least privilege:** every workflow defaults to `contents: read` and does not persist checkout credentials. No secrets are required.
- **Pinned actions:** every action is pinned to a full commit SHA; Dependabot keeps the pins up to date.
- **No duplicate runs:** pushes run only on `main`; PRs run once per head commit, and newer pushes cancel outdated PR runs.
- **Caching:** pnpm store via `actions/setup-node`, Cargo via `Swatinem/rust-cache` (written only from `main`).

### Staged switches (repository variables)

Set these under **Settings → Secrets and variables → Actions → Variables**:

| Variable                                | Effect                                                                        |
| --------------------------------------- | ----------------------------------------------------------------------------- |
| `MONARCH_BUILD_INSTALLERS=true`         | `build-windows.yml` also produces and uploads the NSIS installer              |
| `MONARCH_ENABLE_CODEQL=true`            | Run CodeQL on a private repository (requires GitHub Code Security)            |
| `MONARCH_ENABLE_DEPENDENCY_REVIEW=true` | Run dependency review on a private repository (requires GitHub Code Security) |

CodeQL and dependency review are free for public repositories and run automatically there. On a private repository without Code Security they are **skipped, not failed**, and the free `pnpm audit` / `cargo audit` steps plus Dependabot alerts still cover vulnerable dependencies.

## Branching and contributions

- `main` is the stable, always-green default branch. Never push to it directly.
- Work on short-lived branches: `feature/event-engine`, `fix/notification-handler`, `docs/architecture`.
- Merge through pull requests with green CI, using [Conventional Commits](https://www.conventionalcommits.org/).

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full workflow and recommended branch protection, and [SECURITY.md](SECURITY.md) for reporting vulnerabilities.

## Roadmap

- [x] **Phase 0 — Foundation:** monorepo, toolchains, CI/CD quality gates, security automation
- [x] **Phase 1 — Desktop foundation:** dashboard and floating widget windows, system tray, minimize/close to tray, launch on Windows startup, persisted settings and widget position, SQLite persistence layer
- [ ] **Phase 2 — Event engine:** unified event model, ingestion and storage _(event model, authenticated local ingestion, sessions, projects, persistence, WebSocket broadcasting and the live UI data source done)_
- [x] **Phase 3 — Claude Code integration:** lifecycle hooks mapped to normalized events, safe install/remove in Claude Code settings, connector health, buffering while Monarch is unavailable
- [x] **Phase 4 — VS Code / GitHub Copilot integration:** Monarch Connector extension (workspace, terminals, terminal commands, tasks, saves, idle signal), opt-in Copilot status tool, redaction and configurable collection, reconnection and buffering, status-bar health, packaged `.vsix`
- [x] **Phase 5 — Google Antigravity integration:** documented hooks mapped to normalized events, safe install/remove in global and workspace `hooks.json`, neutral hook responses, connector health, buffering while Monarch is unavailable
- [x] **Phase 6 — Intelligent notifications and insights:** Windows notifications, sounds, voice, priorities, quiet hours, per-agent settings, deduplication and history; local analytics (tasks, failures, sessions, agent and project breakdowns, daily/weekly trends); observed-fact summaries for sessions, projects, recent activity, daily reports and errors; notification context; optional, cached and rate-limited AI summaries through Google AI, Groq or Anthropic with your own API key
- [ ] **Phase 7 — Signed installers and release pipeline**

## License

[MIT](LICENSE)
