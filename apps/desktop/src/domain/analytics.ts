import type { AgentKind, Session } from "./types";

const MINUTE = 60_000;

/** Upper bounds (exclusive) of the duration buckets; the last bucket is open-ended. */
export const DURATION_BUCKETS: readonly { label: string; maxMs: number }[] = [
  { label: "< 5m", maxMs: 5 * MINUTE },
  { label: "5–15m", maxMs: 15 * MINUTE },
  { label: "15–30m", maxMs: 30 * MINUTE },
  { label: "30–60m", maxMs: 60 * MINUTE },
  { label: "1h+", maxMs: Number.POSITIVE_INFINITY },
];

export interface DurationStats {
  /** Ended sessions measured. */
  count: number;
  medianMs: number;
  longestMs: number;
  totalMs: number;
  buckets: { label: string; count: number }[];
  byAgent: Record<AgentKind, number>;
}

/**
 * Durations of sessions that have ended and started at or after `sinceMs`: from the first to
 * the last recorded moment. Live sessions are excluded because their length is not known yet.
 * Returns null when no session qualifies.
 */
export function sessionDurationStats(
  sessions: readonly Session[],
  sinceMs: number,
): DurationStats | null {
  const ended = sessions.filter(
    (s) => s.endedAtMs !== undefined && s.startedAtMs >= sinceMs && s.endedAtMs >= s.startedAtMs,
  );
  if (!ended.length) return null;
  const durations = ended.map((s) => (s.endedAtMs as number) - s.startedAtMs);
  const sorted = [...durations].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  const medianMs =
    sorted.length % 2
      ? (sorted[mid] as number)
      : ((sorted[mid - 1] as number) + (sorted[mid] as number)) / 2;
  const buckets = DURATION_BUCKETS.map((b) => ({ label: b.label, count: 0 }));
  const byAgent: Record<AgentKind, number> = { claude_code: 0, antigravity: 0, vscode: 0 };
  ended.forEach((session, i) => {
    const ms = durations[i] as number;
    const index = DURATION_BUCKETS.findIndex((b) => ms < b.maxMs);
    (buckets[index] as { count: number }).count += 1;
    byAgent[session.agent] += 1;
  });
  return {
    count: ended.length,
    medianMs,
    longestMs: sorted.at(-1) as number,
    totalMs: durations.reduce((sum, ms) => sum + ms, 0),
    buckets,
    byAgent,
  };
}

/** Share of `value` in `total` as a 0–100 percentage; 0 when there is no total. */
export function share(value: number, total: number): number {
  return total > 0 ? (value / total) * 100 : 0;
}
