/**
 * Maps VS Code signals to normalized `AgentEvent`s (docs/EVENT_SCHEMA.md).
 *
 * Pure: callers pass plain values taken from the VS Code API, so the mapping is unit-tested
 * without an editor. Every free-text part goes through {@link detail} (single line, redacted,
 * bounded). Summaries never contain file contents, full command lines or prompts.
 */

import { randomUUID } from "node:crypto";

import type { AgentEvent, EventKind, Outcome } from "./schema";

import { detail, fileName, MAX_SUMMARY_CHARS, Redactor, truncateChars } from "./text";

export const SCHEMA_VERSION = 2 satisfies AgentEvent["schemaVersion"];
export const AGENT = "vscode" satisfies AgentEvent["agent"];

/** Statuses the Copilot status tool accepts. */
export const COPILOT_STATUSES = ["started", "waiting_for_input", "completed", "failed"] as const;
export type CopilotStatus = (typeof COPILOT_STATUSES)[number];

/** The kind of a VS Code task, from its `TaskGroup`. */
export type TaskKind = "build" | "test" | "other";

export interface MapperOptions {
  /** Session for this VS Code window. */
  sessionId: string;
  /** Session for Copilot status reports made in this window. */
  copilotSessionId: string;
  redactor: Redactor;
  now?: () => number;
  newId?: () => string;
}

interface Extra {
  workspace?: string | undefined;
  toolName?: string | undefined;
  summary?: string | undefined;
  outcome?: Outcome | undefined;
}

/** `0` â†’ success, any other code â†’ failure, unknown â†’ no outcome (never guessed). */
export function outcomeFromExitCode(exitCode: number | undefined): Outcome | undefined {
  if (exitCode === undefined) return undefined;
  return exitCode === 0 ? "success" : "failure";
}

function resultText(exitCode: number | undefined): string {
  if (exitCode === undefined) return "finished";
  return exitCode === 0 ? "succeeded" : `failed (exit ${exitCode})`;
}

export class EventMapper {
  readonly sessionId: string;
  readonly copilotSessionId: string;
  private readonly redactor: Redactor;
  private readonly now: () => number;
  private readonly newId: () => string;

  constructor(options: MapperOptions) {
    this.sessionId = options.sessionId;
    this.copilotSessionId = options.copilotSessionId;
    this.redactor = options.redactor;
    this.now = options.now ?? Date.now;
    this.newId = options.newId ?? (() => `vsc-${randomUUID()}`);
  }

  /** Redacted, bounded label, or `fallback` when nothing remains. */
  label(text: string | undefined, fallback: string): string {
    return detail(text, this.redactor) ?? fallback;
  }

  windowOpened(workspace: string | undefined, workspaceName: string | undefined): AgentEvent {
    const name = detail(workspaceName, this.redactor);
    return this.event("session_started", {
      workspace,
      summary: name === undefined ? "VS Code window opened" : `VS Code opened ${name}`,
    });
  }

  windowClosed(workspace: string | undefined): AgentEvent {
    return this.event("session_ended", { workspace, summary: "VS Code window closed" });
  }

  /**
   * No task or terminal command is running in the window any more. `task_completed` is the
   * schema's idle state: it keeps an idle window from turning `disconnected`, and a window
   * closed while idle ends as `completed` rather than `interrupted`.
   */
  idle(workspace: string | undefined): AgentEvent {
    return this.event("task_completed", {
      workspace,
      summary: "Idle: no tasks or commands running",
    });
  }

  folderChanged(change: "added" | "removed", path: string, name: string): AgentEvent {
    return this.event("activity_noted", {
      workspace: path,
      toolName: "Workspace",
      summary: `Folder ${change}: ${this.label(name, "folder")}`,
    });
  }

  terminalChanged(
    change: "opened" | "closed",
    terminalName: string,
    workspace: string | undefined,
  ): AgentEvent {
    return this.event("activity_noted", {
      workspace,
      toolName: "Terminal",
      summary: `Terminal ${change}: ${this.label(terminalName, "terminal")}`,
    });
  }

  /**
   * A command run in a terminal with shell integration. `command` is the program name only
   * (see `commandName`), or `undefined` when command names are not collected.
   */
  commandStarted(
    terminalName: string,
    command: string | undefined,
    workspace: string | undefined,
  ): AgentEvent {
    const terminal = this.label(terminalName, "terminal");
    return this.event("activity_started", {
      workspace,
      toolName: "Terminal",
      summary:
        command === undefined
          ? `Running a command in ${terminal}`
          : `Running ${command} in ${terminal}`,
    });
  }

