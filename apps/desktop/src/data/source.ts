import type { Snapshot } from "../domain/types";

/** Whether the link between the UI and the local Monarch event service is up. */
export type LinkStatus = "online" | "offline";

export interface SourceResult {
  snapshot: Snapshot;
  link: LinkStatus;
}

/**
 * What a source reports. `ready` with `link: "offline"` means the connection dropped after
 * data arrived: the last known activity is kept while the source reconnects. `error` means
 * no data could be loaded yet.
 */
export type SourceUpdate =
  ({ status: "ready" } & SourceResult) | { status: "error"; message: string };

/**
 * Where the dashboard and widget read agent activity from.
 *
 * The desktop app uses the live source (`liveSource.ts`: the event engine's WebSocket). A
 * plain browser has no backend and uses the preview source from `src/mocks`, the only module
 * that may contain fabricated data.
 */
export interface DataSource {
  /** Identifies preview data in the UI so it is never mistaken for real activity. */
  readonly kind: "preview" | "live";
  /**
   * Starts delivering updates to `onUpdate` until `signal` aborts. Until the first update the
   * UI shows its loading state. Every update replaces the previous one; a source never calls
   * `onUpdate` after `signal` has aborted.
   */
  subscribe(signal: AbortSignal, onUpdate: (update: SourceUpdate) => void): void;
}
