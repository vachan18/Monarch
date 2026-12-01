import { describe, expect, it } from "vitest";
import { createMockSnapshot } from "../mocks/mockSnapshot";
import {
  activeSessions,
  filterEvents,
  filterNotifications,
  groupByDay,
  sessionsNeedingAttention,
  successRate,
  summarizeProjects,
  toolUsage,
} from "./selectors";
import type { Session } from "./types";

const NOW = new Date(2026, 11, 1, 15, 0).getTime();
const snapshot = createMockSnapshot(NOW);

describe("selectors", () => {
  it("lists sessions needing input first, then most recent", () => {
    const live = activeSessions(snapshot.sessions);
    expect(live[0]?.status).toBe("waiting");
    expect(live.every((s) => ["running", "waiting", "idle"].includes(s.status))).toBe(true);
    const rest = live.slice(1).map((s) => s.lastActivityMs);
    expect(rest).toEqual([...rest].sort((a, b) => b - a));
    expect(sessionsNeedingAttention(snapshot.sessions)).toHaveLength(1);
  });

  it("filters events by agent, kind, project and case-insensitive query", () => {
    const claudeTools = filterEvents(snapshot.events, {
      agent: "claude_code",
      kind: "activity_started",
      query: "",
    });
    expect(claudeTools.length).toBeGreaterThan(0);
    expect(
      claudeTools.every((e) => e.agent === "claude_code" && e.kind === "activity_started"),
    ).toBe(true);

    const byQuery = filterEvents(snapshot.events, { agent: "all", kind: "all", query: "CLIPPY" });
    expect(byQuery.length).toBeGreaterThan(0);
    expect(
      byQuery.every((e) => /clippy/i.test(e.summary) || /clippy/i.test(e.toolName ?? "")),
    ).toBe(true);

    const byProject = filterEvents(snapshot.events, {
      agent: "all",
      kind: "all",
      query: "",
      projectId: "p-docs",
    });
    expect(byProject.every((e) => e.projectId === "p-docs")).toBe(true);
  });

  it("groups events newest-first by local day", () => {
    const groups = groupByDay(snapshot.events);
    expect(groups.length).toBeGreaterThan(1);
    const days = groups.map((g) => g.dayMs);
    expect(days).toEqual([...days].sort((a, b) => b - a));
    expect(groups.reduce((n, g) => n + g.events.length, 0)).toBe(snapshot.events.length);
  });

  it("ranks tool usage and breaks ties by name", () => {
    const usage = toolUsage(snapshot.events);
    expect(usage[0]?.tool).toBe("Edit");
    const counts = usage.map((u) => u.count);
    expect(counts).toEqual([...counts].sort((a, b) => b - a));
    expect(toolUsage([])).toEqual([]);
  });

  it("computes completion rate only from finished sessions", () => {
    const s = (status: Session["status"]) => ({ ...snapshot.sessions[0]!, status });
    expect(successRate([s("running")])).toBeNull();
    expect(successRate([s("completed"), s("completed"), s("failed"), s("running")])).toBeCloseTo(
      2 / 3,
    );
  });

  it("summarizes projects with agents and attention", () => {
    const payments = summarizeProjects(snapshot).find((p) => p.project.id === "p-payments");
    expect(payments).toMatchObject({ needsAttention: true, agents: ["claude_code", "vscode"] });
  });

  it("filters notifications by view, newest first", () => {
    expect(filterNotifications(snapshot.notifications, "unread").every((n) => !n.read)).toBe(true);
    expect(filterNotifications(snapshot.notifications, "attention").map((n) => n.kind)).toEqual([
      "attention",
    ]);
    const all = filterNotifications(snapshot.notifications, "all").map((n) => n.createdAtMs);
    expect(all).toEqual([...all].sort((a, b) => b - a));
  });
});
