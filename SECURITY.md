# Security Policy

## Supported versions

Monarch is in pre-release development. Security fixes are applied to the latest commit on `main` only.

## Reporting a vulnerability

**Do not open a public issue for security problems.**

Report vulnerabilities privately through **Security → Advisories → Report a vulnerability** on this repository (GitHub private vulnerability reporting), or contact the maintainers directly.

Please include:

- A description of the issue and its impact.
- Steps to reproduce or a proof of concept.
- Affected component (desktop app, Rust backend, VS Code extension, CI) and version/commit.

You can expect an acknowledgement within 5 business days. We will keep you informed while we work on a fix and credit you in the advisory unless you prefer otherwise.

## Security practices in this repository

- Secrets, `.env` files, certificates and credentials are never committed. CI requires no secrets.
- GitHub Actions use least-privilege `permissions`, do not persist checkout credentials, and are pinned to full commit SHAs.
- Dependencies are monitored by Dependabot, `pnpm audit` and `cargo audit` (RustSec) on every CI run. CodeQL and dependency review run when GitHub Code Security is available.
- Tauri capabilities grant each desktop window only the permissions it needs, under a restrictive Content Security Policy. App commands are declared in `build.rs`, so Tauri rejects any command a window's capability does not grant. No window has shell, filesystem, HTTP or process permissions; plugin commands (autostart, single instance) are called only from Rust. The CSP allows network connections only to the app itself, Tauri IPC and WebSockets on `127.0.0.1`.
- The local event service listens on `127.0.0.1` only. Event submissions and WebSocket connections require a 256-bit per-install token (constant-time comparison, never logged, never accepted in URLs) stored in the per-user data directory. Requests whose `Host` is not the loopback address are rejected (DNS-rebinding protection). Request bodies are limited to 16 KiB and authenticated before they are read; events are schema-validated with bounded field lengths. Queues and WebSocket clients are bounded. Event summaries and workspace paths are never written to logs. Logs stay on the PC, in a size-limited file in the per-user local app data directory. The dashboard and widget receive the token through the `get_event_service` command to open the activity stream; it is offered as a WebSocket subprotocol, never in a URL, and the command's result type has no `Debug` output.
- Notifications never act on the agent: permission alerts point the user to the agent session, and no Monarch control (notification click, dismiss, history action) approves, denies or answers a prompt. Toast text is XML-escaped, spoken text is generic (summaries, paths and tool names are never read aloud), and the notification commands are granted to the dashboard window only.
- The optional ElevenLabs voice uses the user's own API key, stored in Windows Credential Manager. The key is never written to the settings database, logs or error messages, and is never returned to the UI (the UI only learns whether one is saved). It is sent only to `https://api.elevenlabs.io` over HTTPS (Windows certificate validation). Only the generic announcement phrases are sent, once each, then served from a local cache; voice IDs are restricted to letters and digits before they are placed in the request path, and responses are size-capped and checked to be MP3 audio.
- AI summaries are off by default and use the user's own API key per provider (Google AI, Groq, Anthropic), stored in Windows Credential Manager and never written to the settings database, logs or error messages, nor returned to the UI. Keys are sent only in request headers (never URLs) to `generativelanguage.googleapis.com`, `api.groq.com` or `api.anthropic.com` over HTTPS. What is sent is limited to sanitized facts built locally from recorded events: counts, event kinds, tool names, outcomes and — unless the user turns this off — one-line event descriptions after redaction (secrets, sensitive environment values, e-mail addresses, absolute paths reduced to file names, URLs to hosts). Source code, prompts, tool output and full paths are never sent (Monarch does not record them). Model names are validated before they are placed in a URL, responses are size-capped, provider error bodies are never shown, and requests are cached and limited per minute and per day.
- The Claude Code integration only adds and removes its own hook entries in `settings.json` (backup first, atomic write, never rewrites invalid files) and stores no token there. Its hooks are `async` exec-form commands that print nothing, so they cannot approve, deny or block anything and involve no shell. Hook payloads are reduced to metadata: prompts, file contents, tool output and assistant messages are never read into Monarch, and summaries are redacted for credentials and sensitive environment values. See [docs/INTEGRATIONS.md](docs/INTEGRATIONS.md#claude-code).
- The Google Antigravity integration only adds and removes its own `monarch` entry in `hooks.json` (global or workspace; backup first, atomic write, never rewrites invalid files, never replaces an entry it did not create) and stores no token there. Antigravity runs hook commands through `cmd.exe`, so Monarch quotes the executable and data-directory paths and refuses paths containing `"`, `%` or `!`. The hook answers every event with a neutral response — `allow` for `PreToolUse`, which defers to Antigravity's own permission policy and is never `auto_approve` — so it cannot approve, deny or block anything. Prompts (`lastUserInput`), command lines, file contents, error text and transcript paths are never read into Monarch, and summaries are redacted. Workspace paths added from the UI are validated in the backend. See [docs/INTEGRATIONS.md](docs/INTEGRATIONS.md#google-antigravity).
