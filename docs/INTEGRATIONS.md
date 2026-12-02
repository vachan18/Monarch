# Integrations

How Monarch receives activity from each coding agent. Every integration translates provider signals into the normalized [`AgentEvent`](EVENT_SCHEMA.md) and submits it to the local event service. Integrations are independent of each other.

| Agent                    | Status          | Mechanism                                |
| ------------------------ | --------------- | ---------------------------------------- |
| Claude Code              | Implemented     | Official lifecycle hooks (command hooks) |
| VS Code / GitHub Copilot | Planned (Ph. 4) | Documented VS Code Extension APIs only   |
| Google Antigravity       | Planned (Ph. 5) | Documented Antigravity hooks             |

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

- Unit tests in each module of `crates/monarch-claude-code` (mapping, redaction, payload parsing, spool, transport, installer, health).
- `crates/monarch-claude-code/tests/hooks.rs`: representative payloads in `tests/fixtures` (modeled on the hooks reference) mapped and delivered to a real event engine over loopback HTTP — session state transitions, session correlation, de-duplication, buffering while Monarch is stopped or not started, and recovery.
