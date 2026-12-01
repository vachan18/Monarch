import { AGENT_KINDS } from "@devpulse/event-schema";
import { startOfDay } from "../lib/format";
import { isActive } from "./agents";
import type {
  ActivityEvent,
  AppNotification,
  AgentKind,
  DailyActivity,
  EventKind,
  Project,
  Session,
  Snapshot,
} from "./types";

/** Live sessions, those needing attention first, then most recently active. */
export function activeSessions(sessions: readonly Session[]): Session[] {
  return sessions
    .filter((session) => isActive(session.status))
    .sort((a, b) => {
      const waiting = Number(b.status === "waiting") - Number(a.status === "waiting");
      return waiting || b.lastActivityMs - a.lastActivityMs;
    });
}

export function sessionsNeedingAttention(sessions: readonly Session[]): Session[] {
  return activeSessions(sessions).filter((session) => session.status === "waiting");
}

export interface EventFilter {
  agent: AgentKind | "all";
  kind: EventKind | "all";
  query: string;
  projectId?: string;
  sessionId?: string;
}

export function filterEvents(
  events: readonly ActivityEvent[],
  filter: EventFilter,
): ActivityEvent[] {
  const query = filter.query.trim().toLowerCase();
  return events.filter(
    (event) =>
      (filter.agent === "all" || event.agent === filter.agent) &&
      (filter.kind === "all" || event.kind === filter.kind) &&
      (!filter.projectId || event.projectId === filter.projectId) &&
      (!filter.sessionId || event.sessionId === filter.sessionId) &&
      (!query ||
        event.summary.toLowerCase().includes(query) ||
        (event.toolName?.toLowerCase().includes(query) ?? false)),
  );
}

/** Groups events (newest first) by local day, preserving order inside each group. */
export function groupByDay(
  events: readonly ActivityEvent[],
): { dayMs: number; events: ActivityEvent[] }[] {
  const sorted = [...events].sort((a, b) => b.occurredAtMs - a.occurredAtMs);
  const groups: { dayMs: number; events: ActivityEvent[] }[] = [];
  for (const event of sorted) {
    const dayMs = startOfDay(event.occurredAtMs);
    const last = groups[groups.length - 1];
    if (last && last.dayMs === dayMs) last.events.push(event);
    else groups.push({ dayMs, events: [event] });
  }
  return groups;
}

export interface ToolUsage {
  tool: string;
  count: number;
}

/** Most used tools from `activity_started` events, highest first. Ties sort by name. */
export function toolUsage(events: readonly ActivityEvent[], limit = 6): ToolUsage[] {
  const counts = new Map<string, number>();
  for (const event of events) {
    if (event.kind === "activity_started" && event.toolName) {
      counts.set(event.toolName, (counts.get(event.toolName) ?? 0) + 1);
    }
  }
  return [...counts]
    .map(([tool, count]) => ({ tool, count }))
    .sort((a, b) => b.count - a.count || a.tool.localeCompare(b.tool))
    .slice(0, limit);
}

export function totalMinutes(day: DailyActivity): number {
  return AGENT_KINDS.reduce((sum, agent) => sum + day.minutes[agent], 0);
}

export function minutesByAgent(days: readonly DailyActivity[]): Record<AgentKind, number> {
  const totals = { claude_code: 0, antigravity: 0, vscode: 0 } satisfies Record<AgentKind, number>;
  for (const day of days) for (const agent of AGENT_KINDS) totals[agent] += day.minutes[agent];
  return totals;
}

/** Completed / (completed + failed) for finished sessions; null when none finished. */
export function successRate(sessions: readonly Session[]): number | null {
  let completed = 0;
  let failed = 0;
  for (const session of sessions) {
    if (session.status === "completed") completed += 1;
    else if (session.status === "failed") failed += 1;
  }
  const finished = completed + failed;
  return finished === 0 ? null : completed / finished;
}

export interface ProjectSummary {
  project: Project;
  agents: AgentKind[];
  activeSessions: number;
  totalSessions: number;
  eventCount: number;
  needsAttention: boolean;
}

export function summarizeProjects(snapshot: Snapshot): ProjectSummary[] {
  return snapshot.projects
    .map((project) => {
      const sessions = snapshot.sessions.filter((session) => session.projectId === project.id);
      const agents = AGENT_KINDS.filter((agent) => sessions.some((s) => s.agent === agent));
      return {
        project,
        agents,
        activeSessions: sessions.filter((s) => isActive(s.status)).length,
        totalSessions: sessions.length,
        eventCount: snapshot.events.filter((event) => event.projectId === project.id).length,
        needsAttention: sessions.some((s) => s.status === "waiting"),
      };
    })
    .sort((a, b) => b.project.lastActivityMs - a.project.lastActivityMs);
}

export function unreadCount(snapshot: Snapshot): number {
  return snapshot.notifications.filter((n) => !n.read).length;
}

export type NotificationView = "all" | "unread" | "attention";

export function filterNotifications(
  list: readonly AppNotification[],
  view: NotificationView,
): AppNotification[] {
  return list
    .filter((n) => view === "all" || (view === "unread" ? !n.read : n.kind === "attention"))
    .sort((a, b) => b.createdAtMs - a.createdAtMs);
}
