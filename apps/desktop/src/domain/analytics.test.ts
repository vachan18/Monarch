import { describe, expect, it } from "vitest";
import { sessionDurationStats, share } from "./analytics";
import type { Session } from "./types";

const MIN = 60_000;

function session(
  startedAtMs: number,
  minutes: number | null,
  agent: Session["agent"] = "claude_code",
): Session {
  return {
    id: `${agent}:${startedAtMs}`,
    agent,
    projectId: "",
    title: "s",
    status: minutes === null ? "running" : "completed",
    startedAtMs,
    endedAtMs: minutes === null ? undefined : startedAtMs + minutes * MIN,
    lastActivityMs: startedAtMs,
  };
}

describe("sessionDurationStats", () => {
  it("measures ended sessions in range only", () => {
    const stats = sessionDurationStats(
      [
        session(1_000, 4),
        session(2_000, 20, "antigravity"),
        session(3_000, 90),
        session(4_000, null), // live: no duration yet
        session(0, 10), // started before the range
      ],
      1_000,
    );
    expect(stats).toMatchObject({
      count: 3,
      medianMs: 20 * MIN,
      longestMs: 90 * MIN,
      totalMs: 114 * MIN,
      byAgent: { claude_code: 2, antigravity: 1, vscode: 0 },
    });
    expect(stats?.buckets.map((b) => b.count)).toEqual([1, 0, 1, 0, 1]);
  });

  it("averages the middle pair for an even count", () => {
    expect(sessionDurationStats([session(0, 10), session(0, 20)], 0)?.medianMs).toBe(15 * MIN);
  });

  it("returns null without ended sessions", () => {
    expect(sessionDurationStats([session(0, null)], 0)).toBeNull();
    expect(sessionDurationStats([], 0)).toBeNull();
  });
});

describe("share", () => {
  it("is a percentage and zero without a total", () => {
    expect(share(1, 4)).toBe(25);
    expect(share(3, 0)).toBe(0);
  });
});
