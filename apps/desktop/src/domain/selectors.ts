import { AGENT_KINDS } from "@monarch/event-schema";
import { startOfDay } from "../lib/format";
import { isActive } from "./agents";
import { eventCategory, newestFirst, type EventCategory } from "./events";
import type {
  ActivityEvent,
  AgentConnection,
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
  /** Display category (see `domain/events.ts`); combined with `kind` when both are set. */
  category?: EventCategory | "all";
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
      (!filter.category || filter.category === "all" || eventCategory(event) === filter.category) &&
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
  /** Events still held in the bounded recent history, not an all-time count. */
  eventCount: number;
  needsAttention: boolean;
  /** Earliest start among the project's known sessions. */
  firstSeenMs?: number;
  recentEvents: ActivityEvent[];
  recentSessions: Session[];
}

function groupBy<T>(items: readonly T[], key: (item: T) => string): Map<string, T[]> {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const k = key(item);
    const list = groups.get(k);
    if (list) list.push(item);
    else groups.set(k, [item]);
  }
  return groups;
}

export function summarizeProjects(snapshot: Snapshot, recentLimit = 3): ProjectSummary[] {
  const sessionsByProject = groupBy(snapshot.sessions, (s) => s.projectId);
  const eventsByProject = groupBy(snapshot.events, (e) => e.projectId);
  return snapshot.projects
    .map((project) => {
      const sessions = sessionsByProject.get(project.id) ?? [];
      const events = eventsByProject.get(project.id) ?? [];
      const agents = AGENT_KINDS.filter((agent) => sessions.some((s) => s.agent === agent));
      return {
        project,
        agents,
        activeSessions: sessions.filter((s) => isActive(s.status)).length,
        totalSessions: sessions.length,
        eventCount: events.length,
        needsAttention: sessions.some((s) => s.status === "waiting"),
        firstSeenMs: sessions.length ? Math.min(...sessions.map((s) => s.startedAtMs)) : undefined,
        recentEvents: newestFirst(events).slice(0, recentLimit),
        recentSessions: [...sessions]
          .sort((a, b) => b.lastActivityMs - a.lastActivityMs)
          .slice(0, recentLimit),
      };
    })
    .sort((a, b) => b.project.lastActivityMs - a.project.lastActivityMs);
}

export function unreadCount(snapshot: Snapshot): number {
  return snapshot.notifications.filter((n) => !n.read).length;
}

/**
 * Notification center filters. `attention`: permission or input requests; `completed`: agent
 * completions and successes; `failed`: errors and failures; `important`: high or critical
 * priority (any kind); `info`: informational updates.
 */
export const NOTIFICATION_VIEWS = [
  "all",
  "unread",
  "attention",
  "completed",
  "failed",
  "important",
  "info",
] as const;
export type NotificationView = (typeof NOTIFICATION_VIEWS)[number];

export function isImportant(n: AppNotification): boolean {
  return n.priority === "high" || n.priority === "critical";
}

export function matchesNotificationView(n: AppNotification, view: NotificationView): boolean {
  switch (view) {
    case "all":
      return true;
    case "unread":
      return !n.read;
    case "important":
      return isImportant(n);
    default:
      return n.kind === view;
  }
}

export function filterNotifications(
  list: readonly AppNotification[],
  view: NotificationView,
): AppNotification[] {
  return list
    .filter((n) => matchesNotificationView(n, view))
    .sort((a, b) => b.createdAtMs - a.createdAtMs);
}

/** Number of notifications in each view. */
export function notificationCounts(
  list: readonly AppNotification[],
): Record<NotificationView, number> {
  const counts = Object.fromEntries(NOTIFICATION_VIEWS.map((v) => [v, 0])) as Record<
    NotificationView,
    number
  >;
  for (const n of list) {
    for (const view of NOTIFICATION_VIEWS) if (matchesNotificationView(n, view)) counts[view] += 1;
  }
  return counts;
}

/** Groups notifications (already sorted newest first) by local day, preserving order. */
export function groupNotificationsByDay(
  list: readonly AppNotification[],
): { dayMs: number; items: AppNotification[] }[] {
  const groups: { dayMs: number; items: AppNotification[] }[] = [];
  for (const n of list) {
    const dayMs = startOfDay(n.createdAtMs);
    const last = groups.at(-1);
    if (last && last.dayMs === dayMs) last.items.push(n);
    else groups.push({ dayMs, items: [n] });
  }
  return groups;
}

