import { useCallback, useEffect, useState } from "react";
import type { Analytics, InsightsClient } from "../lib/insights";
import { errorMessage } from "../lib/settings";

export type AnalyticsLoad =
  | { status: "loading" }
  | { status: "error"; message: string }
  | { status: "ready"; analytics: Analytics };

/**
 * Loads measured analytics for the last `days` days from the intelligence backend (SQLite).
 * Stale responses (an older range, or a request overtaken by a retry) are ignored.
 */
export function useAnalytics(
  client: InsightsClient,
  days: number,
): { state: AnalyticsLoad; retry: () => void } {
  const [attempt, setAttempt] = useState(0);
  const [load, setLoad] = useState<{ key: string; state: AnalyticsLoad } | null>(null);
  const key = `${days}:${attempt}`;

  useEffect(() => {
    let disposed = false;
    client
      .analytics(days)
      .then((analytics) => !disposed && setLoad({ key, state: { status: "ready", analytics } }))
      .catch(
        (error: unknown) =>
          !disposed && setLoad({ key, state: { status: "error", message: errorMessage(error) } }),
      );
    return () => {
      disposed = true;
    };
  }, [client, days, key]);

  const retry = useCallback(() => setAttempt((n) => n + 1), []);
  return { state: load && load.key === key ? load.state : { status: "loading" }, retry };
}
