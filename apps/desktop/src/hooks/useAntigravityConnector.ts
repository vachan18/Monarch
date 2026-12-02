import { useCallback } from "react";
import type { AntigravityStatus, ConnectorClient } from "../lib/connectors";
import { defaultClient } from "./useClaudeCodeConnector";
import { useConnector, type ConnectorState } from "./useConnector";

export type AntigravityConnectorState = ConnectorState<AntigravityStatus>;

export interface UseAntigravityConnector {
  state: AntigravityConnectorState;
  /** Installs (or repairs) or removes Monarch's hooks in the global hooks.json. */
  setEnabled: (enabled: boolean) => void;
  /** Installs (or repairs) Monarch's hooks in `<workspace>/.agents/hooks.json`. */
  addWorkspace: (workspace: string) => void;
  removeWorkspace: (workspace: string) => void;
  refresh: () => void;
}

/** Loads the Antigravity connector status and changes its hook configuration. */
export function useAntigravityConnector(
  client: ConnectorClient = defaultClient(),
): UseAntigravityConnector {
  const load = useCallback(() => client.antigravityStatus(), [client]);
  const { state, run, refresh } = useConnector(load);
  const setEnabled = useCallback(
    (enabled: boolean) => run(() => client.setAntigravityEnabled(enabled)),
    [client, run],
  );
  const addWorkspace = useCallback(
    (workspace: string) => run(() => client.addAntigravityWorkspace(workspace)),
    [client, run],
  );
  const removeWorkspace = useCallback(
    (workspace: string) => run(() => client.removeAntigravityWorkspace(workspace)),
    [client, run],
  );
  return { state, setEnabled, addWorkspace, removeWorkspace, refresh };
}
