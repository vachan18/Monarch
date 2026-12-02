import { useCallback, useEffect, useRef, useState } from "react";
import {
  createConnectorClient,
  type ConnectorClient,
  type ConnectorStatus,
} from "../lib/connectors";
import { errorMessage, isDesktopRuntime } from "../lib/settings";

export type ConnectorState =
  | { status: "loading" }
  | { status: "unavailable" }
  | { status: "error"; message: string }
  | { status: "ready"; connector: ConnectorStatus; busy: boolean; actionError: string | null };

/** Health is re-read this often while the settings screen is open (a few small file reads). */
export const CONNECTOR_REFRESH_MS = 10_000;

export interface UseClaudeCodeConnector {
  state: ConnectorState;
  setEnabled: (enabled: boolean) => void;
  refresh: () => void;
}

/** Loads the Claude Code connector status and turns the integration on or off. */
export function useClaudeCodeConnector(
  client: ConnectorClient = defaultClient(),
): UseClaudeCodeConnector {
  const [state, setState] = useState<ConnectorState>(() =>
    isDesktopRuntime() ? { status: "loading" } : { status: "unavailable" },
  );
  const mounted = useRef(true);

  const refresh = useCallback(() => {
    client
      .claudeCodeStatus()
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
  }, [client]);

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

  const setEnabled = useCallback(
    (enabled: boolean) => {
      setState((current) =>
        current.status === "ready" ? { ...current, busy: true, actionError: null } : current,
      );
      client
        .setClaudeCodeEnabled(enabled)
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
    },
    [client],
  );

  return { state, setEnabled, refresh };
}

let sharedClient: ConnectorClient | undefined;
function defaultClient(): ConnectorClient {
  sharedClient ??= createConnectorClient();
  return sharedClient;
}
