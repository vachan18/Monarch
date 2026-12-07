import type { Analytics } from "./insights";

export type RecommendationTarget = "timeline" | "sessions" | "analytics";

/**
 * A suggested next step. Rule-based, not AI-generated: every recommendation names the
 * recorded counts it is based on (`basis`) so the user can judge it.
 */
export interface Recommendation {
  id: string;
  title: string;
  basis: string;
  target?: RecommendationTarget;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** Minimum number of known step outcomes before a low success rate is worth mentioning. */
export const MIN_STEPS_FOR_RATE = 10;
export const LOW_STEP_SUCCESS = 0.8;
/** Approval prompts in the period before suggesting the agents' allow-lists. */
export const MANY_APPROVALS = 10;

/** Deterministic suggestions derived only from the measured counters in `analytics`. */
export function recommendations(analytics: Analytics): Recommendation[] {
  const t = analytics.totals;
  const period = `in the last ${plural(analytics.days, "day")}`;
  const list: Recommendation[] = [];

  if (t.tasksFailed > 0) {
    list.push({
      id: "failed-tasks",
      title: "Review the failed tasks",
      basis: `${plural(t.tasksFailed, "task")} ended with an agent error ${period}.`,
      target: "timeline",
    });
  }
  if (t.testsFailed > 0) {
    list.push({
      id: "tests",
      title:
        t.testsFailed >= t.testsPassed
          ? "Tests fail as often as they pass — check them before the next task"
          : "Look into the failing test runs",
      basis: `${plural(t.testsFailed, "test run")} failed and ${t.testsPassed} passed ${period}.`,
      target: "timeline",
    });
  }
  if (t.buildsFailed > 0) {
    list.push({
      id: "builds",
      title: "Check the failed builds",
      basis: `${plural(t.buildsFailed, "build")} failed and ${t.buildsPassed} succeeded ${period}.`,
      target: "timeline",
    });
  }
  const known = t.stepsSucceeded + t.stepsFailed;
  if (
    analytics.stepSuccessRate !== null &&
    known >= MIN_STEPS_FOR_RATE &&
    analytics.stepSuccessRate < LOW_STEP_SUCCESS
  ) {
    list.push({
      id: "steps",
      title: "Many agent steps are failing",
      basis: `${t.stepsFailed} of ${known} steps with a reported outcome failed ${period}.`,
      target: "analytics",
    });
  }
  if (t.permissionRequests >= MANY_APPROVALS) {
    list.push({
      id: "approvals",
      title: "Review which tools your agents may use without asking",
      basis: `Agents asked for approval ${plural(t.permissionRequests, "time")} ${period}. Allow-lists are set in each agent, not in Monarch.`,
      target: "sessions",
    });
  }
  return list;
}
