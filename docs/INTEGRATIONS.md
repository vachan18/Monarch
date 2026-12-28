# Integrations

How Monarch receives activity from each coding agent. Every integration translates provider signals into the normalized [`AgentEvent`](EVENT_SCHEMA.md) and submits it to the local event service. Integrations are independent of each other.

| Agent                    | Status      | Mechanism                                   |
| ------------------------ | ----------- | ------------------------------------------- |
| Claude Code              | Implemented | Official lifecycle hooks (command hooks)    |
| VS Code / GitHub Copilot | Implemented | VS Code extension (stable Extension API)    |
| Google Antigravity       | Implemented | Documented Antigravity hooks (`hooks.json`) |

Delivery, buffering, redaction and config-file editing are shared by the hook-based connectors through [`crates/monarch-hook-runtime`](../crates/monarch-hook-runtime). Everything provider-specific — payload schema, event mapping, hook configuration format — stays in each connector's own crate. The VS Code extension runs inside VS Code and is written in TypeScript; it ports the same redaction rules and delivery semantics.

## Claude Code

Crate: [`crates/monarch-claude-code`](../crates/monarch-claude-code). Reference: [Claude Code hooks](https://code.claude.com/docs/en/hooks).

### Turning it on and off

Settings → **Claude Code** → switch. Turning it on adds Monarch's hooks to Claude Code's user settings, `~/.claude/settings.json` (or `$CLAUDE_CONFIG_DIR/settings.json` when Monarch is started with that variable), so every project is monitored. Turning it off removes them. Sessions that are already open load hooks at start-up, so restart them to begin monitoring.

The card shows the connector's health:

| Health          | Meaning                                                                                                            |
| --------------- | ------------------------------------------------------------------------------------------------------------------ |
| Off             | Monarch's hooks are not installed                                                                                  |
| Waiting         | Installed; no Claude Code event has arrived yet                                                                    |
| Connected       | Installed and events are arriving                                                                                  |
| Degraded        | Events are buffered, the last delivery failed, or `disableAllHooks` is set in Claude Code                          |
| Needs attention | `settings.json` cannot be read, or Monarch's hooks are outdated (for example Monarch moved) — use **Repair hooks** |

### How the settings file is changed

- Only Monarch's own handlers are added or removed. They are recognized by their first argument, `--monarch-claude-code-hook`. Your hooks, matcher groups and other settings keep their content and key order.
- Each Monarch handler is its own matcher group appended after yours; Claude Code runs all matching hooks, so your hooks keep working.
- A file that is not valid JSON, or whose `hooks` section is not shaped as documented, is never rewritten; the error is shown instead.
- Before each change the previous file is saved as `settings.json.monarch-backup`. The new file is written to a temporary file and renamed over the original. Nothing is written if nothing changes.

A Monarch handler looks like this (exec form: no shell is involved, so paths need no quoting):

```json
{
  "type": "command",
  "command": "C:\\Program Files\\Monarch\\monarch-desktop.exe",
  "args": [
    "--monarch-claude-code-hook",
    "--data-dir",
    "C:\\Users\\me\\AppData\\Roaming\\com.monarch.desktop"
  ],
  "timeout": 30,
  "async": true
}
```

The settings file contains no token. The hook reads the port and token from `event-service.json` in the data directory each time it runs.

### The hook process

Claude Code runs the Monarch executable with the payload on stdin. That mode is handled in `main()` before the desktop app starts (no window, tray or database). The process:

1. reads the payload, keeping only metadata fields — the prompt, tool output, file contents, the assistant's messages and the transcript path are skipped by the parser and never stored;
2. maps it to an `AgentEvent` (table below), redacting secrets from every summary;
3. posts it to `http://127.0.0.1:<port>/v1/events` (500 ms connect timeout, 7 s I/O timeout);
4. on success, re-sends up to 100 buffered events; if Monarch is unreachable or busy, appends the event to the buffer.

It writes nothing to stdout or stderr and always exits with status 0. Every hook except `SessionEnd` is `async`, so Claude Code neither waits for it nor reads its output: **Monarch cannot approve, deny or block anything**, and a stopped or slow Monarch never slows Claude Code down. `SessionEnd` runs synchronously because Claude Code exits right after it; with Monarch stopped it returns within the connect timeout.

### Event mapping

| Hook                 | Event kind            | Tool | Summary (examples)                                                                                | Outcome   |
| -------------------- | --------------------- | ---- | ------------------------------------------------------------------------------------------------- | --------- |
| `SessionStart`       | `session_started`     |      | Session started / resumed / cleared / compacted                                                   |           |
| `UserPromptSubmit`   | `activity_started`    |      | Prompt submitted (the prompt itself is never read)                                                |           |
| `PreToolUse`         | `activity_started`    | yes  | Claude's description of a command, `Editing main.rs`, `Fetching docs.rs`                          |           |
| `PostToolUse`        | `activity_completed`  | yes  | same as above                                                                                     | `success` |
| `PostToolUseFailure` | `activity_completed`  | yes  | `Failed: …`, `Interrupted` (the error text is not read)                                           | `failure` |
| `PermissionRequest`  | `permission_required` | yes  | `Needs permission: Editing main.rs`                                                               |           |
| `Notification`       | `permission_required` |      | Waiting for your input — only `elicitation_dialog`, `elicitation_url_dialog`, `agent_needs_input` |           |
| `Stop`               | `task_completed`      |      | Finished responding                                                                               |           |
| `StopFailure`        | `agent_error`         |      | `Stopped: rate limit reached` (from the error type only)                                          |           |
| `TaskCompleted`      | `activity_completed`  |      | `Task completed: <task title>` (the turn may continue)                                            | `success` |
| `SessionEnd`         | `session_ended`       |      | Session exited / cleared / Logged out / Session ended                                             |           |

Notes:

- `permission_prompt` notifications are ignored because `PermissionRequest` reports the same prompt; `idle_prompt` is ignored because `Stop` already reported that Claude finished. Other notification types and other hooks are not mapped.
- Tool summaries contain only a file name, a host name or the short description Claude writes for a command or subagent — never commands, patterns, contents or output.
- `sessionId` is Claude Code's `session_id`; events without one are dropped. `workspace` is `CLAUDE_PROJECT_DIR` (the project root), falling back to `cwd`.
- Tool events use `pre-<tool_use_id>` / `post-<tool_use_id>` as `eventId`, so a repeated hook is stored once. Other events get a random 128-bit id.
- `occurredAtMs` is when the hook process started. Buffered events keep it, so late delivery never moves a session's state backwards.

### Redaction

Before a free-text part (a command description, file name, task title) enters a summary, it is reduced to one line of at most 120 characters, and the following are replaced with `[REDACTED]`: values of environment variables with sensitive names (`*KEY*`, `*TOKEN*`, `*SECRET*`, `*PASSWORD*`, `*AUTH*`, …) present in the hook process; `name=value` pairs with sensitive names; credentials after `Bearer`/`Basic`; user info in URLs; Anthropic/OpenAI, GitHub, GitLab, Slack, AWS and Google API key formats, JWTs and PEM private keys; and long random-looking strings. Redaction errs on the side of hiding (a commit hash can be hidden too).

### Buffering while Monarch is unavailable

`%APPDATA%\com.monarch.desktop\connectors\claude-code\`:

| File              | Purpose                                                                               |
| ----------------- | ------------------------------------------------------------------------------------- |
| `spool.jsonl`     | Undelivered events, oldest first. At most 500; when full, the oldest are dropped      |
| `spool.lock`      | Exclusive OS lock held while a process changes the buffer (hooks run in parallel)     |
| `last-error.json` | The last delivery failure, shown in Settings; cleared by the next successful delivery |

Buffered events are delivered by the next hook that reaches Monarch, and by the desktop app as soon as it starts. An event is removed only after Monarch stored it (or rejected it as invalid), and re-sends are de-duplicated, so delivery is at least once without duplicates.

### Requirements and limitations

- Requires a Claude Code version that supports exec-form command hooks (`args`) and `async` hooks. Verified with Claude Code 2.1.283.
- Hooks point at the Monarch executable's current path. If Monarch is moved or reinstalled elsewhere, Settings shows **Needs attention**; use **Repair hooks**. Uninstalling Monarch removes the hooks (see [ARCHITECTURE.md](ARCHITECTURE.md#installer)).
- Hooks in project or managed settings, and `disableAllHooks`, are under the user's or organization's control; Monarch only reports `disableAllHooks` from the user settings file.
- Claude Code does not expose progress, so Monarch shows none.

### Tests

- Unit tests in each module of `crates/monarch-claude-code` (mapping, payload parsing, installer, health) and `crates/monarch-hook-runtime` (redaction, spool, transport, delivery).
- `crates/monarch-claude-code/tests/hooks.rs`: representative payloads in `tests/fixtures` (modeled on the hooks reference) mapped and delivered to a real event engine over loopback HTTP — session state transitions, session correlation, de-duplication, buffering while Monarch is stopped or not started, and recovery.

## Google Antigravity

Crate: [`crates/monarch-antigravity`](../crates/monarch-antigravity). Reference: [Antigravity hooks](https://antigravity.google/docs/hooks).

### Turning it on and off

Settings → **Google Antigravity**:

- **Switch (global hooks):** adds Monarch's hooks to the global `~/.gemini/config/hooks.json`, which Antigravity (App, IDE and CLI) applies to every workspace. Turning it off removes them.
- **Workspace hooks:** enter a workspace folder and select **Add** to add Monarch's hooks to `<workspace>/.agents/hooks.json` instead. Antigravity loads workspace hooks only for folders you trust. Monarch remembers the folders it configured (`connectors/antigravity/workspaces.json` in its data directory), shows their state, and offers **Repair** and **Remove** for each. The path is validated by the backend: it must be an absolute path to an existing folder.

Use either global or workspace hooks for a given workspace, not both: if Antigravity loads both, model and stop events from that workspace are recorded twice (tool events are de-duplicated). The card warns about this.

Health values are the same as for Claude Code. **Degraded** additionally covers Monarch's entry being turned off in Antigravity (`"enabled": false`, Customizations → Hooks) and a workspace file that cannot be read; **Needs attention** covers an unreadable global file and outdated hooks in any configured file.

### How `hooks.json` is changed

`hooks.json` maps hook names to configurations. Monarch adds exactly one entry, named `monarch`, after yours:

```json
{
  "your-hook": { "PreToolUse": [ … ] },
  "monarch": {
    "SessionStart":   [{ "type": "command", "command": "<cmd>", "timeout": 10 }],
    "PreInvocation":  [{ "type": "command", "command": "<cmd>", "timeout": 10 }],
    "PreToolUse":     [{ "matcher": "*", "hooks": [{ "type": "command", "command": "<cmd>", "timeout": 10 }] }],
    "PostToolUse":    [{ "matcher": "*", "hooks": [{ "type": "command", "command": "<cmd>", "timeout": 10 }] }],
    "PostInvocation": [{ "type": "command", "command": "<cmd>", "timeout": 10 }],
    "Stop":           [{ "type": "command", "command": "<cmd>", "timeout": 10 }]
  }
}
```

where `<cmd>` is, for example, `"C:\Program Files\Monarch\monarch-desktop.exe" --monarch-antigravity-hook --data-dir C:\Users\me\AppData\Roaming\com.monarch.desktop`.

- An entry is Monarch's when every one of its handlers runs `--monarch-antigravity-hook`. Only such entries are replaced or removed; your entries keep their content and order. An entry mixing your handlers with Monarch's is left alone.
- If you already have an unrelated entry called `monarch`, Monarch stops and shows an error instead of replacing it.
- A Monarch entry that was renamed, duplicated or points at an old executable is reported as needing repair; repairing replaces it with one current `monarch` entry. Repair also re-enables an entry turned off in Antigravity.
- Invalid JSON is never rewritten. Before a change the previous file is saved as `hooks.json.monarch-backup`; the new file is written to a temporary file and renamed over the original.
- When removing Monarch's entry leaves the file empty, the file is deleted, and so is a workspace `.agents` folder that becomes empty.

**Command quoting.** Unlike Claude Code, Antigravity's `command` is a single shell string. On Windows, Antigravity passes it to `cmd.exe` exactly as written (Antigravity release notes); the installed `agy.exe` launches commands as `cmd.exe /d /s /c "<command>"`. Monarch quotes a path only when it contains characters other than letters, digits and `\ / : . _ -`, and refuses paths containing `"`, `%` or `!`, which `cmd.exe` would reinterpret even inside quotes. This was verified by running the hook through `cmd.exe /d /s /c` from a folder named `Monarch Test (x86)` with a data directory containing a space. The older `cmd /c` form without `/s` would mis-parse a command in which both paths need quotes; Antigravity does not use that form. On macOS and Linux, paths are single-quoted for a POSIX shell.

### The hook process

Antigravity waits for hooks and reads a JSON response from stdout, so the hook process:

1. reads the payload, keeping only metadata — `lastUserInput`, `transcriptPath`, `artifactDirectoryPath`, command lines, file contents, search queries, MCP arguments and the text of `error` are skipped by the parser (for `error`, only whether it is non-empty is kept);
2. **writes a neutral response first**: `{"decision":"allow"}` for `PreToolUse`, `{}` for every other event (also for invalid input). `allow` hands the call to the next hook or Antigravity's default permission policy; it is not `auto_approve`, so anything that would prompt still prompts. For `Stop`, a missing decision is not `continue`, so the agent stops as it would without the hook;
3. maps the payload to an `AgentEvent` (table below) and redacts summaries;
4. posts it to the event service with short timeouts (300 ms connect, 4 s I/O) and re-sends up to 25 buffered events; if Monarch is unreachable, buffers the event.

It always exits with status 0 and writes nothing to stderr. According to Antigravity's release notes, a `PostToolUse` hook that fails, times out or prints invalid JSON is logged and does not change the tool's result. With Monarch running, a hook call adds a few milliseconds of delivery time to the process start. With Monarch stopped and its service file left behind, the connect timeout caps the extra wait at 300 ms.

### Event mapping

| Hook             | Event kind           | Tool | Summary (examples)                                                                                                      | Outcome               |
| ---------------- | -------------------- | ---- | ----------------------------------------------------------------------------------------------------------------------- | --------------------- |
| `SessionStart`   | `session_started`    |      | `Session started (gemini-3.6-flash-medium)`                                                                             |                       |
| `PreInvocation`  | `activity_started`   |      | `Calling gemini-3.6-flash-medium`                                                                                       |                       |
| `PostInvocation` | `activity_completed` |      | Model responded                                                                                                         | `success`             |
| `PreToolUse`     | `activity_started`   | yes  | `Reading main.rs`, `Editing login.ts`, the agent's `toolSummary`, `MCP: github/list_issues`                             |                       |
| `PostToolUse`    | `activity_completed` | yes  | same as above; `Failed: …` when `error` is set (its text is never read)                                                 | `success` / `failure` |
| `Stop`           | `task_completed`     |      | Finished responding; `Canceled` (`USER_CANCELED`)                                                                       |                       |
| `Stop`           | `agent_error`        |      | `Stopped by an error` (`ERROR` or a set `error`), `Stopped: model call limit reached`, `Stopped: token budget exceeded` |                       |

Notes:

- `sessionId` is the `conversationId` (Antigravity has no separate session id); payloads without one are dropped. `workspace` is the `workspacePaths` entry containing `cwd` (the innermost when roots are nested), else the first workspace path, else `cwd`. Projects are derived from it as for every agent.
- The model name is captured in the `SessionStart` and `PreInvocation` summaries. The normalized schema has no model field.
- Tool events use `ag-pre-<conversationId>-<toolCall.id>` / `ag-post-…` as `eventId`: `toolCall.id` matches between `PreToolUse` and `PostToolUse` but is only known to be unique within a conversation. A repeated hook is stored once. Other events get a random 128-bit id.
- **Not reported, because Antigravity exposes no hook for them:** permission prompts (Monarch never infers one from `PreToolUse`, and never emits `permission_required` for Antigravity) and the end of a conversation (`Stop` ends one turn; the conversation can continue, so no `session_ended` is emitted). No progress is derived from `stepIdx` or `invocationNum`.
- The payload is produced from protocol buffers: zero values may be omitted (`invocationNum: 0`, an empty `error`) and 64-bit integers may be strings; both are accepted. A leading UTF-8 byte order mark is skipped.

### Buffering and redaction

The same as for Claude Code, in `%APPDATA%\com.monarch.desktop\connectors\antigravity\` (`spool.jsonl`, `spool.lock`, `last-error.json`, plus `workspaces.json`). Buffered events are delivered by the next hook that reaches Monarch and by the desktop app at start, with their original ids and timestamps, so a reconnect neither duplicates events nor moves a session's state backwards.

### Requirements and limitations

- Requires an Antigravity version that supports `hooks.json` command hooks with the documented input (`conversationId`, `hookEventName`, `toolCall.id`, …). The global path, the hook schema and the Windows `cmd.exe` behaviour were checked against the Antigravity installation on the development machine (`agy.exe`, December 2026) and the official `data-agent-kit-plugin` hook configuration.
- The test fixtures are modeled on the documented payload and the field names found in the Antigravity binary; they were not captured from a live Antigravity session. A live check has been done with the Antigravity CLI only (see [Tests](#tests-1)); the App and IDE have not been checked yet.
- Hooks point at the Monarch executable's current path. If Monarch moves, Settings shows **Needs attention**; use **Repair**. Uninstalling Monarch removes the global and workspace hooks (see [ARCHITECTURE.md](ARCHITECTURE.md#installer)).
- Global and workspace hooks for the same workspace can duplicate non-tool events (see above).
- Antigravity's documentation does not state how a failing `PreToolUse` hook is treated. Monarch's hook always answers `allow` and exits 0, so this only matters if the executable cannot be started at all.

### Tests

- Unit tests in each module of `crates/monarch-antigravity` (payload parsing incl. protobuf JSON variants, mapping, neutral responses, `hooks.json` install/repair/remove and quoting, workspace registry, health) and `crates/monarch-hook-runtime`.
- `crates/monarch-antigravity/tests/hooks.rs`: 14 payload fixtures delivered to a real event engine over loopback HTTP: a full conversation with session state transitions, project attribution in a multi-root workspace, tool failures and stop errors, `PreToolUse`/`PostToolUse` correlation, de-duplication, concurrent conversations, and buffering while Monarch has not started, stops and restarts on another port. Private data planted in the fixtures is asserted to never reach Monarch.
- Manual end-to-end check: the built executable run through `cmd.exe /d /s /c` with the generated command line (paths with spaces and parentheses) and fixture payloads on stdin: correct responses, exit code 0, events buffered without private data.
- Manual live check (December 2026, Windows 11): the installed app with global hooks and one `agy.exe` 1.5.30 session in print mode that read a file. Session start, model calls, the file read and the stop were recorded in order, the session ended as completed, and the "Antigravity finished its task" notification and sound were delivered. Stop errors, canceled turns and workspace hooks were not part of this check.

## VS Code / GitHub Copilot

Extension: [`extensions/vscode`](../extensions/vscode), published as **Monarch Connector** (`monarch.monarch-vscode`). User guide: [`extensions/vscode/README.md`](../extensions/vscode/README.md).

### Installing

Build the package with `pnpm --filter monarch-vscode package` (creates `extensions/vscode/monarch-connector.vsix`) and install it with **Extensions → … → Install from VSIX** or `code --install-extension monarch-connector.vsix`. The extension activates after VS Code starts (`onStartupFinished`) and needs nothing from Monarch's settings: it reads the port and token from `event-service.json` in Monarch's data directory (`%APPDATA%\com.monarch.desktop` on Windows; `monarch.dataDirectory` or `MONARCH_DATA_DIR` override it). It is a UI extension (`extensionKind: ["ui"]`), so in remote windows it still runs on the computer where Monarch runs.

### What VS Code and Copilot expose

Only stable, documented APIs are used:

| Signal                         | API                                                                                                    |
| ------------------------------ | ------------------------------------------------------------------------------------------------------ |
| Extension activation, shutdown | `activate` / `deactivate`                                                                              |
| Workspace folders              | `workspace.workspaceFolders`, `workspace.onDidChangeWorkspaceFolders`                                  |
| Terminals                      | `window.onDidOpenTerminal`, `window.onDidCloseTerminal`                                                |
| Terminal commands              | `window.onDidStartTerminalShellExecution`, `window.onDidEndTerminalShellExecution` (shell integration) |
| Tasks                          | `tasks.onDidStartTask`, `tasks.onDidEndTaskProcess` (exit code), `tasks.onDidEndTask`                  |
| Saves                          | `workspace.onDidSaveTextDocument`                                                                      |
| Copilot agent status           | Language Model Tool API: `contributes.languageModelTools` + `lm.registerTool`                          |

**Copilot.** There is no stable extension API to observe Copilot chats or agent sessions: the chat API only lets an extension answer requests addressed to its own participant, and the language model API has no request events. Monarch therefore does not read Copilot conversations, storage or processes. Instead it contributes the tool `monarch_report_status` (`#monarchStatus`), available to the Copilot agent only when `monarch.copilot.statusTool` is on. The agent calls it when it starts, needs input, finishes or fails — if instructed to (see the extension README); VS Code asks the user to confirm each call unless they chose **Always Allow**. Copilot status is therefore model-reported and only as complete as the agent's tool use.

Copilot **agent hooks** (`~/.copilot/hooks`, `.github/hooks/*.json`) also exist, but they are in preview, and their input and exit-code reference lives in GitHub's documentation. A hook-based Copilot connector would be a separate desktop connector like Claude Code and Antigravity; it is not implemented. The Copilot harness also reads a repository's `.claude/settings.json` hooks; Monarch's Claude Code hooks live in the user settings file, so they are not triggered by Copilot.

### Event mapping

Every VS Code window is one session with a random id (`vscode-<uuid>`); Copilot status reports from that window use their own session (`vscode-copilot-<uuid>`). `workspace` is the workspace folder the activity belongs to (the task's folder, the saved file's folder, the terminal's working directory), else the first folder.

| Signal                               | Event kind                                | Tool        | Summary (examples)                                         | Outcome        |
| ------------------------------------ | ----------------------------------------- | ----------- | ---------------------------------------------------------- | -------------- |
| Extension activated / forwarding on  | `session_started`                         |             | `VS Code opened demo`                                      |                |
| No task or command running           | `task_completed`                          |             | `Idle: no tasks or commands running`                       |                |
| Window closing / forwarding off      | `session_ended`                           |             | `VS Code window closed`                                    |                |
| Folder added / removed               | `activity_noted`                          | `Workspace` | `Folder added: api`                                        |                |
| Terminal opened / closed             | `activity_noted`                          | `Terminal`  | `Terminal opened: pwsh`                                    |                |
| Command started / ended              | `activity_started` / `activity_completed` | `Terminal`  | `Running a command in pwsh`, `npm failed (exit 1) in pwsh` | from exit code |
| Task started / ended                 | `activity_started` / `activity_completed` | `Task`      | `Task started: npm: build`, `Task test failed (exit 1)`    | from exit code |
| Build / Test group task ended        | also `build_completed` / `test_completed` | `Task`      | `Build task npm: build succeeded`                          | from exit code |
| File saved                           | `activity_noted`                          | `Editor`    | `Saved main.rs` or `Saved a file`                          |                |
| `#monarchStatus` `started`           | `activity_started`                        | `Copilot`   | `Copilot started working`                                  |                |
| `#monarchStatus` `waiting_for_input` | `permission_required`                     | `Copilot`   | `Copilot is waiting for your input`                        |                |
| `#monarchStatus` `completed`         | `task_completed`                          | `Copilot`   | `Copilot finished the task`                                |                |
| `#monarchStatus` `failed`            | `agent_error`                             | `Copilot`   | `Copilot stopped with an error`                            |                |

Notes:

- **Session state.** Terminals, saves and folder changes are `activity_noted` and never change the state. A window is `running` while a task or terminal command runs; when none is left, the idle `task_completed` makes it `completed`, so an idle window does not turn `disconnected` and a window closed while idle ends `completed`. Closing while work runs ends it `interrupted`.
- **Exit codes.** `0` is `success`, anything else `failure`; when VS Code reports no exit code (a task without a process, a command whose shell integration could not tell), `outcome` is omitted.
- **Task terminals.** The task system opens or reuses a terminal right before a task starts, and the task's own command appears there as a shell execution that never reports an end. A terminal opened within 1.5 s before a task starts (or a terminal opened moments ago in which a command starts while a task runs) is treated as the task's: its open/close and commands are not reported, because the task events cover them. A user terminal opened in that window just before an unrelated task would be misclassified the same way.
- **Duplicates.** Each event gets a random id once and keeps it through retries and restarts, so the event service stores it once. A task end is reported once per execution. Saves of the same file within 10 s are reported once (auto-save).
- Terminal commands need shell integration; without it only terminal open/close is reported. Nothing about progress is derived.

### Privacy

Settings (all application-scoped, so a workspace cannot change them): `monarch.enabled`; `monarch.events.workspace|terminals|terminalCommands|tasks|fileSaves`; `monarch.privacy.includeFileNames` (default on), `monarch.privacy.includeCommandNames` (default **off**); `monarch.copilot.statusTool` and `monarch.copilot.includeSummaries` (both default **off**); `monarch.dataDirectory` (machine-scoped).

- Never sent: file contents, folder paths of saved files, command lines and arguments (with `includeCommandNames` only the program name, e.g. `npm`, and only if it is a plain name), terminal output, prompts, Copilot conversations. The Copilot tool's summary is model-written and dropped unless `includeSummaries` is on.
- Task names, terminal names, file names, program names and Copilot summaries go through the same redaction as the hook connectors (a TypeScript port of `monarch-hook-runtime/src/redact.rs`), using the sensitive environment variables of the extension host, and are limited to one line of 120 characters.
- The log (**Monarch Connector** output channel) records event kinds and delivery problems, never the token or summaries.

### Delivery and connector health

Events are sent one at a time, oldest first, to `http://127.0.0.1:<port>/v1/events` (500 ms connect, 7 s total). Accepted (202) and duplicate (200) answers remove the event; validation errors (400, 403, 413, 415, 422) drop it with a log line; everything else is retried with backoff (1, 2, 5, 10, 30 s) while events are pending, and the service file is read again after each failure in case Monarch restarted on another port. Nothing polls when the queue is empty: a file watcher on `event-service.json`, which Monarch rewrites at every start, triggers a health check (`GET /v1/health`) and delivery.

- At most 500 events wait in memory; when full, the oldest are dropped (counted in the tooltip).
- On shutdown the extension sends `session_ended` and tries to deliver for up to 1.5 s. Anything left is written to `pending-<id>.jsonl` in the extension's global storage and claimed (atomic rename) by the next VS Code window that starts. Events kept only in memory are lost if VS Code crashes.

The status bar item shows **Connected**, **Waiting for Monarch** (no service file: Monarch never started), **Disconnected** (service file present, Monarch not answering; events are kept) or **Needs attention** (unreadable service file or refused token), plus pending, delivered, rejected and dropped counts. Clicking it offers Reconnect, turning forwarding on or off, settings and the log. The desktop app does not yet show a VS Code connector card; its sessions appear like any other agent's.

### Requirements and limitations

- VS Code 1.100 or later. Verified with VS Code 1.148 on Windows.
- The extension and Monarch must run on the same computer (loopback only).
- Copilot activity is only visible when the agent calls `#monarchStatus`; Copilot chat without the tool, inline completions and other extensions' agents are not observed.
- Undelivered events survive a normal VS Code shutdown but not a crash.

### Tests

- Unit tests (`extensions/vscode/src/*.test.ts`, Vitest): redaction parity with the Rust runtime, mapping and contract validity (`packages/event-schema/contract.json`), transport against a loopback HTTP server (headers, timeouts, status classification), the delivery queue (ordering, backoff, reconnect, token errors, bounds, flush), the pending-event store (multi-window claims, corrupt lines, stale claims).
- `crates/monarch-engine/tests/vscode_extension.rs`: events generated by the extension's mapper (`extensions/vscode/fixtures/window-sessions.json`, kept in sync by `fixture.test.ts`) replayed through a real event engine: all accepted, re-sends de-duplicated, session states as described above (idle window `completed`, window closed mid-task `interrupted`), planted secret never stored.
- `pnpm --filter monarch-vscode test:host`: the built extension in a real VS Code extension host (isolated profile, `MONARCH_DATA_DIR` in a temporary directory) against a fake event service that starts only after VS Code: terminals, a shell-integration command, failing, build and secret-named tasks, a save, the Copilot tool and shutdown; checks buffering and reconnection, authentication and `Host`, every event kind, no duplicates or task-command double reports, redaction, the idle signal and the final `session_ended`. It needs a local VS Code installation and is not part of CI.
