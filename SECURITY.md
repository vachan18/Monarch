# Security Policy

## Supported versions

DevPulse AI is in pre-release development. Security fixes are applied to the latest commit on `main` only.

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
- Tauri capabilities grant each desktop window only the permissions it needs, under a restrictive Content Security Policy. App commands are declared in `build.rs`, so Tauri rejects any command a window's capability does not grant. No window has shell, filesystem, HTTP or process permissions; plugin commands (autostart, single instance) are called only from Rust.
- The local event service listens on `127.0.0.1` only. Event submissions and WebSocket connections require a 256-bit per-install token (constant-time comparison, never logged, never accepted in URLs) stored in the per-user data directory. Requests whose `Host` is not the loopback address are rejected (DNS-rebinding protection). Request bodies are limited to 16 KiB and authenticated before they are read; events are schema-validated with bounded field lengths. Queues and WebSocket clients are bounded. Event summaries and workspace paths are never written to logs.
