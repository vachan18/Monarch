import { useCallback } from "react";
import {
  createConnectorClient,
  type ConnectorClient,
  type ConnectorStatus,
} from "../lib/connectors";
import { useConnector, type ConnectorState as GenericConnectorState } from "./useConnector";

export { CONNECTOR_REFRESH_MS } from "./useConnector";

export type ConnectorState = GenericConnectorState<ConnectorStatus>;

export interface UseClaudeCodeConnector {
  state: ConnectorState;
  setEnabled: (enabled: boolean) => void;
  refresh: () => void;
}

/** Loads the Claude Code connector status and turns the integration on or off. */
export function useClaudeCodeConnector(
  client: ConnectorClient = defaultClient(),
): UseClaudeCodeConnector {
  const load = useCallback(() => client.claudeCodeStatus(), [client]);
  const { state, run, refresh } = useConnector(load);
  const setEnabled = useCallback(
    (enabled: boolean) => run(() => client.setClaudeCodeEnabled(enabled)),
    [client, run],
  );
  return { state, setEnabled, refresh };
}

let sharedClient: ConnectorClient | undefined;
export function defaultClient(): ConnectorClient {
  sharedClient ??= createConnectorClient();
  return sharedClient;
}
