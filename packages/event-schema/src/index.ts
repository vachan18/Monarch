/**
 * Normalized agent event schema shared by Monarch TypeScript code.
 *
 * Mirrors the Rust crate `monarch-events`. Both are tested against `contract.json` and the
 * fixtures in this package, so a change on one side without the other fails CI.
 * See docs/EVENT_SCHEMA.md.
 */

export const SCHEMA_VERSION = 2;

export const AGENT_KINDS = ["claude_code", "antigravity", "vscode"] as const;
export type AgentKind = (typeof AGENT_KINDS)[number];

export const EVENT_KINDS = [
  "session_started",
  "activity_started",
  "activity_completed",
  "permission_required",
  "task_completed",
  "agent_error",
  "session_ended",
  "build_completed",
  "test_completed",
  "activity_noted",
] as const;
export type EventKind = (typeof EVENT_KINDS)[number];

export const OUTCOMES = ["success", "failure"] as const;
export type Outcome = (typeof OUTCOMES)[number];

/** Event kinds that may carry an `outcome`. */
export const OUTCOME_KINDS = [
  "activity_completed",
  "build_completed",
  "test_completed",
] as const satisfies readonly EventKind[];

/** Session lifecycle states derived by the desktop event engine. */
export const SESSION_STATES = [
  "detected",
  "starting",
  "running",
  "waiting_for_input",
  "completed",
  "failed",
  "interrupted",
  "disconnected",
] as const;
export type SessionState = (typeof SESSION_STATES)[number];

/** Maximum field lengths in UTF-8 bytes, enforced by the desktop backend. */
export const LIMITS = {
  maxIdLength: 128,
  maxToolNameLength: 128,
  maxSummaryLength: 1024,
  maxWorkspaceLength: 1024,
} as const;

export interface AgentEvent {
  schemaVersion: typeof SCHEMA_VERSION;
  /** Adapter-assigned identifier, unique per agent. Used to drop duplicate deliveries. */
  eventId: string;
  agent: AgentKind;
  /** Agent-provided session identifier, unique per agent. */
  sessionId: string;
  kind: EventKind;
  /** When the event happened, in Unix epoch milliseconds (UTC). */
  occurredAtMs: number;
  /** Workspace or project path the session runs in, if known. */
  workspace?: string;
  /** Tool name for `activity_started` / `activity_completed` events, if known. */
  toolName?: string;
  /** Short human-readable description. Never the full prompt or tool output. */
  summary?: string;
  /** Result of `activity_completed`, `build_completed` and `test_completed` events, if known. */
  outcome?: Outcome;
}

export function isAgentKind(value: unknown): value is AgentKind {
  return typeof value === "string" && (AGENT_KINDS as readonly string[]).includes(value);
}

export function isEventKind(value: unknown): value is EventKind {
  return typeof value === "string" && (EVENT_KINDS as readonly string[]).includes(value);
}

export function isOutcome(value: unknown): value is Outcome {
  return typeof value === "string" && (OUTCOMES as readonly string[]).includes(value);
}

export function isSessionState(value: unknown): value is SessionState {
  return typeof value === "string" && (SESSION_STATES as readonly string[]).includes(value);
}
