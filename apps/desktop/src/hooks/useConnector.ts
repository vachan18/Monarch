import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, isDesktopRuntime } from "../lib/settings";

export type ConnectorState<T> =
  | { status: "loading" }
  | { status: "unavailable" }
  | { status: "error"; message: string }
  | { status: "ready"; connector: T; busy: boolean; actionError: string | null };

/** Health is re-read this often while the settings screen is open (a few small file reads). */
export const CONNECTOR_REFRESH_MS = 10_000;

export interface UseConnector<T> {
  state: ConnectorState<T>;
  /** Runs a backend action that returns the new status; one at a time. */
  run: (action: () => Promise<T>) => void;
  refresh: () => void;
}

/**
 * Loads an agent connector's status, refreshes it periodically, and runs actions that change
 * it. `load` must be stable (memoized), or the status is reloaded on every render.
 */
export function useConnector<T>(load: () => Promise<T>): UseConnector<T> {
  const [state, setState] = useState<ConnectorState<T>>(() =>
    isDesktopRuntime() ? { status: "loading" } : { status: "unavailable" },
  );
  const mounted = useRef(true);

  const refresh = useCallback(() => {
    load()
      .then((connector) => {
        if (!mounted.current) return;
        setState((current) =>
          current.status === "ready"
            ? { ...current, connector }
            : { status: "ready", connector, busy: false, actionError: null },
        );
      })
      .catch((error: unknown) => {
        if (!mounted.current) return;
        setState((current) =>
          current.status === "ready" ? current : { status: "error", message: errorMessage(error) },
        );
      });
  }, [load]);

  useEffect(() => {
    mounted.current = true;
    if (!isDesktopRuntime()) return;
    refresh();
    const timer = window.setInterval(refresh, CONNECTOR_REFRESH_MS);
    return () => {
      mounted.current = false;
      window.clearInterval(timer);
    };
  }, [refresh]);

  const run = useCallback((action: () => Promise<T>) => {
    setState((current) =>
      current.status === "ready" ? { ...current, busy: true, actionError: null } : current,
    );
    action()
      .then((connector) => {
        if (mounted.current)
          setState({ status: "ready", connector, busy: false, actionError: null });
      })
      .catch((error: unknown) => {
        if (!mounted.current) return;
        setState((current) =>
          current.status === "ready"
            ? { ...current, busy: false, actionError: errorMessage(error) }
            : { status: "error", message: errorMessage(error) },
        );
      });
  }, []);

  return { state, run, refresh };
}