  commandEnded(
    terminalName: string,
    command: string | undefined,
    workspace: string | undefined,
    exitCode: number | undefined,
  ): AgentEvent {
    const terminal = this.label(terminalName, "terminal");
    return this.event("activity_completed", {
      workspace,
      toolName: "Terminal",
      summary: `${command ?? "Command"} ${resultText(exitCode)} in ${terminal}`,
      outcome: outcomeFromExitCode(exitCode),
    });
  }

  taskStarted(taskName: string, workspace: string | undefined): AgentEvent {
    return this.event("activity_started", {
      workspace,
      toolName: "Task",
      summary: `Task started: ${this.label(taskName, "task")}`,
    });
  }

  /**
   * A finished task: always an `activity_completed`, plus a `build_completed` or
   * `test_completed` for tasks in the Build or Test group.
   */
  taskEnded(
    taskName: string,
    kind: TaskKind,
    workspace: string | undefined,
    exitCode: number | undefined,
  ): AgentEvent[] {
    const name = this.label(taskName, "task");
    const outcome = outcomeFromExitCode(exitCode);
    const result = resultText(exitCode);
    const events = [
      this.event("activity_completed", {
        workspace,
        toolName: "Task",
        summary: `Task ${name} ${result}`,
        outcome,
      }),
    ];
    if (kind !== "other") {
      events.push(
        this.event(kind === "build" ? "build_completed" : "test_completed", {
          workspace,
          toolName: "Task",
          summary: `${kind === "build" ? "Build" : "Test"} task ${name} ${result}`,
          outcome,
        }),
      );
    }
    return events;
  }

  fileSaved(path: string, workspace: string | undefined, includeFileName: boolean): AgentEvent {
    const name = includeFileName ? detail(fileName(path), this.redactor) : undefined;
    return this.event("activity_noted", {
      workspace,
      toolName: "Editor",
      summary: name === undefined ? "Saved a file" : `Saved ${name}`,
    });
  }

  /**
   * A status the Copilot agent reported through Monarch's language model tool. `summary` is
   * text the model wrote; it is only used when the user allowed it.
   */
  copilotStatus(
    status: CopilotStatus,
    summary: string | undefined,
    workspace: string | undefined,
  ): AgentEvent {
    const text = detail(summary, this.redactor);
    const { kind, fallback } = COPILOT_STATUS_EVENTS[status];
    return this.event(
      kind,
      {
        workspace,
        toolName: "Copilot",
        summary: text === undefined ? fallback : `Copilot: ${text}`,
      },
      this.copilotSessionId,
    );
  }

  private event(kind: EventKind, extra: Extra, sessionId = this.sessionId): AgentEvent {
    const event: AgentEvent = {
      schemaVersion: SCHEMA_VERSION,
      eventId: this.newId(),
      agent: AGENT,
      sessionId,
      kind,
      occurredAtMs: this.now(),
    };
    if (isValidWorkspace(extra.workspace)) event.workspace = extra.workspace;
    if (extra.toolName !== undefined) event.toolName = extra.toolName;
    if (extra.summary !== undefined) {
      event.summary = truncateChars(extra.summary, MAX_SUMMARY_CHARS);
    }
    if (extra.outcome !== undefined) event.outcome = extra.outcome;
    return event;
  }
}

const COPILOT_STATUS_EVENTS: Record<CopilotStatus, { kind: EventKind; fallback: string }> = {
  started: { kind: "activity_started", fallback: "Copilot started working" },
  waiting_for_input: { kind: "permission_required", fallback: "Copilot is waiting for your input" },
  completed: { kind: "task_completed", fallback: "Copilot finished the task" },
  failed: { kind: "agent_error", fallback: "Copilot stopped with an error" },
};

/** The schema limits `workspace` to 1024 bytes without control characters; others are dropped. */
function isValidWorkspace(workspace: string | undefined): workspace is string {
  return (
    workspace !== undefined &&
    workspace.trim() !== "" &&
    Buffer.byteLength(workspace, "utf8") <= 1024 &&
    // eslint-disable-next-line no-control-regex
    !/[\u0000-\u001f\u007f]/.test(workspace)
  );
}

export function isCopilotStatus(value: unknown): value is CopilotStatus {
  return typeof value === "string" && (COPILOT_STATUSES as readonly string[]).includes(value);
}
