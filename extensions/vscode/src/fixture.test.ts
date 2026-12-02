/**
 * Generates `fixtures/window-sessions.json`: events exactly as the extension maps them, for a
 * typical VS Code window, a window closed while a task runs, and a Copilot status session.
 * The Rust test `crates/monarch-engine/tests/vscode_extension.rs` replays the file through the
 * real event engine, so a mapping the backend would reject or misread fails CI on both sides.
 *
 * Regenerate after a deliberate mapping change with `UPDATE_FIXTURES=1 pnpm test`.
 */

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { EventMapper } from "./mapping";
import type { AgentEvent } from "./schema";
import { Redactor } from "./text";

const FIXTURE = resolve(__dirname, "../fixtures/window-sessions.json");
const WS = "C:\\work\\demo";
/** Planted in a task name and an environment variable; must never reach Monarch. */
const PLANTED_SECRET = "planted-secret-value-123";

function buildSessions(): AgentEvent[] {
  let id = 0;
  let at = 1_764_547_200_000;
  const mapper = (sessionId: string) =>
    new EventMapper({
      sessionId,
      copilotSessionId: "vscode-copilot-window-a",
      redactor: new Redactor([["DEPLOY_TOKEN", PLANTED_SECRET]]),
      now: () => (at += 1000),
      newId: () => `vsc-fixture-${String(++id).padStart(2, "0")}`,
    });
  const a = mapper("vscode-window-a");
  const b = mapper("vscode-window-b");
  return [
    // Window A: open, a failing command, a build task, a save, then closed while idle.
    a.windowOpened(WS, "demo"),
    a.idle(WS),
    a.terminalChanged("opened", "pwsh", WS),
    a.commandStarted("pwsh", "npm", WS),
    a.commandEnded("pwsh", "npm", WS, 1),
    a.idle(WS),
    a.taskStarted("npm: build", WS),
    ...a.taskEnded("npm: build", "build", WS, 0),
    a.idle(WS),
    a.fileSaved(`${WS}\\src\\main.rs`, WS, true),
    a.taskStarted(`deploy --token ${PLANTED_SECRET}`, WS),
    ...a.taskEnded(`deploy --token ${PLANTED_SECRET}`, "other", WS, 0),
    a.idle(WS),
    a.terminalChanged("closed", "pwsh", WS),
    // Copilot reports through the status tool, in its own session.
    a.copilotStatus("started", "Fixing the login test", WS),
    a.copilotStatus("waiting_for_input", undefined, WS),
    a.copilotStatus("completed", undefined, WS),
    a.windowClosed(WS),
    // Window B: closed while a test task is still running.
    b.windowOpened(WS, "demo"),
    b.idle(WS),
    b.taskStarted("cargo test", WS),
    b.windowClosed(WS),
  ];
}

describe("cross-language fixture", () => {
  it("matches what the mapper produces", () => {
    const events = buildSessions();
    const text = `${JSON.stringify(events, null, 2)}\n`;
    if (process.env.UPDATE_FIXTURES === "1") writeFileSync(FIXTURE, text);
    expect(existsSync(FIXTURE), "run with UPDATE_FIXTURES=1 to create it").toBe(true);
    expect(JSON.parse(readFileSync(FIXTURE, "utf8"))).toEqual(events);
    expect(text).not.toContain(PLANTED_SECRET);
  });
});