/** Resolves project names; sessions the engine could not place in a project get a label. */
export function projectNamer(projects: readonly Project[]): (id: string) => string {
  const names = new Map(projects.map((p) => [p.id, p.name]));
  return (id) => names.get(id) ?? (id ? "Unknown project" : "No project");
}

export interface AgentSummary {
  connection: AgentConnection;
  active: number;
  running: number;
  waiting: number;
  total: number;
  /** The live session that best describes the agent now: waiting first, then most recent. */
  focus?: Session;
  latestEvent?: ActivityEvent;
  recentEvents: ActivityEvent[];
}

/** One summary per integration, in the order the source reports them. */
export function agentSummaries(snapshot: Snapshot, recentLimit = 4): AgentSummary[] {
  const sessionsByAgent = groupBy(snapshot.sessions, (s) => s.agent);
  const eventsByAgent = groupBy(snapshot.events, (e) => e.agent);
  return snapshot.agents.map((connection) => {
    const sessions = sessionsByAgent.get(connection.agent) ?? [];
    const live = activeSessions(sessions);
    const recentEvents = newestFirst(eventsByAgent.get(connection.agent) ?? []).slice(
      0,
      recentLimit,
    );
    return {
      connection,
      active: live.length,
      running: live.filter((s) => s.status === "running").length,
      waiting: live.filter((s) => s.status === "waiting").length,
      total: sessions.length,
      focus: live[0],
      latestEvent: recentEvents[0],
      recentEvents,
    };
  });
}

export interface TodayStats {
  events: number;
  toolCalls: number;
  tasksCompleted: number;
}

/** Counts from events recorded since local midnight (only what agents reported). */
export function todayStats(events: readonly ActivityEvent[], nowMs: number): TodayStats {
  const today = startOfDay(nowMs);
  const stats: TodayStats = { events: 0, toolCalls: 0, tasksCompleted: 0 };
  for (const event of events) {
    if (event.occurredAtMs < today) continue;
    stats.events += 1;
    if (event.kind === "activity_started" && event.toolName) stats.toolCalls += 1;
    if (event.kind === "task_completed") stats.tasksCompleted += 1;
  }
  return stats;
}

export type SessionScope = "all" | "active" | "attention" | "ended";
export type SessionSort = "recent" | "started" | "duration";

export interface SessionFilter {
  agent: AgentKind | "all";
  scope: SessionScope;
  query: string;
  projectId?: string;
}

export function filterSessions(
  sessions: readonly Session[],
  filter: SessionFilter,
  projectName: (id: string) => string,
): Session[] {
  const query = filter.query.trim().toLowerCase();
  return sessions.filter((session) => {
    if (filter.agent !== "all" && session.agent !== filter.agent) return false;
    if (filter.projectId && session.projectId !== filter.projectId) return false;
    const live = isActive(session.status);
    if (filter.scope === "active" && !live) return false;
    if (filter.scope === "ended" && live) return false;
    if (filter.scope === "attention" && session.status !== "waiting") return false;
    if (!query) return true;
    return [
      session.title,
      session.id,
      projectName(session.projectId),
      session.branch,
      session.currentTool,
      session.model,
    ].some((field) => field?.toLowerCase().includes(query) ?? false);
  });
}

export function sortSessions(
  sessions: readonly Session[],
  sort: SessionSort,
  nowMs: number,
): Session[] {
  const duration = (s: Session) => (s.endedAtMs ?? nowMs) - s.startedAtMs;
  const key: Record<SessionSort, (s: Session) => number> = {
    recent: (s) => s.lastActivityMs,
    started: (s) => s.startedAtMs,
    duration,
  };
  return [...sessions].sort((a, b) => key[sort](b) - key[sort](a));
}

/** Unread notifications worth surfacing on the overview: attention, failures, high priority. */
export function importantNotifications(
  list: readonly AppNotification[],
  limit = 4,
): AppNotification[] {
  return list
    .filter(
      (n) =>
        !n.read &&
        (n.kind === "attention" ||
          n.kind === "failed" ||
          n.priority === "high" ||
          n.priority === "critical"),
    )
    .sort((a, b) => b.createdAtMs - a.createdAtMs)
    .slice(0, limit);
}
