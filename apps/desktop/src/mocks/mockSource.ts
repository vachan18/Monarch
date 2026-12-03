import type { DataSource, SourceResult } from "../data/source";
import { errorMessage } from "../lib/settings";
import { createEmptySnapshot, createMockSnapshot } from "./mockSnapshot";

/** UI states the preview can simulate, so every state can be reviewed without a backend. */
export const PREVIEW_SCENARIOS = ["live", "empty", "loading", "disconnected", "error"] as const;
export type PreviewScenario = (typeof PREVIEW_SCENARIOS)[number];

export const SCENARIO_LABEL: Record<PreviewScenario, string> = {
  live: "Active sessions",
  empty: "No activity yet",
  loading: "Loading",
  disconnected: "Service disconnected",
  error: "Load error",
};

function delay(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    const id = setTimeout(resolve, ms);
    signal.addEventListener(
      "abort",
      () => {
        clearTimeout(id);
        reject(signal.reason);
      },
      { once: true },
    );
  });
}

export interface MockSource extends DataSource {
  /** One-shot load of the scenario; `subscribe` delivers its result once. */
  load(signal: AbortSignal): Promise<SourceResult>;
}

/** Preview data source. Each call returns a new source so the provider reloads. */
export function createMockSource(
  scenario: PreviewScenario = "live",
  options: { latencyMs?: number; now?: () => number } = {},
): MockSource {
  const { latencyMs = 450, now = Date.now } = options;
  const load = async (signal: AbortSignal): Promise<SourceResult> => {
    if (scenario === "loading") {
      // Never settles; aborted when the scenario changes or the view unmounts.
      await new Promise<never>((_, reject) =>
        signal.addEventListener("abort", () => reject(signal.reason), { once: true }),
      );
    }
    await delay(latencyMs, signal);
    switch (scenario) {
      case "error":
        throw new Error("The local Monarch event service did not respond.");
      case "empty":
        return { snapshot: createEmptySnapshot(), link: "online" };
      case "disconnected": {
        const snapshot = createMockSnapshot(now() - 6 * 60_000);
        return {
          link: "offline",
          snapshot: {
            ...snapshot,
            agents: snapshot.agents.map((agent) => ({ ...agent, status: "disconnected" })),
          },
        };
      }
      case "live":
      case "loading":
        return { snapshot: createMockSnapshot(now()), link: "online" };
    }
  };
  return {
    kind: "preview",
    load,
    subscribe(signal, onUpdate) {
      load(signal).then(
        (result) => {
          if (!signal.aborted) onUpdate({ status: "ready", ...result });
        },
        (error: unknown) => {
          if (!signal.aborted) onUpdate({ status: "error", message: errorMessage(error) });
        },
      );
    },
  };
}
