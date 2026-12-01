import { Code2, Rocket, SquareTerminal, type LucideIcon } from "lucide-react";
import type { AgentKind, SessionStatus } from "./types";

export interface AgentMeta {
  label: string;
  short: string;
  icon: LucideIcon;
  /** Tailwind classes using the validated agent palette. */
  text: string;
  bg: string;
  fill: string;
}

export const AGENT_META: Record<AgentKind, AgentMeta> = {
  claude_code: {
    label: "Claude Code",
    short: "Claude",
    icon: SquareTerminal,
    text: "text-agent-claude",
    bg: "bg-agent-claude/12",
    fill: "fill-agent-claude",
  },
  antigravity: {
    label: "Antigravity",
    short: "Antigravity",
    icon: Rocket,
    text: "text-agent-antigravity",
    bg: "bg-agent-antigravity/12",
    fill: "fill-agent-antigravity",
  },
  vscode: {
    label: "VS Code",
    short: "VS Code",
    icon: Code2,
    text: "text-agent-vscode",
    bg: "bg-agent-vscode/12",
    fill: "fill-agent-vscode",
  },
};

export const STATUS_LABEL: Record<SessionStatus, string> = {
  running: "Running",
  waiting: "Needs input",
  idle: "Idle",
  completed: "Completed",
  failed: "Failed",
};

/** Sessions that are still live (not finished). */
export function isActive(status: SessionStatus): boolean {
  return status === "running" || status === "waiting" || status === "idle";
}
