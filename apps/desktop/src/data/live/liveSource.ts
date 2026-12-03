/**
 * Live data source: the event engine's WebSocket stream (`GET /v1/ws`).
 *
 * - The endpoint and token come from the `get_event_service` command. The token is offered as
 *   a subprotocol (browsers cannot set headers on WebSockets), never put in the URL.
 * - The first `snapshot` ends the loading state; `event` and `session_updated` messages then
 *   update it. Bursts are coalesced so the UI re-renders at most every `flushDelayMs`.
 * - When the connection drops, the last known activity stays visible (`link: "offline"`) and
 *   the source reconnects with backoff, passing the highest `seq` seen as `since` so that
 *   exactly the missed events are replayed.
 * - If no data has arrived yet, failures are reported as errors while retrying continues.
 */
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { errorMessage } from "../../lib/settings";
import type { DataSource, SourceUpdate } from "../source";
import { EMPTY_STATE, applyMessage, toSnapshot, type LiveState } from "./model";
import { PROTOCOL, TOKEN_PROTOCOL_PREFIX, parseServerMessage } from "./protocol";

/** Mirrors `EventServiceConnection` in `src-tauri/src/commands.rs`. */
export interface EventServiceEndpoint {
  url: string;
  token: string;
}

/** The subset of the browser `WebSocket` the source uses, so tests can provide a fake. */
export interface SocketLike {
  onmessage: ((event: MessageEvent) => void) | null;
  /** A failed connection also ends in `close`, so `error` needs no handler. */
  onclose: ((event: CloseEvent) => void) | null;
  close(code?: number, reason?: string): void;
}

export interface LiveSourceOptions {
  /** Looks up where the engine listens. Defaults to the `get_event_service` command. */
  resolveEndpoint?: () => Promise<EventServiceEndpoint>;
  createSocket?: (url: string, protocols: string[]) => SocketLike;
  now?: () => number;
  /** Waits between reconnect attempts; the last one repeats. */
  retryDelaysMs?: readonly number[];
  /** A connection that sends no snapshot within this time is abandoned and retried. */
  connectTimeoutMs?: number;
  /** Updates arriving within this window are delivered together. */
  flushDelayMs?: number;
}

export const DEFAULT_RETRY_DELAYS_MS = [1_000, 2_000, 5_000, 10_000, 30_000] as const;

/** WebSocket close code 1000: normal closure. */
const CLOSE_NORMAL = 1000;

export function createLiveSource(options: LiveSourceOptions = {}): DataSource {
  const {
    resolveEndpoint = () => tauriInvoke<EventServiceEndpoint>("get_event_service"),
    createSocket = (url, protocols) => new WebSocket(url, protocols),
    now = Date.now,
    retryDelaysMs = DEFAULT_RETRY_DELAYS_MS,
    connectTimeoutMs = 10_000,
    flushDelayMs = 100,
  } = options;

  return {
    kind: "live",
    subscribe(signal, onUpdate) {
      let state: LiveState = EMPTY_STATE;
      /** Whether a snapshot was received: from then on, failures keep the data visible. */
      let hasData = false;
      let online = false;
      let failures = 0;
      let socket: SocketLike | null = null;
      let retryTimer: ReturnType<typeof setTimeout> | undefined;
      let connectTimer: ReturnType<typeof setTimeout> | undefined;
      let flushTimer: ReturnType<typeof setTimeout> | undefined;

      const deliver = (update: SourceUpdate) => {
        if (!signal.aborted) onUpdate(update);
      };

      const flush = () => {
        clearTimeout(flushTimer);
        flushTimer = undefined;
        deliver({
          status: "ready",
          snapshot: toSnapshot(state, now()),
          link: online ? "online" : "offline",
        });
      };

      const scheduleFlush = () => {
        flushTimer ??= setTimeout(flush, flushDelayMs);
      };

      const fail = (reason: string) => {
        clearTimeout(connectTimer);
        socket = null;
        online = false;
        if (signal.aborted) return;
        if (hasData) flush();
        else deliver({ status: "error", message: `Could not connect to Monarch: ${reason}` });
        const delay = retryDelaysMs[Math.min(failures, retryDelaysMs.length - 1)] ?? 30_000;
        failures += 1;
        retryTimer = setTimeout(() => void connect(), delay);
      };

      const connect = async () => {
        if (signal.aborted) return;
        let endpoint: EventServiceEndpoint;
        try {
          endpoint = await resolveEndpoint();
        } catch (error) {
          fail(errorMessage(error));
          return;
        }
        if (signal.aborted) return;

        const url = state.lastSeq > 0 ? `${endpoint.url}?since=${state.lastSeq}` : endpoint.url;
        let current: SocketLike;
        try {
          current = createSocket(url, [PROTOCOL, `${TOKEN_PROTOCOL_PREFIX}${endpoint.token}`]);
        } catch (error) {
          fail(errorMessage(error));
          return;
        }
        socket = current;
        let synced = false;
        connectTimer = setTimeout(() => {
          if (socket !== current) return;
          current.close();
          fail("the event service did not respond");
        }, connectTimeoutMs);

        current.onmessage = (event: MessageEvent) => {
          if (socket !== current || typeof event.data !== "string") return;
          const message = parseServerMessage(event.data);
          if (!message) return;
          state = applyMessage(state, message);
          if (message.type === "snapshot" && !synced) {
            // Connected: deliver at once instead of waiting for the flush window.
            synced = true;
            clearTimeout(connectTimer);
            hasData = true;
            online = true;
            failures = 0;
            flush();
          } else if (synced) {
            scheduleFlush();
          }
        };
        current.onclose = (event: CloseEvent) => {
          if (socket !== current) return;
          fail(
            event.reason
              ? event.reason
              : synced
                ? "the connection was lost"
                : "the event service refused the connection",
          );
        };
      };

      signal.addEventListener(
        "abort",
        () => {
          clearTimeout(retryTimer);
          clearTimeout(connectTimer);
          clearTimeout(flushTimer);
          const current = socket;
          socket = null;
          current?.close(CLOSE_NORMAL);
        },
        { once: true },
      );

      void connect();
    },
  };
}
