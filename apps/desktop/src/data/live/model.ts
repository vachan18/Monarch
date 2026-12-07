/**
 * Client-side copy of the event engine's state, built from WebSocket messages, and its
 * mapping to the dashboard's view models.
 *
 * Only what the engine reports is shown. Fields the engine does not track (prompt and file
 * counters, branch, language, model) are left unset, and the UI hides them.
 */
import { AGENT_KINDS, type AgentKind, type SessionState } from "@monarch/event-schema";
import { EVENT_LABEL } from "../../domain/agents";
import type {
  ActivityEvent,
  AgentConnection,
  DailyActivity,
  Project,
  Session,
  SessionStatus,
  Severity,
  Snapshot,
} from "../../domain/types";
import { startOfDay } from "../../lib/format";
import type { ServerMessage, WireEvent, WireProject, WireSession } from "./protocol";

/** Events kept in memory: enough for the timeline, bounded for a long-running app. */
export const MAX_EVENTS = 1000;
/** Sessions kept in memory (the engine's snapshot sends at most 200). */
export const MAX_SESSIONS = 500;
/** Days of activity derived for the analytics charts (the longest range offered). */
export const ACTIVITY_DAYS = 14;

/** How Monarch receives each agent's events (see docs/INTEGRATIONS.md). */
const INTEGRATION: Record<AgentKind, string> = {
  claude_code: "Lifecycle hooks",
  antigravity: "Agent hooks",
  vscode: "VS Code extension",
};

export interface LiveState {
  /** Highest event `seq` received; passed as `since` when reconnecting. 0 before any. */
  readonly lastSeq: number;
  /** Ascending by `seq`. */
  readonly events: readonly WireEvent[];
  /** By `sessionKey`. */
  readonly sessions: ReadonlyMap<string, WireSession>;
  readonly projects: ReadonlyMap<number, WireProject>;
}

export const EMPTY_STATE: LiveState = {
  lastSeq: 0,
  events: [],
  sessions: new Map(),
  projects: new Map(),
};

/** Sessions are identified by `(agent, sessionId)`: ids are only unique per agent. */
export function sessionKey(agent: AgentKind, sessionId: string): string {
  return `${agent}:${sessionId}`;
}

function keepRecentEvents(events: WireEvent[]): WireEvent[] {
  return events.length > MAX_EVENTS ? events.slice(events.length - MAX_EVENTS) : events;
}

function keepRecentSessions(sessions: Map<string, WireSession>): Map<string, WireSession> {
  if (sessions.size <= MAX_SESSIONS) return sessions;
  const recent = [...sessions]
    .sort(([, a], [, b]) => b.lastEventAtMs - a.lastEventAtMs)
    .slice(0, MAX_SESSIONS);
  return new Map(recent);
}

/** Applies one server message. Returns the same object when nothing changed. */
export function applyMessage(state: LiveState, message: ServerMessage): LiveState {
  switch (message.type) {
    case "snapshot": {
      // `reset`: the engine could not replay what was missed; its history replaces ours.
      const base = message.reset ? EMPTY_STATE : state;
      const after = message.reset ? 0 : state.lastSeq;
      const added = message.events.filter((event) => event.seq > after);
      added.sort((a, b) => a.seq - b.seq);
      const sessions = new Map(base.sessions);
      for (const session of message.sessions) {
        sessions.set(sessionKey(session.agent, session.sessionId), session);
      }
      const projects = new Map(base.projects);
      for (const project of message.projects) projects.set(project.id, project);
      return {
        lastSeq: Math.max(after, added.at(-1)?.seq ?? 0),
        events: keepRecentEvents([...base.events, ...added]),
        sessions: keepRecentSessions(sessions),
        projects,
      };
    }
    case "event": {
      const { event, session, project } = message;
      const sessions = new Map(state.sessions).set(
        sessionKey(session.agent, session.sessionId),
        session,
      );
      const projects = project ? new Map(state.projects).set(project.id, project) : state.projects;
      // The engine never resends an event on the same connection, but a replay after a
      // reconnect may overlap; an already known event only refreshes the session.
      const isNew = event.seq > state.lastSeq;
      return {
        lastSeq: isNew ? event.seq : state.lastSeq,
        events: isNew ? keepRecentEvents([...state.events, event]) : state.events,
        sessions: keepRecentSessions(sessions),
        projects,
      };
    }
    case "session_updated": {
      const { session } = message;
      return {
        ...state,
        sessions: keepRecentSessions(
          new Map(state.sessions).set(sessionKey(session.agent, session.sessionId), session),
        ),
      };
    }
  }
}

/**
 * Engine state → UI status. The engine's `completed` means the agent finished a task; the
 * session stays open (and can start another task) until it ends, so it shows as idle.
 */
export function sessionStatus(session: WireSession): SessionStatus {
  const state: SessionState = session.state;
  switch (state) {
    case "running":
      return "running";
    case "waiting_for_input":
      return "waiting";
    case "detected":
    case "starting":
      return "idle";
    case "completed":
      return session.endedAtMs === undefined ? "idle" : "completed";
    case "failed":
      return "failed";
    case "interrupted":
      return "interrupted";
    case "disconnected":
      return "disconnected";
  }
}

function eventSeverity(event: WireEvent): Severity {
  if (event.kind === "agent_error" || event.outcome === "failure") return "error";
  if (event.kind === "permission_required") return "warning";
  if (event.kind === "task_completed" || event.outcome === "success") return "success";
  return "info";
}

