import { describe, expect, it } from "vitest";
import { SAMPLE_ANALYTICS } from "../test/fakeInsightsClient";
import type { Analytics } from "./insights";
import { recommendations } from "./recommendations";

function analytics(
  totals: Partial<Analytics["totals"]>,
  extra: Partial<Analytics> = {},
): Analytics {
  return {
    ...SAMPLE_ANALYTICS,
    stepSuccessRate: null,
    ...extra,
    totals: {
      events: 10,
      tasksCompleted: 0,
      tasksFailed: 0,
      stepsSucceeded: 0,
      stepsFailed: 0,
      stepsUnknown: 0,
      buildsPassed: 0,
      buildsFailed: 0,
      testsPassed: 0,
      testsFailed: 0,
      permissionRequests: 0,
      ...totals,
    },
  };
}

describe("recommendations", () => {
  it("suggests nothing when no count stands out", () => {
    expect(recommendations(analytics({ tasksCompleted: 5, testsPassed: 3 }))).toEqual([]);
  });

  it("cites the counts behind each suggestion", () => {
    const list = recommendations(
      analytics(
        {
          tasksFailed: 2,
          testsFailed: 3,
          testsPassed: 1,
          buildsFailed: 1,
          buildsPassed: 4,
          stepsSucceeded: 6,
          stepsFailed: 4,
          permissionRequests: 12,
        },
        { stepSuccessRate: 0.6 },
      ),
    );
    expect(list.map((r) => r.id)).toEqual([
      "failed-tasks",
      "tests",
      "builds",
      "steps",
      "approvals",
    ]);
    expect(list[0]?.basis).toBe("2 tasks ended with an agent error in the last 7 days.");
    expect(list[1]?.title).toMatch(/fail as often as they pass/);
    expect(list[1]?.basis).toBe("3 test runs failed and 1 passed in the last 7 days.");
    expect(list[3]?.basis).toBe("4 of 10 steps with a reported outcome failed in the last 7 days.");
    expect(list[4]?.basis).toMatch(/12 times/);
  });

  it("ignores a low step rate based on too few outcomes", () => {
    const list = recommendations(
      analytics({ stepsSucceeded: 1, stepsFailed: 2 }, { stepSuccessRate: 1 / 3 }),
    );
    expect(list).toEqual([]);
  });

  it("uses the singular for one day and one item", () => {
    const [first] = recommendations(analytics({ tasksFailed: 1 }, { days: 1 }));
    expect(first?.basis).toBe("1 task ended with an agent error in the last 1 day.");
  });
});
