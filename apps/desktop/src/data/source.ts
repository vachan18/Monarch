import type { Snapshot } from "../domain/types";

/** Whether the link between the UI and the local DevPulse event service is up. */
export type LinkStatus = "online" | "offline";

export interface SourceResult {
  snapshot: Snapshot;
  link: LinkStatus;
}

/**
 * Where the dashboard and widget read agent activity from.
 *
 * The production implementation will read the desktop backend (Tauri commands + WebSocket
 * updates). Until that lands, the app is given the preview source from `src/mocks`, which is
 * the only module that may contain fabricated data.
 */
export interface DataSource {
  /** Identifies preview data in the UI so it is never mistaken for real activity. */
  readonly kind: "preview" | "live";
  load(signal: AbortSignal): Promise<SourceResult>;
}
