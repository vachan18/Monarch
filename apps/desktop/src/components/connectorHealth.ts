import type { ConnectorHealth } from "../lib/connectors";

/** Badge label and tone for each connector health value. */
export const HEALTH_BADGE: Record<
  ConnectorHealth,
  { label: string; tone: "neutral" | "accent" | "success" | "warning" | "error" }
> = {
  off: { label: "Off", tone: "neutral" },
  waiting: { label: "Waiting", tone: "accent" },
  healthy: { label: "Connected", tone: "success" },
  degraded: { label: "Degraded", tone: "warning" },
  error: { label: "Needs attention", tone: "error" },
};
