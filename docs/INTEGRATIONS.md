# Integrations

How Monarch receives activity from each coding agent. Every integration translates provider signals into the normalized [`AgentEvent`](EVENT_SCHEMA.md) and submits it to the local event service. Integrations are independent of each other.

| Agent                    | Status          | Mechanism                                   |
| ------------------------ | --------------- | ------------------------------------------- |
| Claude Code              | Implemented     | Official lifecycle hooks (command hooks)    |
| VS Code / GitHub Copilot | Planned (Ph. 4) | Documented VS Code Extension APIs only      |
| Google Antigravity       | Implemented     | Documented Antigravity hooks (`hooks.json`) |

Delivery, buffering, redaction and config-file editing are shared by the hook-based connectors through [`crates/monarch-hook-runtime`](../crates/monarch-hook-runtime). Everything provider-specific — payload schema, event mapping, hook configuration format — stays in each connector's own crate.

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
- Hooks point at the Monarch executable's current path. If Monarch is moved or reinstalled elsewhere, Settings shows **Needs attention**; use **Repair hooks**. Turn the integration off before uninstalling Monarch, otherwise Claude Code reports a failing hook.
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
- The test fixtures are modeled on the documented payload and the field names found in the Antigravity binary; they were not captured from a live Antigravity session. Monarch has not yet been run as a hook from inside Antigravity itself.
- Hooks point at the Monarch executable's current path. If Monarch moves, Settings shows **Needs attention**; use **Repair**. Turn the integration off (and remove workspace hooks) before uninstalling Monarch.
- Global and workspace hooks for the same workspace can duplicate non-tool events (see above).
- Antigravity's documentation does not state how a failing `PreToolUse` hook is treated. Monarch's hook always answers `allow` and exits 0, so this only matters if the executable cannot be started at all.

### Tests

- Unit tests in each module of `crates/monarch-antigravity` (payload parsing incl. protobuf JSON variants, mapping, neutral responses, `hooks.json` install/repair/remove and quoting, workspace registry, health) and `crates/monarch-hook-runtime`.
- `crates/monarch-antigravity/tests/hooks.rs`: 14 payload fixtures delivered to a real event engine over loopback HTTP: a full conversation with session state transitions, project attribution in a multi-root workspace, tool failures and stop errors, `PreToolUse`/`PostToolUse` correlation, de-duplication, concurrent conversations, and buffering while Monarch has not started, stops and restarts on another port. Private data planted in the fixtures is asserted to never reach Monarch.
- Manual end-to-end check: the built executable run through `cmd.exe /d /s /c` with the generated command line (paths with spaces and parentheses) and fixture payloads on stdin: correct responses, exit code 0, events buffered without private data.
