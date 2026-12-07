import { AGENT_KINDS } from "@monarch/event-schema";
import type { DataState } from "../data/DataProvider";
import { AGENT_META } from "../domain/agents";
import { newestFirst } from "../domain/events";
import { activeSessions } from "../domain/selectors";
import type { ActivityEvent, AgentKind, ConnectionStatus, Session } from "../domain/types";

/** What the widget is communicating. `attention` overrides everything but `offline`. */
export type WidgetMode = "loading" | "error" | "offline" | "attention" | "active" | "idle";

/** Failures newer than this are surfaced as an alert in the expanded widget. */
export const ALERT_WINDOW_MS = 15 * 60_000;

export interface WidgetSession {
  session: Session;
  projectName: string;
}

export interface WidgetEvent {
  event: ActivityEvent;
  projectName: string;
}

export type AgentTone = "attention" | "active" | "idle" | "off";

/** One agent's state, for the compact indicators and the expanded status strip. */
export interface WidgetAgent {
  agent: AgentKind;
  running: number;
  waiting: number;
  idle: number;
  tone: AgentTone;
  /** Short status, e.g. "2 working" or "Not set up". */
  status: string;
}

export interface WidgetModel {
  mode: WidgetMode;
  headline: string;
  detail: string;
  /** Every agent, in a fixed order, so indicators never shift around. Empty until loaded. */
  agents: WidgetAgent[];
  /** The session waiting longest for the user, when mode is `attention`. */
  attention?: WidgetSession;
  /** All sessions waiting for the user (the attention session first). */
  waiting: WidgetSession[];
  /** Other live sessions shown in the expanded panel (waiting sessions excluded). */
  sessions: WidgetSession[];
  /** Most recent recorded event. */
  latest?: WidgetEvent;
  /** A recent failure worth flagging, from the same activity stream as notifications. */
  alert?: WidgetEvent;
}

const CONNECTION_STATUS: Record<ConnectionStatus, string> = {
  connected: "Connected",
  disconnected: "Disconnected",
  idle: "Quiet",
  not_seen: "No events yet",
  not_configured: "Not set up",
};

const EMPTY = { agents: [], waiting: [], sessions: [] } satisfies Partial<WidgetModel>;

export function deriveWidgetModel(state: DataState, nowMs: number): WidgetModel {
  if (state.status === "loading") {
    return { ...EMPTY, mode: "loading", headline: "Monarch", detail: "Connecting…" };
  }
  if (state.status === "error") {
    return { ...EMPTY, mode: "error", headline: "Monarch", detail: state.message };
  }

  const { snapshot, link } = state;
  const projectNames = new Map(snapshot.projects.map((p) => [p.id, p.name]));
  const name = (projectId: string) => projectNames.get(projectId) ?? "Unknown project";
  const live = activeSessions(snapshot.sessions).map((session) => ({
    session,
    projectName: name(session.projectId),
  }));
  const waiting = oldestWaitingFirst(live.filter(({ session }) => session.status === "waiting"));
  const others = live.filter(({ session }) => session.status !== "waiting");
  const agents = AGENT_KINDS.map((agent) => agentState(agent, live, snapshot.agents));

  const events = newestFirst(snapshot.events);
  const withProject = (event: ActivityEvent) => ({ event, projectName: name(event.projectId) });
  const latestEvent = events[0];
  const alertEvent = events.find(
    (event) => event.severity === "error" && nowMs - event.occurredAtMs <= ALERT_WINDOW_MS,
  );
  const base = {
    agents,
    waiting,
    latest: latestEvent && withProject(latestEvent),
    alert: alertEvent && withProject(alertEvent),
  };

  if (link === "offline") {
    return {
      ...base,
      mode: "offline",
      headline: "Disconnected",
      detail: "Showing last known activity",
      sessions: live,
    };
  }
  const first = waiting[0];
  if (first) {
    return {
      ...base,
      mode: "attention",
      headline: waiting.length === 1 ? "Needs your input" : `${waiting.length} agents need input`,
      detail: `${AGENT_META[first.session.agent].label} · ${first.projectName}`,
      attention: first,
      sessions: others,
    };
  }
  const running = live.filter(({ session }) => session.status === "running");
  const lead = running[0];
  if (lead) {
    return {
      ...base,
      mode: "active",
      headline: running.length === 1 ? "1 agent working" : `${running.length} agents working`,
      detail: lead.session.currentTool
        ? `${AGENT_META[lead.session.agent].short} · ${lead.session.currentTool} in ${lead.projectName}`
        : `${AGENT_META[lead.session.agent].short} · ${lead.projectName}`,
      sessions: live,
    };
  }
  return {
    ...base,
    mode: "idle",
    headline: "All quiet",
    detail: live.length
      ? `${live.length} idle ${live.length === 1 ? "session" : "sessions"}`
      : "No active sessions",
    sessions: live,
  };
}

/** The request that has waited longest is the most urgent one to answer. */
function oldestWaitingFirst(list: WidgetSession[]): WidgetSession[] {
  const since = ({ session }: WidgetSession) =>
    session.attention?.sinceMs ?? session.lastActivityMs;
  return [...list].sort((a, b) => since(a) - since(b));
}

function agentState(
  agent: AgentKind,
  live: readonly WidgetSession[],
  connections: readonly { agent: AgentKind; status: ConnectionStatus }[],
): WidgetAgent {
  let running = 0;
  let waiting = 0;
  let idle = 0;
  for (const { session } of live) {
    if (session.agent !== agent) continue;
    if (session.status === "running") running++;
    else if (session.status === "waiting") waiting++;
    else idle++;
  }
  const connection = connections.find((c) => c.agent === agent)?.status ?? "not_seen";
  const counts = { agent, running, waiting, idle };
  if (waiting) return { ...counts, tone: "attention", status: "Waiting" };
  if (running) {
    return { ...counts, tone: "active", status: running === 1 ? "Working" : `${running} working` };
  }
  if (idle) return { ...counts, tone: "idle", status: "Idle" };
  const off = connection === "not_configured" || connection === "not_seen";
  return { ...counts, tone: off ? "off" : "idle", status: CONNECTION_STATUS[connection] };
}
