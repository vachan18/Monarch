import { EVENT_LABEL } from "./agents";
import type { ActivityEvent, EventKind } from "./types";

/**
 * Display categories for the timeline. They group the normalized event kinds; they never add
 * information an integration did not report. A prompt is reported as `activity_started`
 * without a tool, so that category is "Prompts & steps" rather than "Prompts".
 */
export const EVENT_CATEGORIES = [
  "session",
  "prompt",
  "tool",
  "attention",
  "outcome",
  "error",
  "note",
] as const;
export type EventCategory = (typeof EVENT_CATEGORIES)[number];

export const EVENT_CATEGORY_LABEL: Record<EventCategory, string> = {
  session: "Sessions",
  prompt: "Prompts & steps",
  tool: "Tools",
  attention: "Waiting & permissions",
  outcome: "Completions",
  error: "Errors",
  note: "Notes",
};

const KIND_CATEGORY: Record<EventKind, EventCategory> = {
  session_started: "session",
  session_ended: "session",
  activity_started: "prompt",
  activity_completed: "tool",
  permission_required: "attention",
  task_completed: "outcome",
  build_completed: "outcome",
  test_completed: "outcome",
  agent_error: "error",
  activity_noted: "note",
};

type EventFacts = Pick<ActivityEvent, "kind" | "toolName" | "severity">;

export function eventCategory(event: EventFacts): EventCategory {
  if (event.kind === "activity_started" && event.toolName) return "tool";
  return KIND_CATEGORY[event.kind];
}

/** Short label for what happened, refined by the tool and outcome when they were reported. */
export function eventLabel(event: EventFacts): string {
  if (event.toolName) {
    if (event.kind === "activity_started") return "Tool started";
    if (event.kind === "activity_completed") {
      return event.severity === "error" ? "Tool failed" : "Tool finished";
    }
  }
  return EVENT_LABEL[event.kind];
}

/** Newest first, without mutating the input. */
export function newestFirst<T extends { occurredAtMs: number }>(events: readonly T[]): T[] {
  return [...events].sort((a, b) => b.occurredAtMs - a.occurredAtMs);
}
