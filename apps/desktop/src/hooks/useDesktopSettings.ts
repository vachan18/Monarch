import { useCallback, useEffect, useMemo, useState } from "react";
import {
  createSettingsClient,
  errorMessage,
  isDesktopRuntime,
  type DesktopSettings,
  type SettingsClient,
} from "../lib/settings";

export type SettingsState =
  | { status: "loading" }
  | { status: "unavailable" }
  | { status: "error"; message: string }
  | { status: "ready"; settings: DesktopSettings; actionError: string | null };

export interface UseDesktopSettings {
  state: SettingsState;
  client: SettingsClient;
  /** Runs a settings change; failures are shown without losing the current settings. */
  run: (action: (client: SettingsClient) => Promise<DesktopSettings | void>) => void;
}

/**
 * Loads the desktop settings and keeps them in sync with changes made anywhere
 * (tray, dashboard, widget) through the backend's `settings-changed` event.
 */
export function useDesktopSettings(): UseDesktopSettings {
  const client = useMemo(() => createSettingsClient(), []);
  const [state, setState] = useState<SettingsState>(() =>
    isDesktopRuntime() ? { status: "loading" } : { status: "unavailable" },
  );

  useEffect(() => {
    if (!isDesktopRuntime()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    const apply = (settings: DesktopSettings) => {
      if (!disposed) setState({ status: "ready", settings, actionError: null });
    };

    client
      .onChange(apply)
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch((error: unknown) => {
        if (!disposed) setState({ status: "error", message: errorMessage(error) });
      });
    client
      .get()
      .then(apply)
      .catch((error: unknown) => {
        if (!disposed) setState({ status: "error", message: errorMessage(error) });
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [client]);

  const run = useCallback<UseDesktopSettings["run"]>(
    (action) => {
      action(client)
        .then((settings) => {
          if (settings) setState({ status: "ready", settings, actionError: null });
        })
        .catch((error: unknown) => {
          setState((current) =>
            current.status === "ready"
              ? { ...current, actionError: errorMessage(error) }
              : { status: "error", message: errorMessage(error) },
          );
        });
    },
    [client],
  );

  return { state, client, run };
}
