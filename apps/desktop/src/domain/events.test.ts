import { describe, expect, it } from "vitest";
import { eventCategory, eventLabel, newestFirst } from "./events";

const event = (
  kind: Parameters<typeof eventCategory>[0]["kind"],
  extra: { toolName?: string; severity?: "info" | "success" | "warning" | "error" } = {},
) => ({ kind, severity: "info" as const, ...extra });

describe("event categories", () => {
  it("separates tool runs from prompts and steps using the reported tool name", () => {
    expect(eventCategory(event("activity_started"))).toBe("prompt");
    expect(eventCategory(event("activity_started", { toolName: "Bash" }))).toBe("tool");
    expect(eventCategory(event("activity_completed", { toolName: "Bash" }))).toBe("tool");
  });

  it("groups the remaining kinds without inventing new ones", () => {
    expect(eventCategory(event("session_started"))).toBe("session");
    expect(eventCategory(event("session_ended"))).toBe("session");
    expect(eventCategory(event("permission_required"))).toBe("attention");
    expect(eventCategory(event("task_completed"))).toBe("outcome");
    expect(eventCategory(event("test_completed"))).toBe("outcome");
    expect(eventCategory(event("agent_error"))).toBe("error");
    expect(eventCategory(event("activity_noted"))).toBe("note");
  });

  it("labels tool outcomes from the reported severity", () => {
    expect(eventLabel(event("activity_started", { toolName: "Edit" }))).toBe("Tool started");
    expect(eventLabel(event("activity_completed", { toolName: "Edit", severity: "success" }))).toBe(
      "Tool finished",
    );
    expect(eventLabel(event("activity_completed", { toolName: "Edit", severity: "error" }))).toBe(
      "Tool failed",
    );
    expect(eventLabel(event("permission_required"))).toBe("Permission required");
  });

  it("sorts newest first without mutating the input", () => {
    const input = [{ occurredAtMs: 1 }, { occurredAtMs: 3 }, { occurredAtMs: 2 }];
    expect(newestFirst(input).map((e) => e.occurredAtMs)).toEqual([3, 2, 1]);
    expect(input.map((e) => e.occurredAtMs)).toEqual([1, 3, 2]);
  });
});
