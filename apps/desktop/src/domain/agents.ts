import { Code2, Rocket, SquareTerminal, type LucideIcon } from "lucide-react";
import type { AgentKind, EventKind, SessionStatus } from "./types";

export interface AgentMeta {
  label: string;
  short: string;
  icon: LucideIcon;
  /** Tailwind classes using the validated agent palette. */
  text: string;
  bg: string;
  fill: string;
  /** Identity treatment for monitoring cards: hairline border, top glow and dot. */
  border: string;
  glow: string;
  dot: string;
}

export const AGENT_META: Record<AgentKind, AgentMeta> = {
  claude_code: {
    label: "Claude Code",
    short: "Claude",
    icon: SquareTerminal,
    text: "text-agent-claude",
    bg: "bg-agent-claude/12",
    fill: "fill-agent-claude",
    border: "border-agent-claude/25",
    glow: "from-agent-claude/[0.12]",
    dot: "bg-agent-claude",
  },
  antigravity: {
    label: "Antigravity",
    short: "Antigravity",
    icon: Rocket,
    text: "text-agent-antigravity",
    bg: "bg-agent-antigravity/12",
    fill: "fill-agent-antigravity",
    border: "border-agent-antigravity/25",
    glow: "from-agent-antigravity/[0.12]",
    dot: "bg-agent-antigravity",
  },
  vscode: {
    label: "VS Code",
    short: "VS Code",
    icon: Code2,
    text: "text-agent-vscode",
    bg: "bg-agent-vscode/12",
    fill: "fill-agent-vscode",
    border: "border-agent-vscode/25",
    glow: "from-agent-vscode/[0.12]",
    dot: "bg-agent-vscode",
  },
};

export const STATUS_LABEL: Record<SessionStatus, string> = {
  running: "Running",
  waiting: "Needs input",
  idle: "Idle",
  completed: "Completed",
  failed: "Failed",
  interrupted: "Interrupted",
  disconnected: "Disconnected",
};

export const EVENT_LABEL: Record<EventKind, string> = {
  session_started: "Session started",
  activity_started: "Activity started",
  activity_completed: "Activity finished",
  permission_required: "Permission required",
  task_completed: "Task completed",
  agent_error: "Agent error",
  session_ended: "Session ended",
  build_completed: "Build finished",
  test_completed: "Tests finished",
  activity_noted: "Activity",
};

/** Sessions that are still live (not finished). */
export function isActive(status: SessionStatus): boolean {
  return status === "running" || status === "waiting" || status === "idle";
}
