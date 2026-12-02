import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { COPILOT_STATUSES, EventMapper, outcomeFromExitCode } from "./mapping";
import type { AgentEvent } from "./schema";
import { REDACTED, Redactor } from "./text";

interface Contract {
  schemaVersion: number;
  agentKinds: string[];
  eventKinds: string[];
  outcomeKinds: string[];
  outcomes: string[];
  limits: Record<
    "maxIdLength" | "maxToolNameLength" | "maxSummaryLength" | "maxWorkspaceLength",
    number
  >;
}

/** The shared contract the Rust and TypeScript schemas are tested against. */
const contract = JSON.parse(
  readFileSync(resolve(__dirname, "../../../packages/event-schema/contract.json"), "utf8"),
) as Contract;

const ALLOWED_FIELDS = new Set([
  "schemaVersion",
  "eventId",
  "agent",
  "sessionId",
  "kind",
  "occurredAtMs",
  "workspace",
  "toolName",
  "summary",
  "outcome",
]);

/** The rules of AgentEvent::validate (docs/EVENT_SCHEMA.md), checked against contract.json. */
function expectValid(event: AgentEvent): void {
  const bytes = (s: string) => Buffer.byteLength(s, "utf8");
  // eslint-disable-next-line no-control-regex
  const control = /[\u0000-\u001f\u007f]/;
  for (const key of Object.keys(event)) expect(ALLOWED_FIELDS.has(key), key).toBe(true);
  expect(event.schemaVersion).toBe(contract.schemaVersion);
  expect(contract.agentKinds).toContain(event.agent);
  expect(contract.eventKinds).toContain(event.kind);
  for (const id of [event.eventId, event.sessionId]) {
    expect(id.trim()).not.toBe("");
    expect(bytes(id)).toBeLessThanOrEqual(contract.limits.maxIdLength);
    expect(control.test(id)).toBe(false);
  }
  expect(event.occurredAtMs).toBeGreaterThan(0);
  if (event.workspace !== undefined) {
    expect(bytes(event.workspace)).toBeLessThanOrEqual(contract.limits.maxWorkspaceLength);
  }
  if (event.toolName !== undefined) {
    expect(bytes(event.toolName)).toBeLessThanOrEqual(contract.limits.maxToolNameLength);
  }
  if (event.summary !== undefined) {
    expect(bytes(event.summary)).toBeLessThanOrEqual(contract.limits.maxSummaryLength);
    expect(control.test(event.summary)).toBe(false);
  }
  if (event.outcome !== undefined) {
    expect(contract.outcomes).toContain(event.outcome);
    expect(contract.outcomeKinds).toContain(event.kind);
  }
}

function mapper(): EventMapper {
  let id = 0;
  return new EventMapper({
    sessionId: "vscode-window",
    copilotSessionId: "vscode-copilot-window",
    redactor: new Redactor([["GITHUB_TOKEN", "super-secret-value"]]),
    now: () => 1_764_547_200_000,
    newId: () => `vsc-${++id}`,
  });
}

const WS = "C:\\projects\\demo";