function lastPathSegment(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts.at(-1) ?? path;
}

function shortId(sessionId: string): string {
  return sessionId.length > 8 ? sessionId.slice(0, 8) : sessionId;
}

function toProject(project: WireProject): Project {
  return {
    id: String(project.id),
    name: project.name || lastPathSegment(project.path),
    path: project.path,
    lastActivityMs: project.lastActivityAtMs,
  };
}

function toSession(session: WireSession, permissionSummary: string | undefined): Session {
  const status = sessionStatus(session);
  return {
    id: sessionKey(session.agent, session.sessionId),
    sourceId: session.sessionId,
    agent: session.agent,
    projectId: session.projectId === undefined ? "" : String(session.projectId),
    // The engine has no session titles; the id prefix tells sessions of one project apart.
    title: `Session ${shortId(session.sessionId)}`,
    status,
    startedAtMs: session.startedAtMs,
    endedAtMs: session.endedAtMs,
    lastActivityMs: session.lastEventAtMs,
    currentTool: session.currentTool,
    attention:
      status === "waiting"
        ? {
            reason: permissionSummary ?? "The agent is waiting for your input",
            sinceMs: session.stateChangedAtMs,
          }
        : undefined,
  };
}

function toEvent(event: WireEvent, session: WireSession | undefined): ActivityEvent {
  const key = sessionKey(event.agent, event.sessionId);
  return {
    id: String(event.seq),
    sessionId: key,
    agent: event.agent,
    projectId: session?.projectId === undefined ? "" : String(session.projectId),
    kind: event.kind,
    occurredAtMs: event.occurredAtMs,
    toolName: event.toolName,
    summary: event.summary ?? EVENT_LABEL[event.kind],
    severity: eventSeverity(event),
  };
}

/**
 * Per agent: whether Monarch is receiving its events. Derived from sessions only; whether an
 * integration is installed is shown by the connector cards in Settings.
 */
function agentConnections(sessions: readonly WireSession[]): AgentConnection[] {
  return AGENT_KINDS.map((agent) => {
    const own = sessions.filter((session) => session.agent === agent);
    const latest = own.reduce<WireSession | undefined>(
      (best, session) => (!best || session.lastEventAtMs > best.lastEventAtMs ? session : best),
      undefined,
    );
    const live = own.some(
      (session) => session.endedAtMs === undefined && session.state !== "disconnected",
    );
    return {
      agent,
      integration: INTEGRATION[agent],
      status: !latest
        ? "not_seen"
        : live
          ? "connected"
          : latest.state === "disconnected"
            ? "disconnected"
            : "idle",
      lastSeenMs: latest?.lastEventAtMs,
    };
  });
}

/**
 * Session time per local day and agent over the last `ACTIVITY_DAYS` days: each session's
 * span from its start to its last event, split at midnight. Sessions are counted on the day
 * they started. Empty when there are no sessions.
 */
export function dailyActivity(sessions: readonly WireSession[], nowMs: number): DailyActivity[] {
  if (sessions.length === 0) return [];
  const today = new Date(startOfDay(nowMs));
  const days: DailyActivity[] = [];
  for (let offset = ACTIVITY_DAYS - 1; offset >= 0; offset -= 1) {
    // Calendar arithmetic, so days stay aligned across daylight-saving changes.
    const day = new Date(today.getFullYear(), today.getMonth(), today.getDate() - offset);
    days.push({
      dayMs: day.getTime(),
      minutes: { claude_code: 0, antigravity: 0, vscode: 0 },
      sessions: 0,
    });
  }
  const windowStart = days[0]?.dayMs ?? 0;
  for (const session of sessions) {
    const start = session.startedAtMs;
    const end = Math.max(start, Math.min(session.endedAtMs ?? session.lastEventAtMs, nowMs));
    if (end < windowStart) continue;
    days.forEach((day, index) => {
      const dayEnd = days[index + 1]?.dayMs ?? startOfDay(nowMs) + 86_400_000;
      if (start >= day.dayMs && start < dayEnd) day.sessions += 1;
      const overlap = Math.min(end, dayEnd) - Math.max(start, day.dayMs);
      if (overlap > 0) day.minutes[session.agent] += overlap / 60_000;
    });
  }
  for (const day of days) {
    for (const agent of AGENT_KINDS) day.minutes[agent] = Math.round(day.minutes[agent]);
  }
  return days;
}

/** Builds the dashboard's view of the live state. */
export function toSnapshot(state: LiveState, nowMs: number): Snapshot {
  const sessions = [...state.sessions.values()];
  // Latest request for input per session, to explain why it is waiting.
  const permission = new Map<string, string>();
  for (const event of state.events) {
    if (event.kind === "permission_required" && event.summary) {
      permission.set(sessionKey(event.agent, event.sessionId), event.summary);
    }
  }
  return {
    agents: agentConnections(sessions),
    sessions: sessions.map((session) =>
      toSession(session, permission.get(sessionKey(session.agent, session.sessionId))),
    ),
    events: state.events.map((event) =>
      toEvent(event, state.sessions.get(sessionKey(event.agent, event.sessionId))),
    ),
    projects: [...state.projects.values()].map(toProject),
    // Notifications come from the desktop notification service, not from this stream.
    notifications: [],
    daily: dailyActivity(sessions, nowMs),
  };
}
