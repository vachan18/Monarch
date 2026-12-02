# Monarch Connector

Sends VS Code activity to the [Monarch](https://github.com/vachan18/Monarch) desktop app, which shows what your coding agents and editors are doing in one place.

## What it reports

Each VS Code window is one session in Monarch.

| Activity                               | Shown in Monarch as                                              |
| -------------------------------------- | ---------------------------------------------------------------- |
| Window opened / closed                 | Session started / ended                                          |
| Nothing running in the window          | Idle (the session reads _completed_)                             |
| Task started / finished                | Activity, with success or failure from the exit code             |
| Task in the Build or Test group ends   | Also a build or test result                                      |
| Terminal command started / finished \* | Activity, with success or failure from the exit code             |
| Terminal opened / closed               | Noted (does not change the session state)                        |
| File saved                             | Noted, with the file name only (at most once per 10 s per file)  |
| Workspace folder added / removed       | Noted                                                            |
| Copilot agent status (opt-in)          | A separate _Copilot_ session: working, waiting for you, finished |

\* Requires [terminal shell integration](https://code.visualstudio.com/docs/terminal/shell-integration) (on by default for common shells). Commands inside task terminals are reported once, as the task.

## Privacy

- **Never sent:** file contents, folder paths of saved files, full command lines or arguments, terminal output, prompts or Copilot conversations.
- Task and terminal names are redacted before they leave VS Code: values of sensitive environment variables, `token=…` pairs, bearer credentials, URL passwords and well-known API key formats become `[REDACTED]`.
- Events go only to Monarch on this computer (`127.0.0.1`), authenticated with the token in Monarch's `event-service.json`.
- Every kind of event can be turned off. Settings are user-level only, so a workspace cannot change them.

## Copilot

VS Code has no supported API for watching Copilot chats, so this extension does not read them. It offers the Copilot agent a tool instead:

1. Turn on **Monarch › Copilot: Status Tool** (`monarch.copilot.statusTool`).
2. Ask the agent to use it, for example by adding this to `.github/copilot-instructions.md`:

   > When you start working on a request, finish it, stop on an error, or need my input, report it with `#monarchStatus`.

VS Code asks before each call unless you choose **Always Allow**. By default only the status is sent; turn on `monarch.copilot.includeSummaries` to also send the agent's short summary (redacted, at most 120 characters).

## Connection status

The status bar item shows the connection: **Connected**, **Waiting for Monarch** (Monarch has not been started on this computer), **Disconnected** (Monarch is not running; events are kept and sent when it starts) or **Needs attention** (Monarch's service file is unreadable or the token was refused). Click it to reconnect, turn forwarding off or on, open the settings or show the log.

While Monarch is not running, up to 500 events wait in memory. Events still waiting when VS Code closes are saved and delivered by the next window. Each event is sent with a fixed id, so Monarch stores it once even if it is sent again.

## Settings

| Setting                               | Default | Description                                               |
| ------------------------------------- | ------- | --------------------------------------------------------- |
| `monarch.enabled`                     | `true`  | Forward activity to Monarch                               |
| `monarch.events.workspace`            | `true`  | Workspace folder changes                                  |
| `monarch.events.terminals`            | `true`  | Terminals opened and closed                               |
| `monarch.events.terminalCommands`     | `true`  | Terminal commands and their exit status                   |
| `monarch.events.tasks`                | `true`  | Tasks and their exit status                               |
| `monarch.events.fileSaves`            | `true`  | Saved files                                               |
| `monarch.privacy.includeFileNames`    | `true`  | `Saved main.rs` instead of `Saved a file`                 |
| `monarch.privacy.includeCommandNames` | `false` | `Running npm` instead of `Running a command` (never args) |
| `monarch.copilot.statusTool`          | `false` | Offer `#monarchStatus` to the Copilot agent               |
| `monarch.copilot.includeSummaries`    | `false` | Send the agent's summary with its status                  |
| `monarch.dataDirectory`               | empty   | Monarch's data directory, if not the default              |

## Requirements

- VS Code 1.100 or later, on the same computer as Monarch. In remote windows (SSH, WSL, containers) the extension runs on your local computer.
- The Monarch desktop app, started at least once.