describe("EventMapper", () => {
  it("maps the window lifecycle to a session", () => {
    const m = mapper();
    expect(m.windowOpened(WS, "demo")).toEqual({
      schemaVersion: 2,
      eventId: "vsc-1",
      agent: "vscode",
      sessionId: "vscode-window",
      kind: "session_started",
      occurredAtMs: 1_764_547_200_000,
      workspace: WS,
      summary: "VS Code opened demo",
    });
    expect(m.windowOpened(undefined, undefined)).toMatchObject({
      summary: "VS Code window opened",
    });
    expect(m.windowOpened(undefined, undefined)).not.toHaveProperty("workspace");
    expect(m.windowClosed(WS)).toMatchObject({ kind: "session_ended", workspace: WS });
  });

  it("maps tasks, adding build and test results for those groups", () => {
    const m = mapper();
    expect(m.taskStarted("npm: build", WS)).toMatchObject({
      kind: "activity_started",
      toolName: "Task",
      summary: "Task started: npm: build",
    });
    const [done, build] = m.taskEnded("npm: build", "build", WS, 0);
    expect(done).toMatchObject({ kind: "activity_completed", outcome: "success" });
    expect(build).toMatchObject({
      kind: "build_completed",
      outcome: "success",
      summary: "Build task npm: build succeeded",
    });
    const [, test] = m.taskEnded("cargo test", "test", WS, 101);
    expect(test).toMatchObject({
      kind: "test_completed",
      outcome: "failure",
      summary: "Test task cargo test failed (exit 101)",
    });
    const other = m.taskEnded("watch", "other", WS, undefined);
    expect(other).toHaveLength(1);
    expect(other[0]).not.toHaveProperty("outcome");
    expect(other[0]?.summary).toBe("Task watch finished");
  });

  it("notes observations without changing the session state, and signals idleness", () => {
    const m = mapper();
    expect(m.terminalChanged("opened", "pwsh", WS)).toMatchObject({
      kind: "activity_noted",
      toolName: "Terminal",
      summary: "Terminal opened: pwsh",
    });
    expect(m.folderChanged("added", WS, "demo")).toMatchObject({
      kind: "activity_noted",
      workspace: WS,
      summary: "Folder added: demo",
    });
    expect(m.fileSaved("/a/b.ts", WS, true).kind).toBe("activity_noted");
    expect(m.idle(WS)).toMatchObject({
      kind: "task_completed",
      summary: "Idle: no tasks or commands running",
    });
    expect(m.idle(WS)).not.toHaveProperty("toolName");
  });

  it("maps terminals and commands without command lines", () => {
    const m = mapper();
    expect(m.terminalChanged("opened", "pwsh", WS).summary).toBe("Terminal opened: pwsh");
    expect(m.commandStarted("pwsh", undefined, WS).summary).toBe("Running a command in pwsh");
    expect(m.commandStarted("pwsh", "npm", WS).summary).toBe("Running npm in pwsh");
    expect(m.commandEnded("pwsh", "npm", WS, 1)).toMatchObject({
      kind: "activity_completed",
      outcome: "failure",
      summary: "npm failed (exit 1) in pwsh",
    });
    expect(m.commandEnded("pwsh", undefined, WS, undefined).summary).toBe(
      "Command finished in pwsh",
    );
  });

  it("reports file names only when allowed, never folders", () => {
    const m = mapper();
    const path = "C:\\projects\\demo\\src\\secret-plans\\main.rs";
    expect(m.fileSaved(path, WS, true).summary).toBe("Saved main.rs");
    expect(m.fileSaved(path, WS, false).summary).toBe("Saved a file");
    expect(JSON.stringify(m.fileSaved(path, WS, true))).not.toContain("secret-plans");
  });

  it("maps Copilot statuses to their own session", () => {
    const m = mapper();
    const kinds = COPILOT_STATUSES.map((s) => m.copilotStatus(s, undefined, WS).kind);
    expect(kinds).toEqual([
      "activity_started",
      "permission_required",
      "task_completed",
      "agent_error",
    ]);
    const event = m.copilotStatus("completed", "Fixed login test", WS);
    expect(event).toMatchObject({
      sessionId: "vscode-copilot-window",
      toolName: "Copilot",
      summary: "Copilot: Fixed login test",
    });
    expect(m.copilotStatus("started", undefined, WS).summary).toBe("Copilot started working");
  });

  it("redacts secrets in every free-text part", () => {
    const m = mapper();
    const events = [
      m.taskStarted("deploy token=abc123secret", WS),
      m.terminalChanged("opened", "shell super-secret-value", WS),
      m.copilotStatus("started", "use ghp_AAAAAAAAAAAAAAAAAAAAAAAA\nnow", WS),
    ];
    for (const event of events) {
      expect(event.summary).toContain(REDACTED);
      expect(event.summary).not.toMatch(/abc123secret|super-secret-value|ghp_A/);
    }
  });

  it("drops invalid workspaces and bounds summaries", () => {
    const m = mapper();
    expect(m.taskStarted("x", "a".repeat(2000))).not.toHaveProperty("workspace");
    expect(m.taskStarted("x", "C:\\bad\npath")).not.toHaveProperty("workspace");
    const long = m.taskStarted("€".repeat(500), WS);
    expect([...(long.summary ?? "")].length).toBeLessThanOrEqual(160);
  });

  it("produces only events valid under the shared contract", () => {
    const m = mapper();
    const all: AgentEvent[] = [
      m.windowOpened(WS, "demo"),
      m.windowClosed(undefined),
      m.folderChanged("added", WS, "demo"),
      m.folderChanged("removed", WS, "demo"),
      m.terminalChanged("closed", "bash", WS),
      m.commandStarted("bash", "cargo", WS),
      m.commandEnded("bash", "cargo", WS, 0),
      m.taskStarted("t", WS),
      ...m.taskEnded("t", "build", WS, 0),
      ...m.taskEnded("t", "test", WS, 2),
      m.fileSaved("/a/b.ts", WS, true),
      m.idle(WS),
      ...COPILOT_STATUSES.map((s) => m.copilotStatus(s, "summary", WS)),
    ];
    all.forEach(expectValid);
    expect(new Set(all.map((e) => e.eventId)).size).toBe(all.length);
  });
});

describe("outcomeFromExitCode", () => {
  it("never guesses", () => {
    expect(outcomeFromExitCode(0)).toBe("success");
    expect(outcomeFromExitCode(3)).toBe("failure");
    expect(outcomeFromExitCode(-1)).toBe("failure");
    expect(outcomeFromExitCode(undefined)).toBeUndefined();
  });
});
