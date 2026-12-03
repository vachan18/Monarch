import { describe, expect, it } from "vitest";
import { startOfDay } from "../../lib/format";
import {
  ACTIVITY_DAYS,
  EMPTY_STATE,
  MAX_EVENTS,
  applyMessage,
  dailyActivity,
  sessionStatus,
  toSnapshot,
  type LiveState,
} from "./model";
import type { ServerMessage, WireEvent, WireProject, WireSession } from "./protocol";

const NOW = new Date(2026, 11, 3, 15, 0).getTime();
const MIN = 60_000;

function event(seq: number, overrides: Partial<WireEvent> = {}): WireEvent {
  return {
    seq,
    agent: "claude_code",
    eventId: `e${seq}`,
    sessionId: "s1",
    kind: "activity_started",
    occurredAtMs: NOW - 10 * MIN + seq,
    receivedAtMs: NOW - 10 * MIN + seq,
    ...overrides,
  };
}

function session(overrides: Partial<WireSession> = {}): WireSession {
  return {
    agent: "claude_code",
    sessionId: "s1",
    projectId: 1,
    workspace: "C:\\repo",
    state: "running",
    startedAtMs: NOW - 30 * MIN,
    lastEventAtMs: NOW - MIN,
    stateChangedAtMs: NOW - 5 * MIN,
    ...overrides,
  };
}

const project: WireProject = {
  id: 1,
  path: "C:\\repo",
  name: "repo",
  firstSeenAtMs: NOW - 60 * MIN,
  lastActivityAtMs: NOW - MIN,
};

function snapshot(
  reset: boolean,
  events: WireEvent[],
  sessions: WireSession[] = [session()],
): ServerMessage {
  return { type: "snapshot", reset, events, sessions, projects: [project] };
}

function apply(...messages: ServerMessage[]): LiveState {
  return messages.reduce(applyMessage, EMPTY_STATE);
}

describe("applyMessage", () => {
  it("replaces history on a reset snapshot and appends on a replay", () => {
    const first = apply(snapshot(true, [event(1), event(2)]));
    expect(first.lastSeq).toBe(2);

    const replay = applyMessage(first, snapshot(false, [event(2), event(3)]));
    expect(replay.events.map((e) => e.seq)).toEqual([1, 2, 3]);
    expect(replay.lastSeq).toBe(3);

    const reset = applyMessage(replay, snapshot(true, [event(10)]));
    expect(reset.events.map((e) => e.seq)).toEqual([10]);
    expect(reset.lastSeq).toBe(10);
  });

  it("keeps lastSeq when a replay has no new events", () => {
    const state = apply(snapshot(true, [event(5)]), snapshot(false, []));
    expect(state.lastSeq).toBe(5);
  });

  it("appends live events and ignores ones already received", () => {
    const base = apply(snapshot(true, [event(1)]));
    const next = applyMessage(base, {
      type: "event",
      event: event(2),
      session: session({ state: "waiting_for_input" }),
    });
    expect(next.events.map((e) => e.seq)).toEqual([1, 2]);
    expect(next.sessions.get("claude_code:s1")?.state).toBe("waiting_for_input");

    const repeat = applyMessage(next, {
      type: "event",
      event: event(2),
      session: session({ state: "completed" }),
    });
    expect(repeat.events).toBe(next.events);
    expect(repeat.sessions.get("claude_code:s1")?.state).toBe("completed");
  });

  it("updates a session without an event", () => {
    const state = apply(snapshot(true, [event(1)]), {
      type: "session_updated",
      session: session({ state: "disconnected" }),
    });
    expect(state.sessions.get("claude_code:s1")?.state).toBe("disconnected");
    expect(state.lastSeq).toBe(1);
  });

  it("keeps sessions of different agents with the same id apart", () => {
    const state = apply(
      snapshot(true, [], [session(), session({ agent: "antigravity", state: "failed" })]),
    );
    expect(state.sessions.size).toBe(2);
  });

  it("bounds the event history", () => {
    const events = Array.from({ length: MAX_EVENTS + 50 }, (_, i) => event(i + 1));
    const state = apply(snapshot(true, events));
    expect(state.events).toHaveLength(MAX_EVENTS);
    expect(state.events[0]?.seq).toBe(51);
    expect(state.lastSeq).toBe(MAX_EVENTS + 50);
  });
});

describe("sessionStatus", () => {
  it.each([
    [{ state: "running" }, "running"],
    [{ state: "waiting_for_input" }, "waiting"],
    [{ state: "detected" }, "idle"],
    [{ state: "starting" }, "idle"],
    [{ state: "completed" }, "idle"],
    [{ state: "completed", endedAtMs: NOW }, "completed"],
    [{ state: "failed" }, "failed"],
    [{ state: "interrupted", endedAtMs: NOW }, "interrupted"],
    [{ state: "disconnected" }, "disconnected"],
  ] as const)("maps %o to %s", (overrides, expected) => {
    expect(sessionStatus(session(overrides))).toBe(expected);
  });
});

