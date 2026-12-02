import { invoke as tauriInvoke } from "@tauri-apps/api/core";

/** Mirrors `Health` in the connector crates' `status.rs`. */
export type ConnectorHealth = "off" | "waiting" | "healthy" | "degraded" | "error";

/** Mirrors `InstallState` in the connector crates' `install.rs`. */
export type InstallState = "not_installed" | "installed" | "needs_repair";

export interface LastDeliveryError {
  atMs: number;
  message: string;
}

/** Mirrors `ConnectorStatus` in `crates/monarch-claude-code/src/status.rs`. */
export interface ConnectorStatus {
  enabled: boolean;
  installState: InstallState | null;
  health: ConnectorHealth;
  detail: string;
  settingsPath: string;
  hooksDisabledInClaude: boolean;
  bufferedEvents: number;
  lastEventAtMs: number | null;
  lastError: LastDeliveryError | null;
}

/** Mirrors `ConfigStatus` in `crates/monarch-antigravity/src/status.rs`: one hooks.json. */
export interface HooksFileStatus {
  path: string;
  /** `null` when the file could not be read (see `error`). */
  installState: InstallState | null;
  disabledInAntigravity: boolean;
  error: string | null;
}

/** Mirrors `WorkspaceStatus` in `crates/monarch-antigravity/src/status.rs`. */
export interface AntigravityWorkspaceStatus {
  workspace: string;
  hooks: HooksFileStatus;
}

/** Mirrors `ConnectorStatus` in `crates/monarch-antigravity/src/status.rs`. */
export interface AntigravityStatus {
  /** Monarch's hooks are present in the global hooks.json. */
  enabled: boolean;
  health: ConnectorHealth;
  detail: string;
  global: HooksFileStatus;
  workspaces: AntigravityWorkspaceStatus[];
  bufferedEvents: number;
  lastEventAtMs: number | null;
  lastError: LastDeliveryError | null;
  warnings: string[];
}

type Invoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;

export interface ConnectorClient {
  claudeCodeStatus(): Promise<ConnectorStatus>;
  /** Installs (or repairs) Monarch's Claude Code hooks, or removes them. */
  setClaudeCodeEnabled(enabled: boolean): Promise<ConnectorStatus>;
  antigravityStatus(): Promise<AntigravityStatus>;
  /** Installs (or repairs) Monarch's hooks in Antigravity's global hooks.json, or removes them. */
  setAntigravityEnabled(enabled: boolean): Promise<AntigravityStatus>;
  /** Installs (or repairs) Monarch's hooks in `<workspace>/.agents/hooks.json`. */
  addAntigravityWorkspace(workspace: string): Promise<AntigravityStatus>;
  /** Removes Monarch's hooks from a workspace Monarch configured. */
  removeAntigravityWorkspace(workspace: string): Promise<AntigravityStatus>;
}

/** Command names must match `build.rs` and the dashboard capability. */
export function createConnectorClient(invoke: Invoke = tauriInvoke): ConnectorClient {
  return {
    claudeCodeStatus: () => invoke("get_claude_code_status"),
    setClaudeCodeEnabled: (enabled) => invoke("set_claude_code_enabled", { enabled }),
    antigravityStatus: () => invoke("get_antigravity_status"),
    setAntigravityEnabled: (enabled) => invoke("set_antigravity_enabled", { enabled }),
    addAntigravityWorkspace: (workspace) => invoke("add_antigravity_workspace", { workspace }),
    removeAntigravityWorkspace: (workspace) =>
      invoke("remove_antigravity_workspace", { workspace }),
  };
}
