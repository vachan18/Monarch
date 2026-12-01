import type { DataState } from "../data/DataProvider";
import { AGENT_META } from "../domain/agents";
import { activeSessions } from "../domain/selectors";
import type { Session } from "../domain/types";

/** What the widget is communicating. `attention` overrides everything else. */
export type WidgetMode = "loading" | "error" | "offline" | "attention" | "active" | "idle";

export interface WidgetSession {
  session: Session;
  projectName: string;
}

export interface WidgetModel {
  mode: WidgetMode;
  headline: string;
  detail: string;
  /** The session waiting on the user, when mode is `attention`. */
  attention?: WidgetSession;
  /** Live sessions shown in the expanded panel (attention session excluded). */
  sessions: WidgetSession[];
}

export function deriveWidgetModel(state: DataState): WidgetModel {
  if (state.status === "loading") {
    return { mode: "loading", headline: "DevPulse AI", detail: "Connecting…", sessions: [] };
  }
  if (state.status === "error") {
    return { mode: "error", headline: "DevPulse AI", detail: state.message, sessions: [] };
  }

  const { snapshot, link } = state;
  const name = (s: Session) =>
    snapshot.projects.find((p) => p.id === s.projectId)?.name ?? "Unknown project";
  const live = activeSessions(snapshot.sessions).map((session) => ({
    session,
    projectName: name(session),
  }));
  const waiting = live.find(({ session }) => session.status === "waiting");

  if (link === "offline") {
    return {
      mode: "offline",
      headline: "Disconnected",
      detail: "Showing last known activity",
      sessions: live,
    };
  }
  if (waiting) {
    const others = live.filter((entry) => entry !== waiting);
    return {
      mode: "attention",
      headline: "Needs your input",
      detail: `${AGENT_META[waiting.session.agent].label} · ${waiting.projectName}`,
      attention: waiting,
      sessions: others,
    };
  }
  const running = live.filter(({ session }) => session.status === "running");
  const first = running[0];
  if (first) {
    return {
      mode: "active",
      headline: running.length === 1 ? "1 agent working" : `${running.length} agents working`,
      detail: first.session.currentTool
        ? `${AGENT_META[first.session.agent].short} · ${first.session.currentTool} in ${first.projectName}`
        : `${AGENT_META[first.session.agent].short} · ${first.projectName}`,
      sessions: live,
    };
  }
  return {
    mode: "idle",
    headline: "All quiet",
    detail: live.length
      ? `${live.length} idle ${live.length === 1 ? "session" : "sessions"}`
      : "No active sessions",
    sessions: live,
  };
}
