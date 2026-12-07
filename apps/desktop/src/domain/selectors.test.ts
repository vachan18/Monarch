import { describe, expect, it } from "vitest";
import { createMockSnapshot } from "../mocks/mockSnapshot";
import { eventCategory } from "./events";
import {
  activeSessions,
  agentSummaries,
  filterEvents,
  filterNotifications,
  groupNotificationsByDay,
  notificationCounts,
  filterSessions,
  groupByDay,
  importantNotifications,
  projectNamer,
  sessionsNeedingAttention,
  sortSessions,
  successRate,
  summarizeProjects,
  todayStats,
  toolUsage,
} from "./selectors";
import type { ActivityEvent, AppNotification, Session } from "./types";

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

  it("counts notification categories and groups them by day", () => {
    const base = { title: "t", body: "b", read: false } as const;
    const day = new Date(2026, 11, 7, 12).getTime();
    const list = [
      { ...base, id: "1", kind: "attention", priority: "critical", createdAtMs: day },
      { ...base, id: "2", kind: "failed", priority: "high", createdAtMs: day - 1000, read: true },
      { ...base, id: "3", kind: "completed", priority: "normal", createdAtMs: day - 86_400_000 },
      { ...base, id: "4", kind: "info", createdAtMs: day - 2 * 86_400_000 },
    ] satisfies Parameters<typeof notificationCounts>[0];
    expect(notificationCounts(list)).toEqual({
      all: 4,
      unread: 3,
      attention: 1,
      completed: 1,
      failed: 1,
      important: 2,
      info: 1,
    });
    expect(filterNotifications(list, "important").map((n) => n.id)).toEqual(["1", "2"]);
    expect(groupNotificationsByDay(list).map((g) => g.items.map((n) => n.id))).toEqual([
      ["1", "2"],
      ["3"],
      ["4"],
    ]);
  });
});

describe("dashboard selectors", () => {
  const names = projectNamer(snapshot.projects);

  it("names projects, including sessions without a project", () => {
    expect(names("p-payments")).toBe("payments-api");
    expect(names("")).toBe("No project");
    expect(names("missing")).toBe("Unknown project");
  });

  it("summarizes each agent from its own sessions and events", () => {
    const summaries = agentSummaries(snapshot, 2);
    expect(summaries.map((s) => s.connection.agent)).toEqual(snapshot.agents.map((a) => a.agent));
    for (const summary of summaries) {
      const own = snapshot.sessions.filter((s) => s.agent === summary.connection.agent);
      expect(summary.total).toBe(own.length);
      expect(summary.active).toBe(activeSessions(own).length);
      expect(summary.recentEvents.length).toBeLessThanOrEqual(2);
      expect(summary.recentEvents.every((e) => e.agent === summary.connection.agent)).toBe(true);
    }
    const claude = summaries.find((s) => s.connection.agent === "claude_code");
    // The waiting session describes the agent before any running one.
    expect(claude?.focus?.status).toBe("waiting");
    expect(claude?.waiting).toBe(1);
  });

  it("counts only events reported since local midnight", () => {
    const at = (ms: number, kind: ActivityEvent["kind"], toolName?: string): ActivityEvent => ({
      id: String(ms),
      sessionId: "s",
      agent: "claude_code",
      projectId: "p",
      kind,
      occurredAtMs: ms,
      toolName,
      summary: "",
      severity: "info",
    });
    const midnight = new Date(2026, 11, 1).getTime();
    const stats = todayStats(
      [
        at(midnight - 1, "task_completed"),
        at(midnight + 1, "task_completed"),
        at(midnight + 2, "activity_started", "Bash"),
        at(midnight + 3, "activity_started"),
      ],
      NOW,
    );
    expect(stats).toEqual({ events: 3, toolCalls: 1, tasksCompleted: 1 });
  });

  it("filters sessions by scope, agent, project and query", () => {
    const all = { agent: "all", scope: "all", query: "" } as const;
    expect(filterSessions(snapshot.sessions, all, names)).toHaveLength(snapshot.sessions.length);
    const ended = filterSessions(snapshot.sessions, { ...all, scope: "ended" }, names);
    expect(ended.length).toBeGreaterThan(0);
    expect(
      ended.every((s) => ["completed", "failed", "interrupted", "disconnected"].includes(s.status)),
    ).toBe(true);
    expect(
      filterSessions(snapshot.sessions, { ...all, scope: "attention" }, names).map((s) => s.status),
    ).toEqual(["waiting"]);
    const byProjectName = filterSessions(snapshot.sessions, { ...all, query: "PAYMENTS" }, names);
    expect(byProjectName.length).toBeGreaterThan(0);
    expect(byProjectName.every((s) => s.projectId === "p-payments")).toBe(true);
    const vscode = filterSessions(snapshot.sessions, { ...all, agent: "vscode" }, names);
    expect(vscode.every((s) => s.agent === "vscode")).toBe(true);
    const docs = filterSessions(snapshot.sessions, { ...all, projectId: "p-docs" }, names);
    expect(docs.every((s) => s.projectId === "p-docs")).toBe(true);
  });

  it("sorts sessions by last activity, start time or duration", () => {
    const base = {
      agent: "claude_code" as const,
      projectId: "p",
      title: "",
      status: "completed" as const,
    };
    const sessions: Session[] = [
      { ...base, id: "a", startedAtMs: 0, endedAtMs: 50, lastActivityMs: 50 },
      { ...base, id: "b", startedAtMs: 40, endedAtMs: 60, lastActivityMs: 60 },
      { ...base, id: "c", startedAtMs: 10, endedAtMs: 100, lastActivityMs: 30 },
    ];
    const ids = (list: Session[]) => list.map((s) => s.id);
    expect(ids(sortSessions(sessions, "recent", 0))).toEqual(["b", "a", "c"]);
    expect(ids(sortSessions(sessions, "started", 0))).toEqual(["b", "c", "a"]);
    expect(ids(sortSessions(sessions, "duration", 0))).toEqual(["c", "a", "b"]);
  });

  it("keeps recent activity and history per project", () => {
    const payments = summarizeProjects(snapshot, 2).find((p) => p.project.id === "p-payments");
    expect(payments?.recentEvents.length).toBeLessThanOrEqual(2);
    expect(payments?.recentEvents.every((e) => e.projectId === "p-payments")).toBe(true);
    const sessions = snapshot.sessions.filter((s) => s.projectId === "p-payments");
    expect(payments?.firstSeenMs).toBe(Math.min(...sessions.map((s) => s.startedAtMs)));
  });

  it("filters events by display category", () => {
    const tools = filterEvents(snapshot.events, {
      agent: "all",
      kind: "all",
      category: "tool",
      query: "",
    });
    expect(tools.length).toBeGreaterThan(0);
    expect(tools.every((e) => eventCategory(e) === "tool")).toBe(true);
  });

  it("surfaces only unread attention, failure or high-priority notifications", () => {
    const n = (id: string, extra: Partial<AppNotification>): AppNotification => ({
      id,
      kind: "info",
      title: id,
      body: "",
      createdAtMs: Number(id),
      read: false,
      ...extra,
    });
    const list = [
      n("1", { kind: "attention" }),
      n("2", { kind: "failed", read: true }),
      n("3", { kind: "completed" }),
      n("4", { kind: "completed", priority: "high" }),
      n("5", { kind: "failed" }),
    ];
    expect(importantNotifications(list).map((x) => x.id)).toEqual(["5", "4", "1"]);
    expect(importantNotifications(list, 1)).toHaveLength(1);
  });
});