describe("toSnapshot", () => {
  it("maps engine records to view models without inventing data", () => {
    const state = apply(
      snapshot(
        true,
        [
          event(1, { kind: "permission_required", summary: "Allow Bash: npm test?" }),
          event(2, { kind: "test_completed", outcome: "failure", toolName: "Bash" }),
          event(3, { kind: "task_completed", summary: "Done" }),
        ],
        [session({ sessionId: "7d1e2f3a-9b8c", state: "waiting_for_input" })],
      ),
    );
    const view = toSnapshot(state, NOW);

    expect(view.projects).toEqual([
      { id: "1", name: "repo", path: "C:\\repo", lastActivityMs: project.lastActivityAtMs },
    ]);
    const [s] = view.sessions;
    expect(s).toMatchObject({
      id: "claude_code:7d1e2f3a-9b8c",
      projectId: "1",
      title: "Session 7d1e2f3a",
      status: "waiting",
      attention: { sinceMs: NOW - 5 * MIN },
    });
    expect(s).not.toHaveProperty("promptCount");
    expect(s).not.toHaveProperty("filesChanged");
    expect(view.notifications).toEqual([]);

    expect(view.events.map((e) => [e.id, e.severity, e.summary])).toEqual([
      ["1", "warning", "Allow Bash: npm test?"],
      ["2", "error", "Tests finished"],
      ["3", "success", "Done"],
    ]);
    // Events of an unknown session have no project.
    expect(view.events[0]?.projectId).toBe("");
  });

  it("explains a waiting session with the latest permission request", () => {
    const state = apply(
      snapshot(
        true,
        [
          event(1, { kind: "permission_required", summary: "Allow Edit?" }),
          event(2, { kind: "permission_required", summary: "Allow Bash?" }),
        ],
        [session({ state: "waiting_for_input" })],
      ),
    );
    expect(toSnapshot(state, NOW).sessions[0]?.attention?.reason).toBe("Allow Bash?");

    const noSummary = apply(snapshot(true, [], [session({ state: "waiting_for_input" })]));
    expect(toSnapshot(noSummary, NOW).sessions[0]?.attention?.reason).toBe(
      "The agent is waiting for your input",
    );
  });

  it("derives agent connection states from sessions", () => {
    const state = apply(
      snapshot(
        true,
        [],
        [
          session({ agent: "claude_code", state: "running" }),
          session({ agent: "antigravity", state: "disconnected" }),
          session({ agent: "vscode", state: "completed", endedAtMs: NOW - MIN }),
        ],
      ),
    );
    const agents = toSnapshot(state, NOW).agents;
    expect(agents.map((a) => [a.agent, a.status])).toEqual([
      ["claude_code", "connected"],
      ["antigravity", "disconnected"],
      ["vscode", "idle"],
    ]);
    expect(toSnapshot(EMPTY_STATE, NOW).agents.every((a) => a.status === "not_seen")).toBe(true);
  });
});

describe("dailyActivity", () => {
  it("is empty without sessions", () => {
    expect(dailyActivity([], NOW)).toEqual([]);
  });

  it("splits session time at local midnight and counts sessions on their start day", () => {
    const today = startOfDay(NOW);
    const days = dailyActivity(
      [
        // 23:30 yesterday → 00:45 today.
        session({ startedAtMs: today - 30 * MIN, lastEventAtMs: today + 45 * MIN }),
        session({
          agent: "vscode",
          startedAtMs: today + 60 * MIN,
          lastEventAtMs: today + 70 * MIN,
          endedAtMs: today + 90 * MIN,
        }),
      ],
      NOW,
    );
    expect(days).toHaveLength(ACTIVITY_DAYS);
    const [yesterday, current] = days.slice(-2);
    expect(current?.dayMs).toBe(today);
    expect(yesterday?.minutes.claude_code).toBe(30);
    expect(yesterday?.sessions).toBe(1);
    expect(current?.minutes).toEqual({ claude_code: 45, antigravity: 0, vscode: 30 });
    expect(current?.sessions).toBe(1);
  });

  it("ignores sessions that ended before the window", () => {
    const old = NOW - 30 * 24 * 60 * MIN;
    const days = dailyActivity([session({ startedAtMs: old, lastEventAtMs: old + MIN })], NOW);
    expect(days.reduce((sum, d) => sum + d.sessions + d.minutes.claude_code, 0)).toBe(0);
  });
});
