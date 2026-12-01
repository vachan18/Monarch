/**
 * Normalized agent event schema shared by DevPulse TypeScript code.
 *
 * Mirrors the Rust crate `devpulse-events`. Both are tested against `contract.json` and the
 * fixtures in this package, so a change on one side without the other fails CI.
 * See docs/EVENT_SCHEMA.md.
 */

export const SCHEMA_VERSION = 1;

export const AGENT_KINDS = ["claude_code", "antigravity", "vscode"] as const;
export type AgentKind = (typeof AGENT_KINDS)[number];

export const EVENT_KINDS = [
  "session_started",
  "session_ended",
  "prompt_submitted",
  "tool_started",
  "tool_completed",
  "notification",
  "turn_completed",
] as const;
export type EventKind = (typeof EVENT_KINDS)[number];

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
  /** Tool name for `tool_started` / `tool_completed` events, if known. */
  toolName?: string;
  /** Short human-readable description. Never the full prompt or tool output. */
  summary?: string;
}

export function isAgentKind(value: unknown): value is AgentKind {
  return typeof value === "string" && (AGENT_KINDS as readonly string[]).includes(value);
}

export function isEventKind(value: unknown): value is EventKind {
  return typeof value === "string" && (EVENT_KINDS as readonly string[]).includes(value);
}
