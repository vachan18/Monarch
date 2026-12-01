## Summary

<!-- What does this PR change, and why? Link the issue: "Closes #123". -->

## Type of change

- [ ] `feat` — new feature
- [ ] `fix` — bug fix
- [ ] `docs` — documentation only
- [ ] `refactor` / `perf` — no behaviour change / performance
- [ ] `test` — tests only
- [ ] `build` / `ci` / `chore` — tooling, dependencies, workflows

## How was this tested?

<!-- Commands run, manual steps, screenshots for UI changes. -->

## Checklist

- [ ] PR title follows [Conventional Commits](https://www.conventionalcommits.org/) (e.g. `feat(desktop): add tray icon`)
- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test` pass locally
- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test` pass locally (if Rust changed)
- [ ] Tests added or updated for new behaviour
- [ ] Docs / `CHANGELOG.md` updated where relevant
- [ ] No secrets, API keys, `.env` files or build artifacts committed
- [ ] New Tauri permissions/capabilities are the minimum required and explained above
