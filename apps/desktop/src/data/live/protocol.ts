/**
 * Messages of the event engine's WebSocket stream (`GET /v1/ws`), as documented in
 * docs/EVENT_SCHEMA.md and serialized by `crates/monarch-engine/src/ws.rs` and `bus.rs`.
 *
 * The engine is local and trusted, but its messages are still validated: an entry that does
 * not match is dropped instead of reaching the UI half-formed.
 */
import {
  isAgentKind,
  isEventKind,
  isOutcome,
  isSessionState,
  type AgentKind,
  type EventKind,
  type Outcome,
  type SessionState,
} from "@monarch/event-schema";

/** Subprotocol the engine speaks. */
export const PROTOCOL = "monarch.v1";
/** Prefix of the subprotocol that carries the token (browsers cannot set headers). */
export const TOKEN_PROTOCOL_PREFIX = "monarch.token.";

/** Mirrors `monarch_storage::StoredEvent`. */
export interface WireEvent {
  seq: number;
  agent: AgentKind;
  eventId: string;
  sessionId: string;
  kind: EventKind;
  occurredAtMs: number;
  receivedAtMs: number;
  toolName?: string;
  summary?: string;
  outcome?: Outcome;
}

/** Mirrors `monarch_storage::SessionRecord`. */
export interface WireSession {
  agent: AgentKind;
  sessionId: string;
  projectId?: number;
  workspace?: string;
  state: SessionState;
  currentTool?: string;
  startedAtMs: number;
  lastEventAtMs: number;
  stateChangedAtMs: number;
  endedAtMs?: number;
}

/** Mirrors `monarch_storage::ProjectRecord`. */
export interface WireProject {
  id: number;
  path: string;
  name: string;
  firstSeenAtMs: number;
  lastActivityAtMs: number;
}

export type ServerMessage =
  | {
      type: "snapshot";
      reset: boolean;
      events: WireEvent[];
      sessions: WireSession[];
      projects: WireProject[];
    }
  | { type: "event"; event: WireEvent; session: WireSession; project?: WireProject }
  | { type: "session_updated"; session: WireSession };

type Json = Record<string, unknown>;

function isObject(value: unknown): value is Json {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isInt(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value);
}

function isText(value: unknown): value is string {
  return typeof value === "string" && value.length > 0;
}

/** `undefined` when absent; `null` (invalid) when present but not a string. */
function optionalText(value: unknown): string | undefined | null {
  if (value === undefined || value === null) return undefined;
  return typeof value === "string" ? value : null;
}

function optionalInt(value: unknown): number | undefined | null {
  if (value === undefined || value === null) return undefined;
  return isInt(value) ? value : null;
}

export function parseEvent(value: unknown): WireEvent | null {
  if (!isObject(value)) return null;
  const { seq, agent, eventId, sessionId, kind, occurredAtMs, receivedAtMs, outcome } = value;
  const toolName = optionalText(value.toolName);
  const summary = optionalText(value.summary);
  if (
    !isInt(seq) ||
    !isAgentKind(agent) ||
    !isText(eventId) ||
    !isText(sessionId) ||
    !isEventKind(kind) ||
    !isInt(occurredAtMs) ||
    !isInt(receivedAtMs) ||
    toolName === null ||
    summary === null ||
    (outcome !== undefined && outcome !== null && !isOutcome(outcome))
  ) {
    return null;
  }
  return {
    seq,
    agent,
    eventId,
    sessionId,
    kind,
    occurredAtMs,
    receivedAtMs,
    toolName,
    summary,
    outcome: isOutcome(outcome) ? outcome : undefined,
  };
}

export function parseSession(value: unknown): WireSession | null {
  if (!isObject(value)) return null;
  const { agent, sessionId, state, startedAtMs, lastEventAtMs, stateChangedAtMs } = value;
  const projectId = optionalInt(value.projectId);
  const endedAtMs = optionalInt(value.endedAtMs);
  const workspace = optionalText(value.workspace);
  const currentTool = optionalText(value.currentTool);
  if (
    !isAgentKind(agent) ||
    !isText(sessionId) ||
    !isSessionState(state) ||
    !isInt(startedAtMs) ||
    !isInt(lastEventAtMs) ||
    !isInt(stateChangedAtMs) ||
    projectId === null ||
    endedAtMs === null ||
    workspace === null ||
    currentTool === null
  ) {
    return null;
  }
  return {
    agent,
    sessionId,
    projectId,
    workspace,
    state,
    currentTool,
    startedAtMs,
    lastEventAtMs,
    stateChangedAtMs,
    endedAtMs,
  };
}

export function parseProject(value: unknown): WireProject | null {
  if (!isObject(value)) return null;
  const { id, path, name, firstSeenAtMs, lastActivityAtMs } = value;
  if (
    !isInt(id) ||
    !isText(path) ||
    typeof name !== "string" ||
    !isInt(firstSeenAtMs) ||
    !isInt(lastActivityAtMs)
  ) {
    return null;
  }
  return { id, path, name, firstSeenAtMs, lastActivityAtMs };
}

function parseList<T>(value: unknown, parse: (item: unknown) => T | null): T[] | null {
  if (!Array.isArray(value)) return null;
  const items: T[] = [];
  for (const item of value) {
    const parsed = parse(item);
    if (parsed) items.push(parsed);
  }
  return items;
}

/** Parses one text frame. Returns `null` for anything that is not a known, valid message. */
export function parseServerMessage(text: string): ServerMessage | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (!isObject(value)) return null;
  switch (value.type) {
    case "snapshot": {
      const events = parseList(value.events, parseEvent);
      const sessions = parseList(value.sessions, parseSession);
      const projects = parseList(value.projects, parseProject);
      if (typeof value.reset !== "boolean" || !events || !sessions || !projects) return null;
      return { type: "snapshot", reset: value.reset, events, sessions, projects };
    }
    case "event": {
      const event = parseEvent(value.event);
      const session = parseSession(value.session);
      const project = value.project === undefined ? undefined : parseProject(value.project);
      if (!event || !session || project === null) return null;
      return { type: "event", event, session, project };
    }
    case "session_updated": {
      const session = parseSession(value.session);
      return session ? { type: "session_updated", session } : null;
    }
    default:
      return null;
  }
}
