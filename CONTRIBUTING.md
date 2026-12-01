# Contributing to DevPulse AI

## Workflow

1. Sync `main`: `git switch main && git pull`.
2. Create a branch with a type prefix:

   | Prefix     | Use for               | Example                                                                            |
   | ---------- | --------------------- | ---------------------------------------------------------------------------------- |
   | `feature/` | New functionality     | `feature/desktop-foundation`, `feature/event-engine`, `feature/claude-integration` |
   | `fix/`     | Bug fixes             | `fix/notification-handler`                                                         |
   | `docs/`    | Documentation         | `docs/architecture`                                                                |
   | `chore/`   | Tooling, dependencies | `chore/bump-tauri`                                                                 |
   | `ci/`      | Workflows             | `ci/cache-tuning`                                                                  |

3. Commit using [Conventional Commits](https://www.conventionalcommits.org/):

   ```text
   <type>(<optional scope>): <imperative summary>

   feat(desktop): add system tray icon
   fix(vscode): handle missing workspace folder
   docs: describe event engine architecture
   ci: cache cargo registry on windows builds
   ```

   Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`.
   Scopes: `desktop`, `backend`, `vscode`, `ci`, `deps`. Mark breaking changes with `!` (`feat!:`) or a `BREAKING CHANGE:` footer.

4. Run the local checks (below), push, and open a pull request against `main` using the PR template.
5. Merge with **squash merge** once CI is green and review is complete; the PR title becomes the commit message, so keep it conventional.

## Local checks (same as CI)

```powershell
pnpm install --frozen-lockfile
pnpm lint
pnpm typecheck
pnpm test
pnpm build
pnpm format:check

cargo fmt --all --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
```

## Tests

- Frontend: colocate Vitest tests as `*.test.ts(x)` next to the code under `apps/desktop/src`.
- Rust: unit tests in `#[cfg(test)] mod tests` beside the code; integration tests in `apps/desktop/src-tauri/tests/`.
- Every feature or fix ships with tests that would fail without it. Do not add placeholder tests just to make a suite look populated.

## Security rules

- Never commit `.env` files, API keys, tokens, certificates or credentials. `.gitignore` blocks common patterns, but you are responsible for what you stage.
- CI must not depend on API credentials. If a future job needs a secret, use GitHub Actions secrets, scope it to that job, and never echo it.
- Pin new GitHub Actions to a full commit SHA with a version comment: `uses: owner/action@<sha> # vX.Y.Z`.
- Keep workflow `permissions` minimal and declare extra scopes per job.
- Add Tauri capabilities/permissions only as needed, and justify them in the PR.

## Recommended branch protection for `main`

Configure under **Settings → Rules → Rulesets** (or **Branches → Branch protection rules**).

> Rulesets and branch protection for **private** repositories require GitHub Pro, Team or Enterprise. On GitHub Free they are only available for public repositories.

- Require a pull request before merging (1 approval once there is more than one maintainer; dismiss stale approvals on new commits).
- Require status checks to pass, with the branch up to date before merging:
  - `CI passed` (aggregates Frontend, Backend and Security & quality)
  - `Windows build (Tauri)` — _only if_ you remove the `paths` filter from `build-windows.yml`; a path-filtered check that never runs would block unrelated PRs.
  - `CodeQL (…)` and `Dependency review` — only once they are enabled (public repo or Code Security).
- Require conversation resolution before merging.
- Require linear history (squash or rebase merges only).
- Block force pushes and branch deletion.
- Do not allow bypassing the above, including for administrators.
- Repository settings: enable _Automatically delete head branches_, allow squash merging only, and set _Default commit message_ to _Pull request title_.
