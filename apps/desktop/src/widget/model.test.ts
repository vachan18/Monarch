import { AGENT_KINDS } from "@monarch/event-schema";
import { describe, expect, it } from "vitest";
import type { DataState } from "../data/DataProvider";
import type { ActivityEvent, Snapshot } from "../domain/types";
import { createEmptySnapshot, createMockSnapshot } from "../mocks/mockSnapshot";
import { ALERT_WINDOW_MS, deriveWidgetModel } from "./model";

const NOW = new Date(2026, 11, 1, 15, 0).getTime();
const MIN = 60_000;
const ready = (
  snapshot = createMockSnapshot(NOW),
  link: "online" | "offline" = "online",
): DataState => ({
  status: "ready",
  snapshot,
  link,
});

function calm(): Snapshot {
  const snapshot = createMockSnapshot(NOW);
  snapshot.sessions = snapshot.sessions.filter((s) => s.status !== "waiting");
  return snapshot;
}

function failure(agoMs: number, base: ActivityEvent): ActivityEvent {
  return {
    ...base,
    id: "failure",
    kind: "agent_error",
    severity: "error",
    summary: "Build exploded",
    occurredAtMs: NOW - agoMs,
  };
}

describe("deriveWidgetModel", () => {
  it("prioritises attention and keeps the waiting session out of the list", () => {
    const model = deriveWidgetModel(ready(), NOW);
    expect(model.mode).toBe("attention");
    expect(model.detail).toBe("Claude Code · payments-api");
    expect(model.attention?.session.status).toBe("waiting");
    expect(model.waiting[0]).toBe(model.attention);
    expect(model.sessions.some((s) => s.session.status === "waiting")).toBe(false);
  });

  it("puts the longest-waiting request first and counts every waiting agent", () => {
    const snapshot = createMockSnapshot(NOW);
    const [waiting] = snapshot.sessions.filter((s) => s.status === "waiting");
    const running = snapshot.sessions.find((s) => s.status === "running");
    if (!waiting || !running) throw new Error("mock data changed");
    running.status = "waiting";
    running.attention = { reason: "Allow npm install?", sinceMs: NOW - 30 * MIN };
    waiting.attention = { reason: "Allow go test?", sinceMs: NOW - 1 * MIN };

    const model = deriveWidgetModel(ready(snapshot), NOW);
    expect(model.headline).toBe("2 agents need input");
    expect(model.attention?.session.id).toBe(running.id);
    expect(model.waiting.map((w) => w.session.id)).toEqual([running.id, waiting.id]);
  });

  it("reports every agent, in a fixed order, with its live state", () => {
    const model = deriveWidgetModel(ready(), NOW);
    expect(model.agents.map((a) => a.agent)).toEqual([...AGENT_KINDS]);
    const claude = model.agents.find((a) => a.agent === "claude_code");
    expect(claude).toMatchObject({ tone: "attention", status: "Waiting" });
  });

  it("marks agents without sessions or events as off", () => {
    const model = deriveWidgetModel(ready(createEmptySnapshot()), NOW);
    expect(model.agents).toHaveLength(AGENT_KINDS.length);
    for (const agent of model.agents) {
      expect(agent.tone).toBe("off");
      expect(agent.running + agent.waiting + agent.idle).toBe(0);
    }
  });

  it("reports working agents when nobody is waiting", () => {
    const model = deriveWidgetModel(ready(calm()), NOW);
    expect(model.mode).toBe("active");
    expect(model.headline).toBe("2 agents working");
    expect(model.waiting).toEqual([]);
  });

  it("exposes the newest event as the latest activity", () => {
    const snapshot = calm();
    const newest = Math.max(...snapshot.events.map((e) => e.occurredAtMs));
    expect(deriveWidgetModel(ready(snapshot), NOW).latest?.event.occurredAtMs).toBe(newest);
  });

  it("flags only recent failures", () => {
    const snapshot = calm();
    const [base] = snapshot.events;
    if (!base) throw new Error("mock data changed");
    const others = snapshot.events.filter((e) => e.severity !== "error");

    snapshot.events = [...others, failure(2 * MIN, base)];
    expect(deriveWidgetModel(ready(snapshot), NOW).alert?.event.summary).toBe("Build exploded");

    snapshot.events = [...others, failure(ALERT_WINDOW_MS + MIN, base)];
    expect(deriveWidgetModel(ready(snapshot), NOW).alert).toBeUndefined();
  });

  it("is idle with no live sessions", () => {
    expect(deriveWidgetModel(ready(createEmptySnapshot()), NOW)).toMatchObject({
      mode: "idle",
      detail: "No active sessions",
    });
  });

  it("shows offline before attention, and loading/error states", () => {
    expect(deriveWidgetModel(ready(undefined, "offline"), NOW).mode).toBe("offline");
    expect(deriveWidgetModel({ status: "loading" }, NOW)).toMatchObject({
      mode: "loading",
      agents: [],
    });
    expect(deriveWidgetModel({ status: "error", message: "boom" }, NOW)).toMatchObject({
      mode: "error",
      detail: "boom",
    });
  });
});
