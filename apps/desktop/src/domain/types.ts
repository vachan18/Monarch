import type { AgentKind, EventKind } from "@monarch/event-schema";

export type { AgentKind, EventKind };

/**
 * UI view models. They are derived from normalized `AgentEvent`s (see docs/EVENT_SCHEMA.md);
 * the dashboard never talks to a specific agent integration directly.
 */

/**
 * `waiting` means the agent reported that it needs the user (e.g. a permission prompt).
 * `interrupted`: the session ended while the agent was working or waiting for the user.
 * `disconnected`: Monarch stopped hearing from a session that had not ended.
 */
export type SessionStatus =
  "running" | "waiting" | "idle" | "completed" | "failed" | "interrupted" | "disconnected";

/**
 * `connected`: the agent has a live session. `idle`: events were received, but no session is
 * live. `not_seen`: no events from this agent yet. `not_configured`: the integration is off.
 */
export type ConnectionStatus =
  "connected" | "disconnected" | "idle" | "not_seen" | "not_configured";

export interface AgentConnection {
  agent: AgentKind;
  status: ConnectionStatus;
  /** How Monarch receives events, e.g. "Lifecycle hooks". */
  integration: string;
  lastSeenMs?: number;
}

export interface Attention {
  reason: string;
  sinceMs: number;
}

export interface Session {
  id: string;
  /** The agent's own session id, as the backend stores it (live event engine only). */
  sourceId?: string;
  agent: AgentKind;
  projectId: string;
  title: string;
  status: SessionStatus;
  startedAtMs: number;
  endedAtMs?: number;
  lastActivityMs: number;
  /** Tool currently executing, when the agent reported one. */
  currentTool?: string;
  branch?: string;
  model?: string;
  /** Counters are only set when the source reports them; the event engine does not. */
  promptCount?: number;
  toolCalls?: number;
  filesChanged?: number;
  attention?: Attention;
}

export type Severity = "info" | "success" | "warning" | "error";

export interface ActivityEvent {
  id: string;
  sessionId: string;
  agent: AgentKind;
  projectId: string;
  kind: EventKind;
  occurredAtMs: number;
  toolName?: string;
  summary: string;
  severity: Severity;
}

export interface Project {
  id: string;
  name: string;
  path: string;
  /** Only set when the source reports it; the event engine does not. */
  branch?: string;
  language?: string;
  lastActivityMs: number;
}

export type NotificationKind = "attention" | "completed" | "failed" | "info";

export interface AppNotification {
  id: string;
  kind: NotificationKind;
  title: string;
  body: string;
  agent?: AgentKind;
  sessionId?: string;
  createdAtMs: number;
  read: boolean;
  /** Set for notifications raised by the desktop notification service. */
  priority?: "low" | "normal" | "high" | "critical";
  /** What triggered it, e.g. "Build failed" (desktop notification service only). */
  categoryLabel?: string;
  /** Workspace of the session that raised it, when known. */
  workspace?: string;
  /** Recent steps before the alert, built locally from recorded events (facts). */
  observedContext?: string;
  /** Optional AI interpretation of the same events. Always shown labelled as AI. */
  aiContext?: string;
}

export interface DailyActivity {
  /** Local midnight of the day, epoch ms. */
  dayMs: number;
  /** Active minutes per agent on that day. */
  minutes: Record<AgentKind, number>;
  sessions: number;
}

export interface Snapshot {
  agents: AgentConnection[];
  sessions: Session[];
  events: ActivityEvent[];
  projects: Project[];
  notifications: AppNotification[];
  daily: DailyActivity[];
}
